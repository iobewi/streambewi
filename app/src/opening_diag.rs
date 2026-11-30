//! Bounded, opt-in opening evidence. No logging or allocation in the MSC path.
use core::cell::RefCell;
use core::fmt;
use embassy_sync::blocking_mutex::{Mutex, raw::CriticalSectionRawMutex};
use embassy_time::{Duration, Instant, Timer};
use heapless::Deque;
use streambewi_core::OpeningSnapshot;

// The audio ring and linker stack have priority over diagnostic history.
const EVENTS: usize = 24;
const RAW_SECTORS: usize = 4;
const RAW_QUEUE: usize = 4;
const EVENT_BUDGET: usize = 20;
const RAW_CHUNK: usize = 32;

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
    last_usb_activity: u64,
    command_active: bool,
    raw_part: usize,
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
            last_usb_activity: 0,
            command_active: false,
            raw_part: 0,
            records: Deque::new(),
            raw: Deque::new(),
        }
    }

    fn push(&mut self, kind: Kind) {
        self.push_at(kind, Instant::now().as_millis());
    }

    fn push_at(&mut self, kind: Kind, ms: u64) {
        if self.budget == 0 {
            if self.epoch != 0 && !self.budget_exhausted {
                self.budget_exhausted = true;
                self.enqueue(Kind::Outcome("EVENT_BUDGET_EXHAUSTED"), ms);
            }
            return;
        }
        self.budget -= 1;
        self.enqueue(kind, ms);
    }

    fn quiet(&self, now: u64) -> bool {
        !self.command_active
            && now.saturating_sub(self.last_usb_activity.max(self.last_event)) >= 3000
    }

    fn enqueue(&mut self, kind: Kind, ms: u64) {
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

static TRACE: Mutex<CriticalSectionRawMutex, RefCell<Trace>> =
    Mutex::new(RefCell::new(Trace::new()));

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
        match kind {
            Kind::Command(..) => {
                t.command = t.command.wrapping_add(1);
                t.last_pending = None;
                t.command_active = true;
                t.last_usb_activity = Instant::now().as_millis();
            }
            Kind::Finish(_) => {
                t.command_active = false;
                t.last_usb_activity = Instant::now().as_millis();
            }
            _ => {}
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
        t.last_usb_activity = Instant::now().as_millis();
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

/// Extract at most one small payload chunk per poll. Never move a whole raw
/// sector into the async future or emit a burst of eight log lines.
struct RawChunk {
    epoch: u32,
    command: u32,
    index: u32,
    mapped: Option<u64>,
    part: usize,
    bytes: [u8; RAW_CHUNK],
}

fn drain_one() {
    let (record, raw, dropped) = TRACE.lock(|cell| {
        let mut t = cell.borrow_mut();
        let now = Instant::now().as_millis();
        if !t.quiet(now) {
            return (None, None, 0);
        }
        let record = t.records.pop_front();
        let raw = if record.is_none() {
            let part = t.raw_part;
            let chunk = t.raw.front().map(|raw| {
                let mut bytes = [0; RAW_CHUNK];
                bytes.copy_from_slice(&raw.bytes[part * RAW_CHUNK..(part + 1) * RAW_CHUNK]);
                RawChunk {
                    epoch: raw.epoch,
                    command: raw.command,
                    index: raw.index,
                    mapped: raw.mapped,
                    part,
                    bytes,
                }
            });
            if chunk.is_some() {
                t.raw_part += 1;
                if t.raw_part == 512 / RAW_CHUNK {
                    t.raw.pop_front();
                    t.raw_part = 0;
                }
            }
            chunk
        } else {
            None
        };
        (record, raw, core::mem::take(&mut t.dropped))
    });
    if dropped != 0 {
        log::warn!("OPEN_DIAG dropped={dropped}");
    }
    if let Some(record) = record {
        match record.kind {
            Kind::Open(reason) => log::info!(
                "OPEN_DIAG epoch={} cmd={} ms={} OPEN reason={reason}",
                record.epoch,
                record.command,
                record.ms
            ),
            Kind::Command(lba, blocks) => log::info!(
                "OPEN_DIAG epoch={} cmd={} ms={} READ lba={lba} blocks={blocks}",
                record.epoch,
                record.command,
                record.ms
            ),
            Kind::Finish(outcome) => log::info!(
                "OPEN_DIAG epoch={} cmd={} ms={} FINISH {outcome}",
                record.epoch,
                record.command,
                record.ms
            ),
            Kind::Snapshot(reason, s) => log::info!(
                "OPEN_DIAG epoch={} cmd={} ms={} SNAP reason={reason} {s:?}",
                record.epoch,
                record.command,
                record.ms
            ),
            Kind::Sector(index, status, s) => log::info!(
                "OPEN_DIAG epoch={} cmd={} ms={} SECTOR index={index} status={status} {s:?}",
                record.epoch,
                record.command,
                record.ms
            ),
            Kind::Outcome(outcome) => log::info!(
                "OPEN_DIAG epoch={} cmd={} ms={} OUTCOME {outcome}",
                record.epoch,
                record.command,
                record.ms
            ),
            Kind::Mode(reason) => log::info!(
                "OPEN_DIAG epoch={} cmd={} ms={} MODE {reason}",
                record.epoch,
                record.command,
                record.ms
            ),
        }
    }
    if let Some(raw) = raw {
        log::info!(
            "OPEN_DIAG_RAW epoch={} cmd={} index={} abs={:?} part={} {}",
            raw.epoch,
            raw.command,
            raw.index,
            raw.mapped,
            raw.part,
            Hex(&raw.bytes)
        );
    }
}

/// Drain outside USB/stream locks only after actual READ(10) inactivity.
/// A subsequent STOP may be needed to retrieve a successful opening.
pub(crate) async fn drain() -> ! {
    loop {
        Timer::after(Duration::from_millis(100)).await;
        drain_one();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_budget_reports_exhaustion_once() {
        let mut t = Trace::new();
        t.epoch = 1;
        t.budget = EVENT_BUDGET;
        for _ in 0..EVENT_BUDGET + 5 {
            t.push_at(Kind::Mode("test"), 10);
        }
        assert_eq!(t.records.len(), EVENT_BUDGET + 1);
        assert!(t.budget_exhausted);
        assert_eq!(t.dropped, 0);
        let last = t.records.back().unwrap();
        assert!(matches!(last.kind, Kind::Outcome("EVENT_BUDGET_EXHAUSTED")));
        assert_eq!(last.epoch, 1);
    }

    #[test]
    fn full_queue_reports_loss_of_budget_marker() {
        let mut t = Trace::new();
        t.epoch = 1;
        for _ in 0..EVENTS {
            t.enqueue(Kind::Mode("test"), 0);
        }
        t.push_at(Kind::Mode("test"), 1);
        t.push_at(Kind::Mode("test"), 2);
        assert_eq!(t.dropped, 1);
        assert!(t.budget_exhausted);
    }

    #[test]
    fn exhausted_budget_does_not_make_an_active_reader_quiet() {
        let mut t = Trace::new();
        t.last_event = 100;
        t.last_usb_activity = 5000;
        assert!(!t.quiet(7999));
        assert!(t.quiet(8000));
        t.command_active = true;
        assert!(!t.quiet(10000));
    }
}
