//! The real producer path (HTTP body in irregular fragments, framer, FrameJoin, window) read through the
//! MSC file source: retention at low bit rates, production up to the lead limit, reconnection and drain
//! (review of #54).

use super::*;
use core::convert::Infallible;
use embedded_io_async::{ErrorType, Read};
use iobewi_fat16::FileSource;
use std::vec::Vec;

/// MPEG-1 Layer III bit rates in kbit/s, by header index.
const MPEG1_KBPS: [usize; 15] = [
    0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
];

/// One frame: header, a zero `main_data_begin` (no reservoir reference), then `fill`.
fn frame(header: [u8; 4], len: usize, fill: u8) -> Vec<u8> {
    let mut f = vec![fill; len];
    f[..4].copy_from_slice(&header);
    f[4] = 0;
    f[5] = 0;
    f
}

/// MPEG-1 Layer III, 48 kHz, stereo: `3 * kbit/s` bytes.
fn mpeg1_48k(index: usize, fill: u8) -> Vec<u8> {
    frame(
        [0xff, 0xfb, (index as u8) << 4 | 0x04, 0],
        3 * MPEG1_KBPS[index],
        fill,
    )
}

/// MPEG-1 Layer III, 44.1 kHz, stereo, no padding.
fn mpeg1_44k(index: usize, fill: u8) -> Vec<u8> {
    frame(
        [0xff, 0xfb, (index as u8) << 4, 0],
        144_000 * MPEG1_KBPS[index] / 44_100,
        fill,
    )
}

/// MPEG-2 Layer III, 8 kbit/s, 24 kHz, mono: 24 bytes, the shortest Layer III frame.
fn mpeg2_8k(fill: u8) -> Vec<u8> {
    frame([0xff, 0xf3, 0x14, 0xc0], 24, fill)
}

/// Frames up to at least `bytes`, cycling through `make`, plus the next header that confirms the last one.
fn audio(bytes: usize, make: impl Fn(usize) -> Vec<u8>) -> Vec<u8> {
    let mut out = Vec::new();
    let mut k = 0;
    while out.len() < bytes {
        out.extend(make(k));
        k += 1;
    }
    out.extend(&make(k)[..4]);
    out
}

/// An HTTP body served in irregular fragments; at its end it closes, or stays open and silent.
struct Fragmented {
    data: Vec<u8>,
    pos: usize,
    turn: usize,
    keep_open: bool,
}

const FRAGMENTS: [usize; 9] = [1, 3, 517, 64, 2048, 7, 1000, 383, 2];

impl Fragmented {
    fn new(data: Vec<u8>, keep_open: bool) -> Self {
        Self {
            data,
            pos: 0,
            turn: 0,
            keep_open,
        }
    }
}

impl ErrorType for Fragmented {
    type Error = Infallible;
}

impl Read for Fragmented {
    async fn read(&mut self, buf: &mut [u8]) -> Result<usize, Infallible> {
        if self.pos == self.data.len() {
            if self.keep_open {
                Timer::after(Duration::from_secs(3600)).await;
            }
            return Ok(0);
        }
        let n = FRAGMENTS[self.turn % FRAGMENTS.len()]
            .min(buf.len())
            .min(self.data.len() - self.pos);
        self.turn += 1;
        buf[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

/// Run the producer on `body` until it closes or for at most `limit`.
fn produce(stream: &'static SharedStream, body: &mut Fragmented, limit: Duration) {
    let _ = embassy_futures::block_on(embassy_time::with_timeout(
        limit,
        pump_with_limits(
            stream,
            body,
            Duration::from_secs(30),
            Duration::from_secs(30),
        ),
    ));
}

/// Read `index` until it is no longer pending, for at most `limit`.
async fn read_when_ready(
    source: &mut SharedStreamSource,
    index: u32,
    out: &mut [u8; SECTOR_SIZE],
    limit: Duration,
) -> ReadStatus {
    let start = Instant::now();
    loop {
        let status = source.read_file_sector(index, out);
        if status != ReadStatus::Pending || start.elapsed() >= limit {
            return status;
        }
        Timer::after(Duration::from_millis(1)).await;
    }
}

fn fresh() -> &'static SharedStream {
    Box::leak(Box::new(SharedStream::new()))
}

// ---- P1-2: retention bounded by the frame index ------------------------------------------------

#[test]
fn a_low_rate_session_starts_and_progresses_inside_the_retained_frames() {
    let stream = fresh();
    produce(
        stream,
        &mut Fragmented::new(audio(240 * 1024, |_| mpeg2_8k(0x31)), false),
        Duration::from_secs(5),
    );
    let mut source = SharedStreamSource::new(stream);
    source.begin_session();
    let mut sector = [0; SECTOR_SIZE];
    assert_eq!(source.read_file_sector(0, &mut sector), ReadStatus::Ready);
    assert_eq!(
        &sector[..4],
        &[0xff, 0xf3, 0x14, 0xc0],
        "sector 0 starts on a frame"
    );
    let first = sector;
    // The host pauses while the station keeps sending: what it has not read yet must not expire.
    produce(
        stream,
        &mut Fragmented::new(audio(120 * 1024, |_| mpeg2_8k(0x32)), true),
        Duration::from_millis(300),
    );
    assert_eq!(source.read_file_sector(0, &mut sector), ReadStatus::Ready);
    assert_eq!(sector, first, "a re-read of sector 0 serves the same bytes");
    let mut index = 1;
    while source.read_file_sector(index, &mut sector) == ReadStatus::Ready {
        index += 1;
    }
    assert!(index >= 8, "the session progresses: {index} sectors");
    assert_eq!(
        source.read_file_sector(index, &mut sector),
        ReadStatus::Pending
    );
}

/// Produce on `body` until `done` holds; the written position then.
fn produce_until(
    stream: &'static SharedStream,
    body: &mut Fragmented,
    done: impl Fn() -> bool,
) -> u64 {
    let reached = embassy_futures::block_on(embassy_futures::select::select(
        pump_with_limits(
            stream,
            body,
            Duration::from_secs(30),
            Duration::from_secs(30),
        ),
        async {
            while !done() {
                Timer::after(Duration::from_millis(1)).await;
            }
            stream.progress().0
        },
    ));
    match reached {
        embassy_futures::select::Either::Second(written) => written,
        embassy_futures::select::Either::First(_) => panic!("the body ended first"),
    }
}

#[test]
fn a_low_rate_prebuffer_completes_at_start_and_after_a_station_change() {
    // The prebuffer is a share of what the window retains, which only grows with the data written:
    // it completes once the frame index fills, without waiting for 64 KiB.
    let stream = fresh();
    let mut body = Fragmented::new(audio(400 * 1024, |_| mpeg2_8k(0x71)), true);
    let ready_at = produce_until(stream, &mut body, || stream.is_ready());
    assert!(ready_at < PREBUFFER_BYTES, "ready at {ready_at}");
    assert!(ready_at >= stream.prebuffer());
    let live = stream.begin_station_change();
    let mut body = Fragmented::new(audio(400 * 1024, |_| mpeg2_8k(0x72)), true);
    let back_at = produce_until(stream, &mut body, || {
        stream.progress().0 >= live + stream.prebuffer()
    });
    assert!(
        back_at - live < PREBUFFER_BYTES,
        "disk back after {} bytes",
        back_at - live
    );
}

// ---- P2-2: production reaches what the file source waits for -----------------------------------

fn reaches_the_last_reachable_sectors(make: fn(usize) -> Vec<u8>) {
    let stream = fresh();
    let mut body = Fragmented::new(audio(800 * 1024, make), true);
    let mut source = SharedStreamSource::new(stream);
    let mut sector = [0; SECTOR_SIZE];
    let statuses = embassy_futures::block_on(embassy_futures::select::select(
        pump_with_limits(
            stream,
            &mut body,
            Duration::from_secs(30),
            Duration::from_secs(30),
        ),
        async {
            while stream.progress().0 < PREBUFFER_BYTES {
                Timer::after(Duration::from_millis(1)).await;
            }
            source.begin_session();
            // First audio read of the session far into the file, then forward from there.
            let mut statuses = Vec::new();
            for index in 157..=162 {
                let status =
                    read_when_ready(&mut source, index, &mut sector, Duration::from_millis(500))
                        .await;
                statuses.push((index, status));
            }
            statuses
        },
    ));
    let embassy_futures::select::Either::Second(statuses) = statuses else {
        panic!("the producer stopped");
    };
    for (index, status) in statuses {
        assert_eq!(status, ReadStatus::Ready, "sector {index}");
    }
}

#[test]
fn production_reaches_sector_157_cbr() {
    reaches_the_last_reachable_sectors(|_| mpeg1_48k(9, 0x41));
}

#[test]
fn production_reaches_sector_157_vbr() {
    const RATES: [usize; 7] = [5, 14, 1, 9, 12, 3, 10];
    reaches_the_last_reachable_sectors(|k| mpeg1_48k(RATES[k % RATES.len()], 0x42));
}

// ---- P2-1: reconnection and drain keep the published frames ------------------------------------

fn reconnection_keeps_published_frames(next: fn(usize) -> Vec<u8>) {
    let stream = fresh();
    produce(
        stream,
        &mut Fragmented::new(audio(160 * 1024, |_| mpeg1_48k(9, 0x51)), false),
        Duration::from_secs(5),
    );
    let mut source = SharedStreamSource::new(stream);
    source.begin_session();
    let mut first = [0; SECTOR_SIZE];
    assert_eq!(source.read_file_sector(0, &mut first), ReadStatus::Ready);
    let before = stream.progress().0;
    // A new HTTP body of the same station.
    produce(
        stream,
        &mut Fragmented::new(audio(16 * 1024, next), false),
        Duration::from_secs(5),
    );
    let mut sector = [0; SECTOR_SIZE];
    assert_eq!(source.read_file_sector(0, &mut sector), ReadStatus::Ready);
    assert_eq!(
        sector, first,
        "the frames read before the reconnection are kept"
    );
    assert!(
        stream.progress().0 > before,
        "the new body's frames are published"
    );
    let mut index = 1;
    while source.read_file_sector(index, &mut sector) == ReadStatus::Ready {
        index += 1;
    }
    assert!(
        u64::from(index) * SECTOR_SIZE as u64
            > before - stream.inner.lock(|c| c.borrow().session().unwrap().base) - 4096,
        "reads go on into the new body: {index}"
    );
}

#[test]
fn reconnection_with_the_same_format_keeps_published_frames() {
    reconnection_keeps_published_frames(|_| mpeg1_48k(9, 0x52));
}

#[test]
fn reconnection_from_48_to_44_1_khz_keeps_published_frames() {
    reconnection_keeps_published_frames(|_| mpeg1_44k(9, 0x53));
}

#[test]
fn the_join_after_a_drain_keeps_the_window_and_appends_whole_frames() {
    let stream = fresh();
    let mut source = SharedStreamSource::new(stream);
    produce(
        stream,
        &mut Fragmented::new(audio(140 * 1024, |_| mpeg1_48k(9, 0x61)), false),
        Duration::from_secs(5),
    );
    source.begin_session();
    let mut first = [0; SECTOR_SIZE];
    assert_eq!(source.read_file_sector(0, &mut first), ReadStatus::Ready);
    let mut body = Fragmented::new(audio(800 * 1024, |_| mpeg1_48k(9, 0x62)), true);
    let mut sector = [0; SECTOR_SIZE];
    let (written_full, read_after, probe) = embassy_futures::block_on(async {
        let (_, out) = embassy_futures::join::join(
            embassy_time::with_timeout(
                Duration::from_millis(700),
                pump_with_limits(
                    stream,
                    &mut body,
                    Duration::from_millis(50),
                    Duration::from_secs(30),
                ),
            ),
            async {
                // The host stays away long enough for the producer to drain, then reads on.
                Timer::after(Duration::from_millis(300)).await;
                let full = stream.progress().0;
                let mut again = [0; SECTOR_SIZE];
                assert_eq!(source.read_file_sector(0, &mut again), ReadStatus::Ready);
                assert_eq!(again, first, "the drain kept the window");
                let base = stream.inner.lock(|c| c.borrow().session().unwrap().base);
                let mut probe = None;
                let mut index = 1;
                while read_when_ready(&mut source, index, &mut sector, Duration::from_millis(100))
                    .await
                    == ReadStatus::Ready
                {
                    index += 1;
                    if probe.is_none() && base + u64::from(index) * SECTOR_SIZE as u64 > full + 4 {
                        // The first bytes appended after the drain, read while they are retained.
                        let mut bytes = [0; 4];
                        let status = stream
                            .inner
                            .lock(|c| c.borrow_mut().read(full - base, &mut bytes));
                        probe = Some((alloc::format!("{status:?}"), bytes));
                    }
                }
                (full, base + u64::from(index) * SECTOR_SIZE as u64, probe)
            },
        )
        .await;
        out
    });
    assert!(
        read_after > written_full + 4096,
        "reads continue past the drained edge"
    );
    let (status, bytes) = probe.expect("reads reached the drained edge");
    assert_eq!(status, "Ready");
    assert_eq!(
        bytes,
        [0xff, 0xfb, 0x94, 0],
        "the first appended byte starts a frame"
    );
}
