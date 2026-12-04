//! Retention that changes while a session is open (review of #54): the frame sizes of a VBR stream
//! fall or rise sharply with the frame index full, on the real producer path (HTTP body in irregular
//! fragments, framer, FrameJoin, window) read through the MSC file source, and the held-session USB
//! recovery across the same changes.

use super::*;
use crate::stream::{SharedStream, SharedStreamSource, pump_with_limits};
use crate::stream_policy::PREBUFFER_BYTES;
use core::convert::Infallible;
use embedded_io_async::{ErrorType, Read};
use iobewi_fat16::FileSource;
use std::vec::Vec;

/// MPEG-2 Layer III, 24 kHz, mono, bit-rate index 1..=14: `3 * kbit/s` bytes, 24 to 480.
fn mpeg2(index: u8, fill: u8) -> Vec<u8> {
    const KBPS: [usize; 15] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];
    let mut f = vec![fill; 3 * KBPS[index as usize]];
    f[..4].copy_from_slice(&[0xff, 0xf3, index << 4 | 0x04, 0xc0]);
    f[4] = 0;
    f
}

fn large(_: usize) -> Vec<u8> {
    mpeg2(14, 0x41)
}

fn small(_: usize) -> Vec<u8> {
    mpeg2(1, 0x42)
}

fn mixed_small(k: usize) -> Vec<u8> {
    mpeg2([1, 2, 1, 3, 1, 1, 2][k % 7], 0x43)
}

/// `bytes` of `first` frames, then `more` bytes of `then` frames, and the header that confirms the
/// last one.
fn audio(
    bytes: usize,
    first: fn(usize) -> Vec<u8>,
    more: usize,
    then: fn(usize) -> Vec<u8>,
) -> Vec<u8> {
    let mut out = Vec::new();
    let mut k = 0;
    while out.len() < bytes {
        out.extend(first(k));
        k += 1;
    }
    while out.len() < bytes + more {
        out.extend(then(k));
        k += 1;
    }
    out.extend(&then(k)[..4]);
    out
}

/// An HTTP body served in irregular fragments, silent and open at its end.
struct Fragmented {
    data: Vec<u8>,
    pos: usize,
    turn: usize,
}

const FRAGMENTS: [usize; 7] = [1, 517, 64, 2048, 7, 1000, 383];

impl ErrorType for Fragmented {
    type Error = Infallible;
}

impl Read for Fragmented {
    async fn read(&mut self, buf: &mut [u8]) -> Result<usize, Infallible> {
        if self.pos == self.data.len() {
            Timer::after(Duration::from_secs(3600)).await;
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

fn body(data: Vec<u8>) -> Fragmented {
    Fragmented {
        data,
        pos: 0,
        turn: 0,
    }
}

async fn producer(stream: &'static SharedStream, body: &mut Fragmented) {
    pump_with_limits(
        stream,
        body,
        Duration::from_secs(30),
        Duration::from_secs(30),
    )
    .await;
    panic!("the producer stopped");
}

/// A session opens on 120 KiB of `first` frames, then the stream turns to `then` frames. The host
/// reads `burst` sectors at a time, the producer at its lead limit in between, until it has read
/// 200 KiB of `then` frames. Returns the sectors that expired before the host read them.
fn session_across(first: fn(usize) -> Vec<u8>, then: fn(usize) -> Vec<u8>, burst: u32) -> Vec<u32> {
    let stream: &'static SharedStream = Box::leak(Box::new(SharedStream::new()));
    let mut body = body(audio(120 * 1024, first, 400 * 1024, then));
    let mut source = SharedStreamSource::new(stream);
    let reader = async {
        while stream.progress().0 < PREBUFFER_BYTES {
            Timer::after(Duration::from_millis(1)).await;
        }
        source.begin_session();
        let mut expired = Vec::new();
        let mut sector = [0; SECTOR_SIZE];
        let mut index = 0u32;
        let last = (320 * 1024 / SECTOR_SIZE) as u32;
        let started = Instant::now();
        while index < last {
            assert!(
                started.elapsed() < Duration::from_secs(5),
                "stuck at {index}"
            );
            for _ in 0..burst {
                match source.read_file_sector(index, &mut sector) {
                    ReadStatus::Ready => index += 1,
                    ReadStatus::Expired => {
                        expired.push(index);
                        index += 1;
                    }
                    ReadStatus::Pending => break,
                }
            }
            // The producer reaches its lead limit before the next burst.
            Timer::after(Duration::from_millis(5)).await;
        }
        expired
    };
    match embassy_futures::block_on(embassy_futures::select::select(
        producer(stream, &mut body),
        reader,
    )) {
        embassy_futures::select::Either::Second(expired) => expired,
        embassy_futures::select::Either::First(()) => unreachable!(),
    }
}

#[test]
fn shorter_frames_never_expire_unread_sectors() {
    for then in [small as fn(usize) -> Vec<u8>, mixed_small] {
        for burst in [1, 2, 4, 8] {
            let expired = session_across(large, then, burst);
            assert!(expired.is_empty(), "burst {burst}: {expired:?}");
        }
    }
}

#[test]
fn longer_frames_never_expire_unread_sectors() {
    for burst in [1, 2, 4, 8] {
        let expired = session_across(small, large, burst);
        assert!(expired.is_empty(), "burst {burst}: {expired:?}");
    }
}

struct Link(std::sync::Mutex<Vec<bool>>);

impl UsbLink for Link {
    fn set_connected(&self, connected: bool) {
        self.0.lock().unwrap().push(connected);
    }
}

/// The host reads 100 KiB of `first` frames up to the live edge and stops; the stall recovery
/// starts, then a reconnection brings `then` frames while the disk is off the bus. No host read.
fn recovery_across(first: fn(usize) -> Vec<u8>, then: fn(usize) -> Vec<u8>) -> Vec<bool> {
    let stream: &'static SharedStream = Box::leak(Box::new(SharedStream::new()));
    let stall: &'static Signal<CriticalSectionRawMutex, ()> = Box::leak(Box::new(Signal::new()));
    let link: &'static Link = Box::leak(Box::new(Link(Default::default())));
    let mut source = SharedStreamSource::new(stream);
    let mut before = body(audio(100 * 1024, first, 0, first));
    let _ = embassy_futures::block_on(embassy_futures::select::select(
        producer(stream, &mut before),
        async {
            while stream.progress().0 < 100 * 1024 {
                Timer::after(Duration::from_millis(1)).await;
            }
        },
    ));
    source.begin_session();
    let mut sector = [0; SECTOR_SIZE];
    let mut index = 0;
    while source.read_file_sector(index, &mut sector) == ReadStatus::Ready {
        index += 1;
    }
    let read_end = stream.progress().1;
    assert!(stream.recovery_start().is_some());
    let supervisor = LinkSupervisor {
        stream,
        stall,
        link,
        hold: Duration::from_millis(20),
        poll: Duration::from_millis(5),
    };
    stall.signal(());
    let mut after = body(audio(0, then, 400 * 1024, then));
    let _ = embassy_futures::block_on(embassy_time::with_timeout(
        Duration::from_secs(5),
        embassy_futures::select::select(supervisor.cycle(), producer(stream, &mut after)),
    ));
    assert_eq!(stream.progress().1, read_end, "no host read");
    link.0.lock().unwrap().clone()
}

#[test]
fn the_recovery_rejoins_while_the_retention_shrinks() {
    assert_eq!(recovery_across(large, small), [false, true]);
}

#[test]
fn the_recovery_rejoins_while_the_retention_grows() {
    assert_eq!(recovery_across(small, large), [false, true]);
}
