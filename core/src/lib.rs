#![cfg_attr(not(test), no_std)]

//! StreamBeWI's virtual file and its command-boundary playback policy.

#[cfg(all(feature = "qual", feature = "usb-debug"))]
pub mod opening_audio;
#[cfg(all(feature = "qual", feature = "usb-debug"))]
use crate::opening_audio::OpeningAudio;
use core::ops::Range;
use iobewi_fat16::{ReadStatus, SECTOR_SIZE};
use iobewi_mp3_stream::{
    Consumer, Mp3Stream, OriginPolicy, ReadStatus as AudioStatus, index_capacity,
};

pub use iobewi_fat16::{Fat16Config, Geometry};

pub const RING_CAPACITY: usize = 96 * 1024;
pub const PREBUFFER_BYTES: u64 = 64 * 1024;
const ORIGIN: OriginPolicy = OriginPolicy::new(PREBUFFER_BYTES, 60 * 1024).with_fallback(4 * 1024);
const HEAD_SECTORS: u32 = 8;
const FAR_AHEAD_BYTES: u64 = 1024 * 1024;
const FILE_SECTORS: u32 = (1024 * 1024 * 1024 / SECTOR_SIZE) as u32;
const TAIL_START: u32 = FILE_SECTORS - 2048;

pub const FAT16_CONFIG: Fat16Config = Fat16Config {
    sectors_per_cluster: 64,
    file_cluster_count: 32_768,
    root_entries: 32,
    file_name: *b"RADIO   MP3",
    volume_label: *b"RADIOUSB   ",
    volume_serial: 0x5241_4449,
};

pub type Stream = Mp3Stream<RING_CAPACITY, { index_capacity(RING_CAPACITY) }>;

struct Mapping {
    anchor: u32,
    consumer: Consumer,
}

impl Mapping {
    fn offset(&self, sector: u32) -> Option<u64> {
        sector
            .checked_sub(self.anchor)
            .map(|offset| u64::from(offset) * SECTOR_SIZE as u64)
    }
}

struct Command {
    /// Eligible for advancing the confirmed playback range and initiating recovery.
    playback: bool,
    served: Option<Range<u32>>,
    sectors: Range<u32>,
    /// Candidate used only by this READ(10) until it completes with audio.
    candidate: Option<Mapping>,
    /// The first audio sector may retry origin selection while it is Pending.
    pending_anchor: Option<u32>,
    #[cfg(feature = "qual")]
    ready_sectors: u32,
    #[cfg(all(feature = "qual", feature = "usb-debug"))]
    opening_mask: u8,
}

#[cfg(feature = "qual")]
#[derive(Debug)]
pub struct ReadTrace {
    pub anchor: Option<u32>,
    pub origin: Option<u64>,
    pub playback: bool,
    pub candidate: bool,
    pub ready: u32,
}

pub struct Live {
    pub audio: Stream,
    body_closed: bool,
    mapping: Option<Mapping>,
    /// Latest completed contiguous range of actual audio, bounded to the current mapping.
    previous: Option<Range<u32>>,
    /// One completed forward read awaiting confirmation by the next command.
    forward: Option<Range<u32>>,
    consumed: u64,
    probe: u8,
    command: Option<Command>,
    #[cfg(all(feature = "qual", feature = "usb-debug"))]
    pub opening_audio: OpeningAudio,
}

impl Live {
    // Public only across the classic crate boundary; the PR keeps `Live` crate-private.
    #[allow(clippy::new_without_default)]
    pub const fn new() -> Self {
        Self {
            audio: Stream::new(),
            body_closed: false,
            mapping: None,
            previous: None,
            forward: None,
            consumed: 0,
            probe: 0,
            command: None,
            #[cfg(all(feature = "qual", feature = "usb-debug"))]
            opening_audio: OpeningAudio::new(),
        }
    }

    pub fn progress(&self) -> (u64, u64) {
        (self.audio.written(), self.consumed)
    }

    pub fn ready_after(&self, checkpoint: u64) -> bool {
        !self.body_closed
            && self.audio.frames().next().is_some_and(|first| {
                self.audio
                    .written()
                    .saturating_sub(first.position.max(checkpoint))
                    >= PREBUFFER_BYTES
            })
            && self.audio.select_origin(ORIGIN).is_some()
    }

    pub fn start_body(&mut self) {
        self.audio.discontinuity();
        self.body_closed = false;
    }

    pub fn close_body(&mut self) {
        // Immediately fence readers. The framer is reset before any new input.
        self.body_closed = true;
    }

    pub fn reset_reader(&mut self) {
        self.mapping = None;
        self.previous = None;
        self.consumed = 0;
        self.reset_transport();
    }

    pub fn reset_transport(&mut self) {
        self.probe = 0;
        self.command = None;
        self.forward = None;
    }

    pub fn start_command(&mut self, lba: u32, blocks: u32, head: u32, root: u32) {
        self.command = None;
        if blocks == 0 {
            self.probe = 0;
            return;
        }

        // Match command starts, independent of sector retry callbacks.
        let (step, opening) = match (self.probe, lba, blocks) {
            (1, iobewi_fat16::RESERVED_SECTORS, 1) => (2, false),
            (2, lba, 1) if lba == root => (3, false),
            (3, lba, _) if lba == head => (0, true),
            (_, lba, 1) if lba == root => (1, false),
            _ => (0, false),
        };
        self.probe = step;

        // A metadata-only command needs no mapping. For a command spanning the
        // directory and file, decide before sending any sector.
        if lba.saturating_add(blocks) <= head {
            return;
        }
        let sector = lba.saturating_sub(head);
        if sector >= TAIL_START {
            return;
        }

        let continuation = self
            .previous
            .as_ref()
            .is_some_and(|range| (range.start..=range.end).contains(&sector));
        let expired = self.mapping.as_ref().is_some_and(|mapping| {
            mapping.offset(sector).is_none_or(|offset| {
                self.body_closed
                    || self.audio.read(&mapping.consumer, offset, &mut [0]) == AudioStatus::Expired
            })
        });
        let opening = opening || (sector == 0 && self.mapping.is_none());
        let resume = sector != 0 && continuation && expired;
        let needs_origin = resume || (opening && (expired || self.mapping.is_none()));
        let mut candidate = None;
        if (opening || resume)
            && !self.body_closed
            && let Some(consumer) = self.audio.open_consumer(ORIGIN)
        {
            // A reissued complete metadata sequence after a short open can
            // renew it once at least a sector of fresh origin is available.
            let replace = needs_origin
                || self.mapping.as_ref().is_some_and(|old| {
                    old.anchor != 0
                        || self
                            .previous
                            .as_ref()
                            .is_some_and(|range| range.end > HEAD_SECTORS)
                        || consumer.origin().position
                            >= old
                                .consumer
                                .origin()
                                .position
                                .saturating_add(SECTOR_SIZE as u64)
                });
            if replace {
                candidate = Some(Mapping {
                    anchor: sector,
                    consumer,
                });
            }
        }

        self.command = Some(Command {
            playback: opening || continuation,
            served: None,
            sectors: sector..lba.saturating_add(blocks).saturating_sub(head),
            pending_anchor: (needs_origin && candidate.is_none()).then_some(sector),
            candidate,
            #[cfg(feature = "qual")]
            ready_sectors: 0,
            #[cfg(all(feature = "qual", feature = "usb-debug"))]
            opening_mask: 0,
        });
    }

    pub fn recovering_read(&self) -> bool {
        self.command
            .as_ref()
            .is_some_and(|command| command.playback)
    }

    pub fn segment_expired(&self) -> bool {
        self.body_closed
            || self
                .command
                .as_ref()
                .and_then(|command| command.candidate.as_ref())
                .or(self.mapping.as_ref())
                .is_some_and(|mapping| {
                    let edge = self.audio.written() - mapping.consumer.origin().position;
                    self.audio.read(&mapping.consumer, edge, &mut [0]) == AudioStatus::Expired
                })
    }

    pub fn finish_command(&mut self, completed: bool) -> bool {
        let command = self.command.take();
        let forward = self.forward.take();
        if !completed {
            self.probe = 0;
            return false;
        }
        #[cfg(all(feature = "qual", feature = "usb-debug"))]
        if let Some(command) = &command {
            self.opening_audio.complete(command.opening_mask);
        }
        let Some(Command {
            served: Some(range),
            candidate,
            playback,
            sectors,
            ..
        }) = command
        else {
            return false;
        };
        if !playback {
            // A lone probe cannot move the cursor. Require two fully served,
            // adjacent commands beyond the last confirmed range.
            if range != sectors || self.previous.as_ref().is_none_or(|p| range.start <= p.end) {
                return false;
            }
            if !forward.is_some_and(|previous| previous.end == range.start) {
                self.forward = Some(range);
                return false;
            }
        }
        if let Some(mapping) = candidate {
            self.mapping = Some(mapping);
            self.previous = None;
            self.consumed = 0;
        }
        let mapping = self.mapping.as_ref().expect("served audio had a mapping");
        let absolute_end = mapping.consumer.origin().position + mapping.offset(range.end).unwrap();
        self.consumed = self.consumed.max(absolute_end);
        if self
            .previous
            .as_ref()
            .is_none_or(|previous| range.end > previous.end)
        {
            self.previous = Some(range);
        }
        true
    }

    #[cfg(feature = "qual")]
    pub fn read_trace(&self) -> Option<ReadTrace> {
        let command = self.command.as_ref()?;
        let mapping = command.candidate.as_ref().or(self.mapping.as_ref());
        Some(ReadTrace {
            anchor: mapping.map(|entry| entry.anchor),
            origin: mapping.map(|entry| entry.consumer.origin().position),
            playback: command.playback,
            candidate: command.candidate.is_some(),
            ready: command.ready_sectors,
        })
    }

    pub fn read_sector(&mut self, sector: u32, out: &mut [u8; SECTOR_SIZE]) -> ReadStatus {
        out.fill(0);
        let Some(command) = &mut self.command else {
            return ReadStatus::Expired;
        };
        if sector >= TAIL_START || self.body_closed {
            return ReadStatus::Expired;
        }
        if let Some(anchor) = command.pending_anchor {
            if sector != anchor {
                // MSC has moved past the first sector. This command can no
                // longer start serving audio from a new origin.
                return ReadStatus::Expired;
            }
            let Some(consumer) = self.audio.open_consumer(ORIGIN) else {
                return ReadStatus::Pending;
            };
            command.candidate = Some(Mapping { anchor, consumer });
            command.pending_anchor = None;
        }
        let Some(mapping) = command.candidate.as_ref().or(self.mapping.as_ref()) else {
            return ReadStatus::Expired;
        };
        let Some(offset) = mapping.offset(sector) else {
            return ReadStatus::Expired;
        };
        if mapping.consumer.origin().position.saturating_add(offset)
            > self.audio.written().saturating_add(FAR_AHEAD_BYTES)
        {
            return ReadStatus::Expired;
        }

        match self.audio.read(&mapping.consumer, offset, out) {
            AudioStatus::Ready => {
                #[cfg(all(feature = "qual", feature = "usb-debug"))]
                if mapping.anchor == 0 {
                    command.opening_mask |= self.opening_audio.record(
                        command.candidate.is_some(),
                        mapping.consumer.origin(),
                        self.audio.written(),
                        sector,
                        out,
                    );
                }
                #[cfg(feature = "qual")]
                {
                    command.ready_sectors += 1;
                }
                if let Some(range) = &mut command.served
                    && range.end == sector
                {
                    range.end = sector + 1;
                } else {
                    command.served = Some(sector..sector + 1);
                }
                ReadStatus::Ready
            }
            AudioStatus::Pending => ReadStatus::Pending,
            AudioStatus::Expired => ReadStatus::Expired,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: u32 = 261;
    const ROOT: u32 = 259;

    fn feed(live: &mut Live, frames: usize, tag: u8) {
        let mut frame = [tag; 384];
        frame[..6].copy_from_slice(&[0xff, 0xfb, 0x94, 0, 0, 0]);
        for _ in 0..frames {
            live.audio.push(&frame);
        }
    }

    fn read(live: &mut Live, sector: u32) -> (ReadStatus, [u8; SECTOR_SIZE]) {
        live.start_command(HEAD + sector, 1, HEAD, ROOT);
        let mut out = [0xff; SECTOR_SIZE];
        let status = live.read_sector(sector, &mut out);
        live.finish_command(true);
        (status, out)
    }

    fn open_hint(live: &mut Live) {
        for lba in [ROOT, 1, ROOT] {
            live.start_command(lba, 1, HEAD, ROOT);
            assert!(!live.finish_command(true));
        }
    }

    fn open(live: &mut Live) -> (ReadStatus, [u8; SECTOR_SIZE]) {
        open_hint(live);
        read(live, 0)
    }

    #[test]
    fn aborted_open_preserves_the_committed_mapping_and_progress() {
        let mut live = Live::new();
        feed(&mut live, 180, 0x11);
        assert_eq!(open(&mut live).0, ReadStatus::Ready);
        for sector in 1..16 {
            assert_eq!(read(&mut live, sector).0, ReadStatus::Ready);
        }
        let committed = live.mapping.as_ref().unwrap().consumer.origin();
        let consumed = live.progress().1;
        feed(&mut live, 32, 0x22);
        open_hint(&mut live);
        live.start_command(HEAD, 1, HEAD, ROOT);
        let mut out = [0; SECTOR_SIZE];
        assert_eq!(live.read_sector(0, &mut out), ReadStatus::Ready);
        assert_ne!(
            live.command
                .as_ref()
                .unwrap()
                .candidate
                .as_ref()
                .unwrap()
                .consumer
                .origin(),
            committed
        );
        assert!(!live.finish_command(false));
        assert_eq!(live.mapping.as_ref().unwrap().consumer.origin(), committed);
        assert_eq!(live.previous, Some(15..16));
        assert_eq!(live.progress().1, consumed);
        assert_eq!(read(&mut live, 16).0, ReadStatus::Ready);
    }

    #[test]
    fn pending_head_selects_one_origin_before_its_first_audio_sector() {
        let mut live = Live::new();
        live.start_command(HEAD, 2, HEAD, ROOT);
        let mut out = [0xff; SECTOR_SIZE];
        assert_eq!(live.read_sector(0, &mut out), ReadStatus::Pending);
        assert_eq!(out, [0; SECTOR_SIZE]);
        feed(&mut live, 180, 0x11);
        assert_eq!(live.read_sector(0, &mut out), ReadStatus::Ready);
        let mut expected = [0; SECTOR_SIZE];
        let origin = live
            .command
            .as_ref()
            .unwrap()
            .candidate
            .as_ref()
            .unwrap()
            .consumer
            .origin();
        feed(&mut live, 30, 0x22);
        assert_eq!(
            live.audio.read_at(origin.position + 512, &mut expected),
            AudioStatus::Ready
        );
        assert_eq!(live.read_sector(1, &mut out), ReadStatus::Ready);
        assert_eq!(out, expected);
        assert!(live.mapping.is_none());
        assert!(live.finish_command(true));
        assert_eq!(live.mapping.as_ref().unwrap().consumer.origin(), origin);
        assert_eq!(live.previous, Some(0..2));
    }

    #[test]
    fn a_zero_filled_head_cannot_acquire_a_mapping_at_a_later_sector() {
        let mut live = Live::new();
        live.start_command(HEAD, 2, HEAD, ROOT);
        let mut out = [0; SECTOR_SIZE];
        assert_eq!(live.read_sector(0, &mut out), ReadStatus::Pending);
        feed(&mut live, 180, 0x11);
        assert_eq!(live.read_sector(1, &mut out), ReadStatus::Expired);
        assert_eq!(out, [0; SECTOR_SIZE]);
        assert!(!live.finish_command(true));
        assert!(live.mapping.is_none());
    }

    #[test]
    fn committed_resume_discards_the_old_range_and_rejects_backward_reanchor() {
        let mut live = Live::new();
        feed(&mut live, 180, 0x11);
        live.start_command(HEAD, 8, HEAD, ROOT);
        let mut out = [0; SECTOR_SIZE];
        for sector in 0..8 {
            assert_eq!(live.read_sector(sector, &mut out), ReadStatus::Ready);
        }
        assert!(live.finish_command(true));
        live.start_command(HEAD + 8, 16, HEAD, ROOT);
        for sector in 8..24 {
            assert_eq!(live.read_sector(sector, &mut out), ReadStatus::Ready);
        }
        assert!(live.finish_command(true));
        assert_eq!(live.previous, Some(8..24));
        feed(&mut live, 300, 0x22);
        assert_eq!(read(&mut live, 16).0, ReadStatus::Ready);
        assert_eq!(live.previous, Some(16..17));
        assert_eq!(read(&mut live, 12), (ReadStatus::Expired, [0; SECTOR_SIZE]));
        assert_eq!(live.mapping.as_ref().unwrap().anchor, 16);
    }

    #[test]
    fn a_reattached_short_playback_resumes_at_sector_three() {
        let mut live = Live::new();
        feed(&mut live, 180, 0x11);
        for sector in 0..3 {
            assert_eq!(read(&mut live, sector).0, ReadStatus::Ready);
        }
        live.close_body();
        live.reset_transport();
        live.start_body();
        feed(&mut live, 180, 0x22);
        assert!(live.ready_after(0));
        let (status, out) = read(&mut live, 3);
        assert_eq!(status, ReadStatus::Ready);
        assert_eq!(out[10], 0x22);
        assert_eq!(live.mapping.as_ref().unwrap().anchor, 3);
        assert_eq!(live.previous, Some(3..4));
    }

    fn read_four(live: &mut Live, first: u32) -> bool {
        live.start_command(HEAD + first, 4, HEAD, ROOT);
        for sector in first..first + 4 {
            let mut out = [0; SECTOR_SIZE];
            assert_eq!(live.read_sector(sector, &mut out), ReadStatus::Ready);
        }
        live.finish_command(true)
    }

    #[test]
    fn two_completed_audio_reads_reacquire_progress_after_a_gap() {
        let mut live = Live::new();
        feed(&mut live, 180, 0x11);
        assert!(read_four(&mut live, 0));
        let before = live.progress().1;
        assert!(!read_four(&mut live, 5));
        assert_eq!(live.progress().1, before);
        assert!(read_four(&mut live, 9));
        assert_eq!(live.previous, Some(9..13));
        assert!(read_four(&mut live, 13));
        assert_eq!(live.previous, Some(13..17));
        feed(&mut live, 300, 0x22);
        let (status, out) = read(&mut live, 17);
        assert_eq!(status, ReadStatus::Ready);
        assert_eq!(out[10], 0x22);
        assert_eq!(live.mapping.as_ref().unwrap().anchor, 17);
    }

    #[test]
    fn a_single_probe_or_an_aborted_followup_does_not_authorize_reanchoring() {
        let mut live = Live::new();
        feed(&mut live, 180, 0x11);
        assert!(read_four(&mut live, 0));
        assert!(!read_four(&mut live, 5));
        live.start_command(HEAD + 9, 1, HEAD, ROOT);
        assert_eq!(
            live.read_sector(9, &mut [0; SECTOR_SIZE]),
            ReadStatus::Ready
        );
        assert!(!live.finish_command(false));
        assert!(!read_four(&mut live, 9));
        assert_eq!(live.previous, Some(0..4));
        feed(&mut live, 300, 0x22);
        assert_eq!(read(&mut live, 13), (ReadStatus::Expired, [0; SECTOR_SIZE]));
        assert_eq!(live.mapping.as_ref().unwrap().anchor, 0);
    }

    #[test]
    fn short_open_retries_and_duplicate_head_reads_have_stable_audio() {
        let mut live = Live::new();
        feed(&mut live, 180, 0x11);
        let first = open(&mut live);
        assert_eq!(first.0, ReadStatus::Ready);
        let origin = live.mapping.as_ref().unwrap().consumer.origin();
        for sector in [0, 1, 2, 0] {
            let got = read(&mut live, sector);
            assert_eq!(got.0, ReadStatus::Ready);
            if sector == 0 {
                assert_eq!(got, first);
            }
            assert_eq!(live.mapping.as_ref().unwrap().consumer.origin(), origin);
        }
        feed(&mut live, 180, 0x22);
        let retry = open(&mut live);
        assert_eq!(retry.0, ReadStatus::Ready);
        assert_ne!(retry.1, first.1);
        assert_eq!(read(&mut live, 0), retry);
        assert_eq!(read(&mut live, 1).0, ReadStatus::Ready);
        assert_eq!(read(&mut live, 2).0, ReadStatus::Ready);
        assert_eq!(read(&mut live, 0), retry);
    }

    #[test]
    fn metadata_then_head_reopens_after_established_playback() {
        let mut live = Live::new();
        feed(&mut live, 180, 0x11);
        let original = open(&mut live);
        for sector in 1..16 {
            assert_eq!(read(&mut live, sector).0, ReadStatus::Ready);
        }
        assert_eq!(live.previous, Some(15..16));
        feed(&mut live, 32, 0x22);
        assert_eq!(read(&mut live, 0), original);
        assert_eq!(live.previous, Some(15..16));
        let old_origin = live.mapping.as_ref().unwrap().consumer.origin();
        let reopened = open(&mut live);
        assert_eq!(reopened.0, ReadStatus::Ready);
        assert!(live.mapping.as_ref().unwrap().consumer.origin().position > old_origin.position);
        assert_eq!(live.previous, Some(0..1));
        assert_eq!(read(&mut live, 0), reopened);
    }

    #[test]
    fn pause_uses_the_retained_offset_then_only_rebases_a_known_continuation() {
        let mut live = Live::new();
        feed(&mut live, 180, 0x11);
        let mut out = [0; SECTOR_SIZE];
        for first in (0..1096).step_by(8) {
            live.start_command(HEAD + first, 8, HEAD, ROOT);
            for sector in first..first + 8 {
                assert_eq!(live.read_sector(sector, &mut out), ReadStatus::Ready);
            }
            assert!(live.finish_command(true));
            feed(&mut live, 11, 0x11);
        }
        let retained = read(&mut live, 1096);
        assert_eq!(retained.0, ReadStatus::Ready);
        assert_eq!(read(&mut live, 1096), retained);
        let origin = live.mapping.as_ref().unwrap().consumer.origin();
        feed(&mut live, 300, 0x22);

        let previous = live.previous.clone();
        let beyond = read(&mut live, 80_000);
        assert_eq!(beyond, (ReadStatus::Expired, [0; SECTOR_SIZE]));
        assert_eq!(live.previous, previous);
        assert_eq!(live.mapping.as_ref().unwrap().consumer.origin(), origin);
        let resumed = read(&mut live, 1096);
        assert_eq!(resumed.0, ReadStatus::Ready);
        assert_ne!(resumed.1, retained.1);
        assert_eq!(live.mapping.as_ref().unwrap().anchor, 1096);
        assert_eq!(read(&mut live, 1096), resumed);
        assert_eq!(read(&mut live, 1097).0, ReadStatus::Ready);
    }

    #[test]
    fn a_read_keeps_its_mapping_through_overwrite_and_zeros_only_expired_sectors() {
        let mut live = Live::new();
        feed(&mut live, 180, 0x11);
        live.start_command(HEAD, 3, HEAD, ROOT);
        let base = live
            .command
            .as_ref()
            .unwrap()
            .candidate
            .as_ref()
            .unwrap()
            .consumer
            .origin()
            .position;
        let mut out = [0; SECTOR_SIZE];
        assert_eq!(live.read_sector(0, &mut out), ReadStatus::Ready);
        while live.audio.written().saturating_sub(RING_CAPACITY as u64) <= base + 512 {
            feed(&mut live, 1, 0x22);
        }
        assert_eq!(live.read_sector(1, &mut out), ReadStatus::Expired);
        assert_eq!(out, [0; SECTOR_SIZE]);
        assert_eq!(live.read_sector(2, &mut out), ReadStatus::Ready);
        let mut expected = [0; SECTOR_SIZE];
        assert_eq!(
            live.audio.read_at(base + 1024, &mut expected),
            AudioStatus::Ready
        );
        assert_eq!(out, expected);
        assert_eq!(
            live.command
                .as_ref()
                .unwrap()
                .candidate
                .as_ref()
                .unwrap()
                .consumer
                .origin()
                .position,
            base
        );
        assert!(live.mapping.is_none());
        assert!(live.finish_command(true));
        assert_eq!(live.previous, Some(2..3));
    }

    #[test]
    fn cold_probes_zero_fills_and_cancelled_reads_do_not_commit_progress() {
        let mut live = Live::new();
        feed(&mut live, 180, 0x11);
        assert_eq!(
            read(&mut live, 1096),
            (ReadStatus::Expired, [0; SECTOR_SIZE])
        );
        assert!(live.mapping.is_none());
        live.start_command(HEAD, 1, HEAD, ROOT);
        assert_eq!(
            live.read_sector(0, &mut [0; SECTOR_SIZE]),
            ReadStatus::Ready
        );
        assert!(!live.finish_command(false));
        assert!(live.previous.is_none());
        assert_eq!(live.consumed, 0);
        assert_eq!(read(&mut live, 0).0, ReadStatus::Ready);
        let before = live.progress();
        live.close_body();
        assert_eq!(read(&mut live, 1), (ReadStatus::Expired, [0; SECTOR_SIZE]));
        assert_eq!(live.progress(), before);
        assert_eq!(live.previous, Some(0..1));
    }

    #[test]
    fn vbr_wrap_still_opens_on_a_confirmed_frame() {
        let mut live = Live::new();
        let mut cbr = [0x11; 384];
        cbr[..6].copy_from_slice(&[0xff, 0xfb, 0x94, 0, 0, 0]);
        let mut vbr = [0x22; 577];
        vbr[..6].copy_from_slice(&[0xff, 0xfb, 0xb6, 0, 1, 0]);
        for _ in 0..250 {
            live.audio.push(&cbr);
            live.audio.push(&vbr);
        }
        let (status, out) = open(&mut live);
        assert_eq!(status, ReadStatus::Ready);
        assert_eq!(out[..6], cbr[..6]);
        let origin = live.mapping.as_ref().unwrap().consumer.origin();
        assert_eq!(origin.main_data_begin, 0);
        assert!(live.audio.frames().any(|frame| frame == origin));
        assert!(live.audio.written() > 2 * RING_CAPACITY as u64);
    }

    #[test]
    fn aborted_resynchronization_preserves_the_known_continuation() {
        let mut live = Live::new();
        feed(&mut live, 180, 0x11);
        for sector in 0..8 {
            assert_eq!(read(&mut live, sector).0, ReadStatus::Ready);
        }
        let before = live.progress().1;
        feed(&mut live, 300, 0x22);
        live.start_command(HEAD + 8, 1, HEAD, ROOT);
        assert_eq!(
            live.read_sector(8, &mut [0; SECTOR_SIZE]),
            ReadStatus::Ready
        );
        let attempted = live
            .command
            .as_ref()
            .unwrap()
            .candidate
            .as_ref()
            .unwrap()
            .consumer
            .origin()
            .position;
        assert!(!live.finish_command(false));
        assert_eq!(live.previous, Some(7..8));
        assert_eq!(live.progress().1, before);
        feed(&mut live, 300, 0x33);
        assert_eq!(read(&mut live, 8).0, ReadStatus::Ready);
        assert!(live.mapping.as_ref().unwrap().consumer.origin().position > attempted);
        assert_eq!(live.previous, Some(8..9));
    }

    #[cfg(all(feature = "qual", feature = "usb-debug"))]
    #[test]
    fn opening_audio_preserves_wire_sectors_after_ring_overwrite() {
        use crate::opening_audio::{CHUNK_BYTES, HEAD_BYTES};

        let mut live = Live::new();
        feed(&mut live, 180, 0x11);
        assert_eq!(open(&mut live).0, ReadStatus::Ready);
        let origin = live.mapping.as_ref().unwrap().consumer.origin();
        let mut expected = [0; HEAD_BYTES];
        assert_eq!(
            live.audio.read_at(origin.position, &mut expected),
            AudioStatus::Ready
        );

        // Prepare sector 1 without a successful command outcome.
        let mut out = [0; SECTOR_SIZE];
        live.start_command(HEAD + 1, 1, HEAD, ROOT);
        assert_eq!(live.read_sector(1, &mut out), ReadStatus::Ready);
        assert!(!live.finish_command(false));
        assert_eq!(read(&mut live, 2).0, ReadStatus::Ready);
        assert_eq!(read(&mut live, 0).0, ReadStatus::Ready);

        feed(&mut live, 300, 0x22);
        assert_eq!(
            live.audio.read_at(origin.position, &mut out),
            AudioStatus::Expired
        );
        let summary = live.opening_audio.freeze().unwrap();
        assert_eq!(summary.frame, origin);
        assert_eq!(summary.ready, 0b111);
        assert_eq!(summary.completed, 0b101);
        assert_eq!(summary.changed, 0);
        for offset in (0..HEAD_BYTES).step_by(CHUNK_BYTES) {
            assert_eq!(
                live.opening_audio.chunk(offset).unwrap(),
                expected[offset..offset + CHUNK_BYTES]
            );
        }
        live.opening_audio.rearm();
        assert!(live.opening_audio.freeze().is_none());
    }
}
