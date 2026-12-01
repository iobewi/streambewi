//! The StreamBeWI USB radio: a read-only Mass Storage disk with one virtual `RADIO.MP3` backed by the live
//! stream window. The USB device/PHY driver is a port: it is only created once the product is
//! CONFIGURED and the stream is ready (on some boards the USB pins are shared with the serial
//! port Improv uses).

#[cfg(all(feature = "qual", feature = "usb-debug"))]
use embassy_futures::join::join;
use embassy_futures::join::join3;
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal::Signal};
use embassy_time::{Duration, Instant, Timer};
#[cfg(feature = "usb-debug")]
use embassy_usb::Handler;
use embassy_usb::{Builder, driver::Driver};
use iobewi_fat16::{ReadStatus, VirtualFat16};
#[cfg(all(feature = "qual", feature = "usb-debug"))]
use iobewi_usb_msc::ReadTrace;
use iobewi_usb_msc::{
    InquiryIdentity, MscClass, ReadAction, ReadCommand, ReadOutcome, ReadPolicy, State as MscState,
};

use crate::provisioning;
use crate::stream::{STREAM, SharedStream, SharedStreamSource};
use streambewi_core::{FAT16_CONFIG, PREBUFFER_BYTES};

/// Longest total wait for stream data inside one READ(10) command (not per sector): a host aborts
/// a command after its own timeout (Windows gave up after ~20 s) whatever the number of sectors
/// it asked for, so a per-sector wait would accumulate beyond it (8 sectors x 5 s = 40 s).
const PENDING_TIMEOUT: Duration = Duration::from_secs(5);

/// A host that is starving for data while the producer has been silent this long finds nothing
/// valid to read: the device leaves the bus instead of answering with data it does not have.
const STALL_BEFORE_DROP: Duration = Duration::from_secs(2);
/// How long the device stays off the bus, so that the host registers the removal.
const DISCONNECT_HOLD: Duration = Duration::from_millis(1500);
const RECONNECT_POLL: Duration = Duration::from_millis(200);

/// Soft-connect and soft-disconnect of the USB device, provided by the target (the portable
/// product cannot reach the controller).
pub trait UsbLink: Sync {
    fn set_connected(&self, connected: bool);
}

/// What the product needs to present the disk: the controller driver and its soft connection.
pub struct UsbPort<D> {
    pub driver: D,
    pub link: &'static dyn UsbLink,
}

/// Raised when a reader starves while the producer is silent; consumed by the link supervisor.
static STALL: Signal<CriticalSectionRawMutex, ()> = Signal::new();

/// Forget a stall raised before the device left the bus on purpose (station change).
pub(crate) fn clear_stall() {
    STALL.reset();
}

const MSC_IDENTITY: InquiryIdentity = InquiryIdentity {
    vendor: *b"IOBEWI  ",
    product: *b"StreamBeWI      ",
    revision: *b"0001",
};

/// Decision for an unavailable sector, given how long the current READ(10) command has waited.
fn decide(status: ReadStatus, command_elapsed: Duration) -> ReadAction {
    match status {
        ReadStatus::Pending if command_elapsed < PENDING_TIMEOUT => {
            ReadAction::RetryAfter(Duration::from_millis(5))
        }
        _ => ReadAction::ZeroFill,
    }
}

/// The zero sectors served in a row, so that a long series does not fill the journal (and the blocking console)
/// with one line per sector: the first `FIRST` are logged, then one every `EVERY`, then a total when the
/// series is over. A series ends at the second READ(10) command after the last zero sector. It counts and
/// decides what to log; it changes nothing of what is served.
#[derive(Default)]
struct ZeroSeries {
    /// Sectors of the series so far.
    total: u32,
    /// Sectors of the current READ(10) command.
    in_command: u32,
}

impl ZeroSeries {
    const FIRST: u32 = 3;
    const EVERY: u32 = 128;

    /// A sector is served as zeroes. Returns its number in the series if it deserves a line.
    fn sector(&mut self) -> Option<u32> {
        self.total = self.total.saturating_add(1);
        self.in_command = self.in_command.saturating_add(1);
        (self.total <= Self::FIRST || self.total.is_multiple_of(Self::EVERY)).then_some(self.total)
    }

    /// A READ(10) command starts. Returns the total of a series that has just ended and whose sectors
    /// were not all logged one by one.
    fn command(&mut self) -> Option<u32> {
        let ended =
            (self.in_command == 0 && self.total > 0).then(|| core::mem::take(&mut self.total));
        self.in_command = 0;
        ended.filter(|total| *total > Self::FIRST)
    }

    /// The session ends: the series in progress, if its sectors were not all logged.
    fn finish(&mut self) -> Option<u32> {
        let total = core::mem::take(&mut self.total);
        self.in_command = 0;
        (total > Self::FIRST).then_some(total)
    }
}

/// Product policy for unavailable sectors: wait for data that is about to arrive, but never
/// wedge the MSC on a stalled stream; expired data is answered with zeroes. The wait budget is
/// shared by all the sectors of one READ(10) command.
struct StreamReadPolicy {
    command_start: Instant,
    stream: &'static SharedStream,
    stall: &'static Signal<CriticalSectionRawMutex, ()>,
    zeros: ZeroSeries,
    file_head: u32,
    root: u32,
    #[cfg(feature = "qual")]
    trace_left: u8,
    #[cfg(feature = "qual")]
    trace_command: Option<ReadCommand>,
    #[cfg(feature = "qual")]
    trace_finished: Instant,
}

#[cfg(feature = "qual")]
const TRACE_COMMANDS: u8 = 12;

impl StreamReadPolicy {
    fn new(
        stream: &'static SharedStream,
        stall: &'static Signal<CriticalSectionRawMutex, ()>,
    ) -> Self {
        let geometry = FAT16_CONFIG.geometry().expect("valid FAT16 config");
        Self {
            command_start: Instant::now(),
            stream,
            stall,
            zeros: ZeroSeries::default(),
            file_head: geometry.data_start_lba,
            root: geometry.data_start_lba - geometry.root_sectors,
            #[cfg(feature = "qual")]
            trace_left: TRACE_COMMANDS,
            #[cfg(feature = "qual")]
            trace_command: None,
            #[cfg(feature = "qual")]
            trace_finished: Instant::now(),
        }
    }
}

impl Drop for StreamReadPolicy {
    fn drop(&mut self) {
        if let Some(total) = self.zeros.finish() {
            log::warn!(
                "usb: ZEROFILL series ended with the session: {} sectors",
                total
            );
        }
    }
}

impl ReadPolicy for StreamReadPolicy {
    fn read_started(&mut self, command: ReadCommand) {
        #[cfg(feature = "qual")]
        {
            if self.trace_finished.elapsed() >= Duration::from_secs(2) {
                self.trace_left = TRACE_COMMANDS;
            }
            if self.trace_left != 0 {
                self.trace_left -= 1;
                self.trace_command = Some(command);
            }
        }
        self.command_start = Instant::now();
        self.stream
            .start_read(command.lba, command.blocks, self.file_head, self.root);
        if let Some(total) = self.zeros.command() {
            log::warn!("usb: ZEROFILL series ended: {} sectors", total);
        }
    }

    fn read_finished(&mut self, outcome: ReadOutcome) {
        #[cfg(feature = "qual")]
        {
            self.trace_finished = Instant::now();
        }
        #[cfg(feature = "qual")]
        let trace = self
            .trace_command
            .take()
            .map(|command| (command, self.stream.read_trace()));
        let committed = self.stream.finish_read(outcome == ReadOutcome::Completed);
        #[cfg(not(feature = "qual"))]
        let _ = committed;
        #[cfg(feature = "qual")]
        if let Some((command, trace)) = trace {
            let (anchor, origin, playback, candidate, ready) =
                trace.map_or((None, None, false, false, 0), |trace| {
                    (
                        trace.anchor,
                        trace.origin,
                        trace.playback,
                        trace.candidate,
                        trace.ready,
                    )
                });
            log::info!(
                "qual-read: lba={} blocks={} anchor={:?} origin={:?} playback={} candidate={} ready={} zero_fill={} outcome={:?} committed={} elapsed_ms={}",
                command.lba,
                command.blocks,
                anchor,
                origin,
                playback,
                candidate,
                ready,
                self.zeros.in_command,
                outcome,
                committed,
                self.command_start.elapsed().as_millis(),
            );
        }
    }

    fn unavailable(&mut self, status: ReadStatus, _sector_elapsed: Duration) -> ReadAction {
        if self.stream.read_needs_recovery(status, STALL_BEFORE_DROP) {
            self.stall.signal(());
        }
        let action = decide(status, self.command_start.elapsed());
        if action == ReadAction::ZeroFill
            && let Some(n) = self.zeros.sector()
        {
            // Operating log: a zero sector served is a lost-data event. The first ones of a series are
            // logged, then one in `EVERY`, then the total (`ZeroSeries`).
            log::warn!(
                "usb: ZEROFILL #{} status={:?} command_elapsed={} ms",
                n,
                status,
                self.command_start.elapsed().as_millis()
            );
        }
        action
    }
}

/// Takes the device off the bus when the stream stalls under a starving reader and presents it
/// again once the stream has delivered a fresh prebuffer, as at boot: the host never sees a file it
/// cannot read, and re-enumerates onto data that is current.
struct LinkSupervisor {
    stream: &'static SharedStream,
    stall: &'static Signal<CriticalSectionRawMutex, ()>,
    link: &'static dyn UsbLink,
    hold: Duration,
    poll: Duration,
}

impl LinkSupervisor {
    async fn run(&self) -> ! {
        loop {
            self.cycle().await;
        }
    }

    async fn cycle(&self) {
        self.stall.wait().await;
        let written_at_stall = self.stream.progress().0;
        let generation = self.stream.generation();
        log::info!("usb: stream stalled, leaving the bus");
        log::debug!(
            "usb: stall recovery waits for {} more bytes",
            PREBUFFER_BYTES
        );
        crate::status::usb_off_bus();
        // The player will resume at the offset it had: keep the session through the reconnection.
        self.stream.hold_session();
        self.link.set_connected(false);
        Timer::after(self.hold).await;
        while !self.stream.ready_after(written_at_stall) && self.stream.generation() == generation {
            Timer::after(self.poll).await;
        }
        if self.stream.generation() != generation {
            // A station change took over the bus while this cycle waited: it rejoins by itself.
            log::info!("usb: stall cycle superseded by a station change");
            return;
        }
        // Reads that kept waiting while the device was off the bus must not drop it again.
        self.stall.reset();
        log::info!("usb: stream back, rejoining the bus");
        self.link.set_connected(true);
        crate::status::usb_ready();
    }
}

/// Logs USB bus lifecycle events to show how far a host's enumeration gets (`usb-debug`).
#[cfg(feature = "usb-debug")]
struct BusLog;

#[cfg(feature = "usb-debug")]
impl Handler for BusLog {
    fn enabled(&mut self, enabled: bool) {
        log::info!("usb: enabled={}", enabled);
    }
    fn reset(&mut self) {
        log::info!("usb: bus reset");
    }
    fn addressed(&mut self, addr: u8) {
        log::info!("usb: addressed={}", addr);
    }
    fn configured(&mut self, configured: bool) {
        log::info!("usb: configured={}", configured);
    }
    fn suspended(&mut self, suspended: bool) {
        log::info!("usb: suspended={}", suspended);
    }
}

/// Enumerates the boot-selected USB driver once configuration and prebuffer are ready.
pub async fn serve<D>(port: UsbPort<D>)
where
    D: Driver<'static>,
{
    let UsbPort { driver, link } = port;
    // UNCONFIGURED (no Wi-Fi network saved): no stream is possible, MSC stays off.
    while !provisioning::is_configured() {
        log::info!("provisioning: UNCONFIGURED, MSC off (waiting for Improv)");
        Timer::after(Duration::from_secs(5)).await;
    }
    log::info!("provisioning: CONFIGURED");

    // The USB disk is only presented once the stream has delivered the prebuffer: a visible
    // RADIO.MP3 with no audio behind it (Wi-Fi not provisioned/connected, stream down)
    // would look like an empty file to the host. Without data there is no USB device.
    crate::status::usb_initializing();
    let mut waits = 0u32;
    while !STREAM.is_ready() {
        // One line when the wait starts, then one every 10 s: a silent stream is visible, not flooded.
        if waits.is_multiple_of(20) {
            let (written, consumed) = STREAM.progress();
            log::info!(
                "stream: waiting for the prebuffer written={} consumed={}",
                written,
                consumed
            );
        }
        waits = waits.wrapping_add(1);
        Timer::after(Duration::from_millis(500)).await;
    }

    let (written, _) = STREAM.progress();
    log::info!("stream: prebuffer bytes={}", written);
    log::info!("usb: enabling MSC for Metronic");
    crate::status::usb_ready();

    let mut usb_config = embassy_usb::Config::new(0x303A, 0x4001);
    usb_config.manufacturer = Some("IOBEWI");
    usb_config.product = Some("StreamBeWI");
    usb_config.serial_number = Some("STREAMBEWI-0001");
    // Bus-powered by the player: Wi-Fi bursts draw far more than the former 100 mA declared.
    // 500 mA is the USB 2.0 maximum for a bus-powered device.
    usb_config.max_power = 500;
    usb_config.composite_with_iads = false;
    usb_config.device_class = 0x00;
    usb_config.device_sub_class = 0x00;
    usb_config.device_protocol = 0x00;

    let config_descriptor = mk_static!([u8; 256], [0; 256]);
    let bos_descriptor = mk_static!([u8; 256], [0; 256]);
    let control_buf = mk_static!([u8; 64], [0; 64]);
    let msc_state = mk_static!(MscState<'static>, MscState::new());
    #[cfg(feature = "usb-debug")]
    let bus_log = mk_static!(BusLog, BusLog);

    let mut builder = Builder::new(
        driver,
        usb_config,
        config_descriptor,
        bos_descriptor,
        &mut [],
        control_buf,
    );

    #[cfg(feature = "usb-debug")]
    builder.handler(bus_log);

    let mut msc = MscClass::new(&mut builder, msc_state, MSC_IDENTITY);
    #[cfg(all(feature = "qual", feature = "usb-debug"))]
    let trace: &'static ReadTrace = mk_static!(ReadTrace, ReadTrace::new());
    #[cfg(all(feature = "qual", feature = "usb-debug"))]
    msc.set_read_trace(trace);
    let mut usb_device = builder.build();
    let mut disk = VirtualFat16::new(SharedStreamSource::new(&STREAM), FAT16_CONFIG)
        .expect("valid FAT16 config");

    let device_fut = usb_device.run();
    let msc_fut = async {
        if let Err(err) = msc
            .run(&mut disk, &mut StreamReadPolicy::new(&STREAM, &STALL))
            .await
        {
            log::info!("msc: fatal endpoint error: {:?}", err);
            crate::status::usb_error();
        }
    };

    let supervisor = LinkSupervisor {
        stream: &STREAM,
        stall: &STALL,
        link,
        hold: DISCONNECT_HOLD,
        poll: RECONNECT_POLL,
    };
    #[cfg(all(feature = "qual", feature = "usb-debug"))]
    let background = join(supervisor.run(), report_read_trace(trace));
    #[cfg(not(all(feature = "qual", feature = "usb-debug")))]
    let background = supervisor.run();
    join3(device_fut, msc_fut, background).await;
}

#[cfg(all(feature = "qual", feature = "usb-debug"))]
async fn report_read_trace(trace: &ReadTrace) -> ! {
    loop {
        trace.wait_started().await;
        Timer::after(Duration::from_secs(10)).await;
        let omitted = trace.freeze();
        let opening = STREAM.freeze_opening_audio();
        log::info!("msc-trace: frozen omitted={omitted}");
        while let Some(entry) = trace.pop() {
            let end = entry.end.map(|(at, outcome)| (at.as_millis(), outcome));
            log::info!(
                "msc-trace: tag={} lba={} blocks={} start_ms={} end={:?}",
                entry.tag,
                entry.lba,
                entry.blocks,
                entry.started.as_millis(),
                end
            );
        }
        if let Some(opening) = opening {
            log::info!(
                "msc-opening: origin={} written={} frame_len={} main_data_begin={} ready={:#05b} completed={:#05b} changed={:#05b}",
                opening.frame.position,
                opening.written,
                opening.frame.length,
                opening.frame.main_data_begin,
                opening.ready,
                opening.completed,
                opening.changed
            );
            use streambewi_core::opening_audio::{CHUNK_BYTES, HEAD_BYTES};
            for offset in (0..HEAD_BYTES).step_by(CHUNK_BYTES) {
                if let Some(bytes) = STREAM.opening_audio_chunk(offset) {
                    log::info!("msc-opening-data: offset={} bytes={:02x?}", offset, bytes);
                    Timer::after(Duration::from_millis(1)).await;
                }
            }
        }
        STREAM.rearm_opening_audio();
        trace.rearm();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_waits_within_the_command_budget_then_zero_fills() {
        let retry = ReadAction::RetryAfter(Duration::from_millis(5));
        assert_eq!(decide(ReadStatus::Pending, Duration::from_millis(0)), retry);
        assert_eq!(
            decide(ReadStatus::Pending, Duration::from_millis(4_999)),
            retry
        );
        assert_eq!(
            decide(ReadStatus::Pending, PENDING_TIMEOUT),
            ReadAction::ZeroFill
        );
        // Once the command has used its budget, every further sector of it is zero-filled at once.
        assert_eq!(
            decide(ReadStatus::Pending, Duration::from_secs(30)),
            ReadAction::ZeroFill
        );
    }

    #[test]
    fn expired_data_is_never_waited_for() {
        assert_eq!(
            decide(ReadStatus::Expired, Duration::from_millis(0)),
            ReadAction::ZeroFill
        );
    }

    #[test]
    fn a_new_command_gets_a_fresh_budget() {
        let stream: &'static SharedStream = Box::leak(Box::new(SharedStream::new()));
        let stall: &'static Signal<CriticalSectionRawMutex, ()> =
            Box::leak(Box::new(Signal::new()));
        let mut policy = StreamReadPolicy::new(stream, stall);
        policy.read_started(ReadCommand { lba: 0, blocks: 1 });
        assert!(matches!(
            policy.unavailable(ReadStatus::Pending, Duration::from_secs(60)),
            ReadAction::RetryAfter(_)
        ));
    }

    struct FakeLink(std::sync::Mutex<Vec<bool>>);

    impl UsbLink for FakeLink {
        fn set_connected(&self, connected: bool) {
            self.0.lock().unwrap().push(connected);
        }
    }

    #[test]
    fn closing_http_expires_reads_and_supervisor_requires_fresh_segment() {
        use crate::stream::feed_test_mp3;
        use iobewi_fat16::{FileSource, SECTOR_SIZE};

        let stream = Box::leak(Box::new(SharedStream::new()));
        let stall = Box::leak(Box::new(Signal::new()));
        let link = Box::leak(Box::new(FakeLink(Default::default())));
        let mut policy = StreamReadPolicy::new(stream, stall);
        let mut source = SharedStreamSource::new(stream);
        source.begin_session();
        feed_test_mp3(stream, 180, 0x11);
        let mut out = [0; SECTOR_SIZE];
        let head = policy.file_head;
        policy.read_started(ReadCommand {
            lba: head,
            blocks: 1,
        });
        assert_eq!(source.read_file_sector(0, &mut out), ReadStatus::Ready);
        policy.read_finished(ReadOutcome::Completed);

        stream.close_body();
        policy.read_started(ReadCommand {
            lba: head + 1,
            blocks: 1,
        });
        assert_eq!(source.read_file_sector(1, &mut out), ReadStatus::Expired);
        assert_eq!(
            policy.unavailable(ReadStatus::Expired, Duration::from_millis(0)),
            ReadAction::ZeroFill
        );
        policy.read_finished(ReadOutcome::Completed);
        assert!(stall.signaled());

        let supervisor = LinkSupervisor {
            stream,
            stall,
            link,
            hold: Duration::from_millis(20),
            poll: Duration::from_millis(5),
        };
        let exercise = embassy_futures::join::join(supervisor.cycle(), async {
            Timer::after(Duration::from_millis(5)).await;
            assert_eq!(*link.0.lock().unwrap(), vec![false]);
            source.end_session();
            stream.start_body();
            feed_test_mp3(stream, 100, 0x22);
            stream.close_body();
            stream.start_body();
            feed_test_mp3(stream, 100, 0x33);
            Timer::after(Duration::from_millis(30)).await;
            assert_eq!(*link.0.lock().unwrap(), vec![false]);
            // Same segment, no readers: the producer can accumulate the prebuffer.
            feed_test_mp3(stream, 80, 0x33);
        });
        embassy_futures::block_on(embassy_time::with_timeout(Duration::from_secs(2), exercise))
            .expect("supervisor did not reattach after a fresh segment");
        assert_eq!(*link.0.lock().unwrap(), vec![false, true]);
        assert!(!stall.signaled());
        source.begin_session();
        assert_ne!(
            stream.progress().1,
            0,
            "transport kept the playback context"
        );
    }

    #[test]
    fn a_series_logs_its_first_sectors_then_one_in_128_and_a_total_when_it_ends() {
        let mut series = ZeroSeries::default();
        let logged: Vec<u32> = (0..300).filter_map(|_| series.sector()).collect();
        assert_eq!(logged, [1, 2, 3, 128, 256], "5 lines for 300 zero sectors");
        // The command ends; the next one has zero sectors again: the series goes on.
        assert_eq!(series.command(), None);
        series.sector();
        assert_eq!(series.command(), None);
        // Two commands without any zero sector: the series is over, with its total.
        assert_eq!(series.command(), Some(301));
        assert_eq!(series.command(), None, "told once");
        // A new series starts over at one.
        assert_eq!(series.sector(), Some(1));
    }

    #[test]
    fn a_short_series_has_no_total_it_was_logged_sector_by_sector() {
        let mut series = ZeroSeries::default();
        assert_eq!((series.sector(), series.sector()), (Some(1), Some(2)));
        assert_eq!(series.command(), None);
        assert_eq!(series.command(), None, "2 sectors, both logged: no summary");
        assert_eq!(series.finish(), None);
    }

    #[test]
    fn the_end_of_the_session_reports_a_series_in_progress_once() {
        let mut series = ZeroSeries::default();
        for _ in 0..96 {
            series.sector();
        }
        assert_eq!(series.finish(), Some(96));
        assert_eq!(series.finish(), None);
    }

    #[test]
    fn limiting_the_lines_changes_nothing_of_what_is_served() {
        let stream: &'static SharedStream = Box::leak(Box::new(SharedStream::new()));
        let stall: &'static Signal<CriticalSectionRawMutex, ()> =
            Box::leak(Box::new(Signal::new()));
        let mut policy = StreamReadPolicy::new(stream, stall);
        // Expired data is zero-filled at once, every time, whatever was logged or not.
        for command in 0..4 {
            policy.read_started(ReadCommand { lba: 0, blocks: 1 });
            for sector in 0..96 {
                assert_eq!(
                    policy.unavailable(ReadStatus::Expired, Duration::from_millis(0)),
                    ReadAction::ZeroFill,
                    "command {command} sector {sector}"
                );
            }
        }
        // A sector that is only late is still waited for within the command's budget.
        policy.read_started(ReadCommand { lba: 0, blocks: 1 });
        assert!(matches!(
            policy.unavailable(ReadStatus::Pending, Duration::from_secs(60)),
            ReadAction::RetryAfter(_)
        ));
        assert_eq!(policy.zeros.total, 4 * 96, "every zero sector is counted");
    }
}
