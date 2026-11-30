//! Bounded, opt-in opening evidence. No logging or allocation in the MSC path.
use core::cell::RefCell;
use core::fmt;
use embassy_sync::blocking_mutex::{Mutex, raw::CriticalSectionRawMutex};
use embassy_time::{Duration, Instant, Timer};
use heapless::Deque;
use streambewi_core::OpeningSnapshot;

const EVENTS: usize = 96;
const RAW_SECTORS: usize = 8;
const RAW_QUEUE: usize = 16;
const EVENT_BUDGET: usize = 48;

#[derive(Clone, Copy, Debug)]
pub(crate) enum Kind {
    Open(&'static str),
    Command(u32, u32),
    Finish(&'static str),
    Snapshot(&'static str, OpeningSnapshot),
    Sector(u32, &'static str, OpeningSnapshot),
    Outcome(&'static str),
    Mode(&'static str),
}

#[derive(Clone, Copy)]
struct Record {
    epoch: u32,
    command: u32,
    ms: u64,
    kind: Kind,
}

struct Raw {
    epoch: u32,
    command: u32,
    index: u32,
    mapped: Option<u64>,
    bytes: [u8; 512],
}

struct Trace {
    epoch: u32,
    command: u32,
    budget: usize,
    raw_budget: usize,
    dropped: u32,
    budget_exhausted: bool,
    last_pending: Option<u32>,
    last_event: u64,
    records: Deque<Record, EVENTS>,
    raw: Deque<Raw, RAW_QUEUE>,
}

impl Trace {
    const fn new() -> Self {
        Self {
            epoch: 0,
            command: 0,
            budget: 0,
            raw_budget: 0,
            dropped: 0,
            budget_exhausted: false,
            last_pending: None,
            last_event: 0,
            records: Deque::new(),
            raw: Deque::new(),
        }
    }

    fn push(&mut self, kind: Kind) {
        if self.budget == 0 {
            if self.epoch != 0 && !self.budget_exhausted {
                self.budget_exhausted = true;
                self.enqueue(Kind::Outcome("EVENT_BUDGET_EXHAUSTED"));
            }
            return;
        }
        self.budget -= 1;
        self.enqueue(kind);
    }

    fn enqueue(&mut self, kind: Kind) {
        let ms = Instant::now().as_millis();
        self.last_event = ms;
        if self
            .records
            .push_back(Record {
                epoch: self.epoch,
                command: self.command,
                ms,
                kind,
            })
            .is_err()
        {
            self.dropped = self.dropped.saturating_add(1);
        }
    }
}

static TRACE: Mutex<CriticalSectionRawMutex, RefCell<Trace>> = Mutex::new(RefCell::new(Trace::new()));

pub(crate) fn open(reason: &'static str) {
    TRACE.lock(|cell| {
        let mut t = cell.borrow_mut();
        t.epoch = t.epoch.wrapping_add(1);
        t.budget = EVENT_BUDGET;
        t.budget_exhausted = false;
        t.raw_budget = RAW_SECTORS;
        t.last_pending = None;
        t.push(Kind::Open(reason));
    });
}

pub(crate) fn record(kind: Kind) {
    TRACE.lock(|cell| {
        let mut t = cell.borrow_mut();
        if matches!(kind, Kind::Command(..)) {
            t.command = t.command.wrapping_add(1);
            t.last_pending = None;
        }
        t.push(kind);
    });
}

pub(crate) fn sector(
    index: u32,
    result: &'static str,
    snapshot: OpeningSnapshot,
    bytes: &[u8; 512],
) {
    TRACE.lock(|cell| {
        let mut t = cell.borrow_mut();
        if result == "Pending" && t.last_pending == Some(index) {
            return;
        }
        t.last_pending = (result == "Pending").then_some(index);
        t.push(Kind::Sector(index, result, snapshot));
        if result == "ReadyAudio" && t.raw_budget > 0 {
            t.raw_budget -= 1;
            let epoch = t.epoch;
            let command = t.command;
            if t.raw
                .push_back(Raw {
                    epoch,
                    command,
                    index,
                    mapped: snapshot.mapped,
                    bytes: *bytes,
                })
                .is_err()
            {
                t.dropped = t.dropped.saturating_add(1);
            }
        }
    });
}

struct Hex<'a>(&'a [u8]);
impl fmt::Display for Hex<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for byte in self.0 {
            write!(f, "{byte:02x}")?;
        }
        Ok(())
    }
}

/// Drain outside the USB and stream locks, after a quiet period. Limit each
/// poll to one record or one raw sector. The capture is diagnostic, not wire proof.
pub(crate) async fn drain() -> ! {
    loop {
        Timer::after(Duration::from_millis(100)).await;
        let (record, raw, dropped) = TRACE.lock(|cell| {
            let mut t = cell.borrow_mut();
            if Instant::now().as_millis().saturating_sub(t.last_event) < 3000 {
                return (None, None, 0);
            }
            let record = t.records.pop_front();
            let raw = if record.is_none() { t.raw.pop_front() } else { None };
            (record, raw, core::mem::take(&mut t.dropped))
        });
        if dropped != 0 {
            log::warn!("OPEN_DIAG dropped={dropped}");
        }
        if let Some(record) = record {
            // Explicit field formatting also keeps the event schema stable.
            match record.kind {
                Kind::Open(reason) => log::info!("OPEN_DIAG epoch={} cmd={} ms={} OPEN reason={reason}", record.epoch, record.command, record.ms),
                Kind::Command(lba, blocks) => log::info!("OPEN_DIAG epoch={} cmd={} ms={} READ lba={lba} blocks={blocks}", record.epoch, record.command, record.ms),
                Kind::Finish(outcome) => log::info!("OPEN_DIAG epoch={} cmd={} ms={} FINISH {outcome}", record.epoch, record.command, record.ms),
                Kind::Snapshot(reason, s) => log::info!("OPEN_DIAG epoch={} cmd={} ms={} SNAP reason={reason} {s:?}", record.epoch, record.command, record.ms),
                Kind::Sector(index, status, s) => log::info!("OPEN_DIAG epoch={} cmd={} ms={} SECTOR index={index} status={status} {s:?}", record.epoch, record.command, record.ms),
                Kind::Outcome(outcome) => log::info!("OPEN_DIAG epoch={} cmd={} ms={} OUTCOME {outcome}", record.epoch, record.command, record.ms),
                Kind::Mode(reason) => log::info!("OPEN_DIAG epoch={} cmd={} ms={} MODE {reason}", record.epoch, record.command, record.ms),
            }
        }
        if let Some(raw) = raw {
            for (part, bytes) in raw.bytes.chunks(64).enumerate() {
                log::info!("OPEN_DIAG_RAW epoch={} cmd={} index={} abs={:?} part={} {}", raw.epoch, raw.command, raw.index, raw.mapped, part, Hex(bytes));
            }
        }
    }
}
