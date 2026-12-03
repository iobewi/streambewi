#![cfg_attr(not(test), no_std)]

//! StreamBeWI product policy on top of the IOBEWI USB radio framework: the 1 GiB virtual
//! `RADIO.MP3` geometry, the live-stream window and the far-ahead probe policy. FAT layout,
//! MP3 frame window and USB MSC themselves live in `iobewi-fat16`, `iobewi-mp3-stream` (over
//! `iobewi-rolling-stream`) and `iobewi-usb-msc`.

pub use iobewi_fat16::{Fat16Config, Geometry};
use iobewi_fat16::{FileSource, ReadStatus, SECTOR_SIZE};
use iobewi_mp3_stream::{FrameInfo, Mp3Stream, ReadStatus as WindowStatus};

/// Rolling window capacity in RAM (EXPERIMENT: doubled, in external PSRAM on the target).
pub const RING_CAPACITY: usize = 192 * 1024;
/// Frame index of the window. No MPEG-1 Layer III frame at 32, 44.1 or 48 kHz is shorter than
/// 96 bytes: with `RING_CAPACITY / 96` entries the index never expires a frame that the byte
/// capacity would keep (`iobewi-mp3-stream`, "Sizing the index").
pub const RING_INDEX: usize = RING_CAPACITY / 96;
/// History kept behind a new USB session's origin, and the amount buffered before the USB
/// disk is presented.
pub const PREBUFFER_BYTES: u64 = 128 * 1024;
/// Producer lead over the consumer (backpressure).
pub const MAX_LEAD_BYTES: u64 = 160 * 1024;
/// TEMPORARY, with the producer lead gate: frames the producer may publish past what the session
/// has read, the share of the index that `MAX_LEAD_BYTES` is of `RING_CAPACITY` (1706 of 2048). The
/// unread frames never fill the index, so short frames cannot expire them.
pub const LEAD_FRAMES: usize = RING_INDEX * MAX_LEAD_BYTES as usize / RING_CAPACITY;
/// Shortest Layer III frame of any MPEG version (8 kbit/s, 24 kHz: `iobewi_mp3_framer::MIN_FRAME_LEN`).
const SHORTEST_FRAME: u64 = 24;

/// A read starting more than this many bytes past the live edge of the stream is answered at
/// once with zeroes instead of waiting. The Metronic reads just behind the live edge; hosts such
/// as Windows probe arbitrary offsets (e.g. the tail of the 1 GiB file, ~18 h in the future),
/// which would otherwise block the whole MSC until the stream got there.
pub const FAR_AHEAD_BYTES: u64 = 1024 * 1024;

/// FAT16 with 32 KiB clusters and a 1 GiB virtual RADIO.MP3. The medium is virtual; only the
/// rolling stream window exists in RAM.
pub const FAT16_CONFIG: Fat16Config = Fat16Config {
    sectors_per_cluster: 64,
    file_cluster_count: 32_768,
    root_entries: 32,
    file_name: *b"RADIO   MP3",
    volume_label: *b"RADIOUSB   ",
    volume_serial: 0x5241_4449, // "RADI"
};

pub type Stream = Window;

/// The framed byte window and its index: the part of the window that holds the audio.
pub type Frames = Mp3Stream<RING_CAPACITY, RING_INDEX>;

#[cfg(not(feature = "external-ring"))]
type Storage = Frames;
#[cfg(feature = "external-ring")]
type Storage = external::Ring;

/// `Frames` placed by the target (external RAM): the window only keeps the reference.
#[cfg(feature = "external-ring")]
mod external {
    use super::Frames;
    use core::ops::{Deref, DerefMut};

    pub struct Ring(pub(super) Option<&'static mut Frames>);

    impl Deref for Ring {
        type Target = Frames;
        fn deref(&self) -> &Frames {
            self.0.as_deref().expect("audio ring not installed")
        }
    }

    impl DerefMut for Ring {
        fn deref_mut(&mut self) -> &mut Frames {
            self.0.as_deref_mut().expect("audio ring not installed")
        }
    }
}

pub const fn new_stream() -> Stream {
    Window::new()
}

/// Consumer origin and highest absolute byte position served to the session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Session {
    pub base: u64,
    pub read_end: u64,
}

/// The product's live window: complete MP3 frames in `iobewi-mp3-stream`, and the single MSC
/// session that reads them.
///
/// The frame index can retain fewer bytes than `RING_CAPACITY` when frames are short (an MPEG-2
/// Layer III frame can be 24 bytes). The session history (`PREBUFFER_BYTES`) keeps its share of what
/// the window actually retains, so that a new session never starts on bytes already gone. The
/// producer lead is bounded in bytes and in frames (`LEAD_FRAMES`), so that unread frames never
/// expire while the host waits, whatever the frame sizes do.
pub struct Window {
    frames: Storage,
    session: Option<Session>,
    /// Shortest Layer III frame at the MPEG version and sample rate of the latest frame.
    shortest: u64,
}

impl Window {
    pub const fn new() -> Self {
        assert!(PREBUFFER_BYTES <= MAX_LEAD_BYTES && MAX_LEAD_BYTES <= RING_CAPACITY as u64);
        Self {
            #[cfg(not(feature = "external-ring"))]
            frames: Mp3Stream::new(),
            #[cfg(feature = "external-ring")]
            frames: external::Ring(None),
            session: None,
            shortest: SHORTEST_FRAME,
        }
    }

    /// Give the window its storage, once, before any other use.
    #[cfg(feature = "external-ring")]
    pub fn install(&mut self, frames: &'static mut Frames) {
        assert!(self.frames.0.is_none(), "audio ring installed twice");
        self.frames.0 = Some(frames);
    }

    /// Exclusive end of the published frames.
    pub fn written(&self) -> u64 {
        self.frames.written()
    }

    pub fn session(&self) -> Option<Session> {
        self.session
    }

    /// Bytes the window retains: `RING_CAPACITY`, or what the frames span once the index is full.
    fn retained(&self) -> u64 {
        let mut frames = self.frames.frames();
        let Some(oldest) = frames.next() else {
            return RING_CAPACITY as u64;
        };
        if frames.count() + 1 < RING_INDEX {
            return RING_CAPACITY as u64;
        }
        (self.written() - oldest.position).min(RING_CAPACITY as u64)
    }

    /// `share` of the retained bytes, as `share` is of `RING_CAPACITY`.
    fn share(&self, share: u64) -> u64 {
        share.min(self.retained() * share / RING_CAPACITY as u64)
    }

    /// History behind the live edge where a session starts: `PREBUFFER_BYTES`, or its share of a
    /// shorter retention. Also the fresh data awaited before the disk is presented.
    pub fn prebuffer(&self) -> u64 {
        self.share(PREBUFFER_BYTES)
    }

    /// Published bytes past what the session has read.
    fn lead(&self) -> u64 {
        self.session
            .map_or(0, |s| self.written().saturating_sub(s.read_end))
    }

    /// How far past what the session has read the producer is sure to publish: `MAX_LEAD_BYTES`,
    /// or `LEAD_FRAMES` frames of the shortest length at the current MPEG version and sample rate,
    /// and at least what is already published.
    pub fn lead_limit(&self) -> u64 {
        MAX_LEAD_BYTES
            .min(LEAD_FRAMES as u64 * self.shortest)
            .max(self.lead())
    }

    /// Bytes the producer may still publish before its lead reaches `MAX_LEAD_BYTES`; `RING_CAPACITY`
    /// without a session.
    pub fn lead_room(&self) -> u64 {
        self.session.map_or(RING_CAPACITY as u64, |_| {
            MAX_LEAD_BYTES.saturating_sub(self.lead())
        })
    }

    /// Rebase offset zero `prebuffer()` behind the live edge, including after a disconnected interval.
    pub fn begin_session(&mut self) -> Session {
        let written = self.written();
        let base = written - written.min(self.prebuffer());
        let session = Session {
            base,
            read_end: base,
        };
        self.session = Some(session);
        session
    }

    pub fn end_session(&mut self) -> Option<Session> {
        self.session.take()
    }

    /// TEMPORARY (storage migration): the producer lead over the session, as the previous window
    /// enforced it, so that this step changes the storage only. It goes with the step that makes the
    /// producer independent of the consumer; the window itself never waits.
    ///
    /// Bytes the producer may still read: while its published lead is below `MAX_LEAD_BYTES` and
    /// fewer than `LEAD_FRAMES` frames start at or past `read_end`, and no more than the remaining
    /// frames fill at the shortest length of the current version and sample rate. Frames it already
    /// holds are always admitted, so the producer stops only at one of the two limits and every
    /// sector below `lead_limit()` is produced.
    ///
    /// The producer's framer keeps less than one frame and a header, so a read of `n` bytes publishes
    /// at most `n.div_ceil(shortest)` frames while the format holds. A read that changes the format
    /// publishes at most `n.div_ceil(SHORTEST_FRAME)` (86 for a 2 KiB read), and one that loses
    /// synchronization at most 60 more, found in the framer's tail: the unread frames stay below
    /// `LEAD_FRAMES + 146 < RING_INDEX`, so short frames never expire unread bytes. The published
    /// bytes exceed `MAX_LEAD_BYTES` by less than the framer's tail. No session means the live edge
    /// keeps moving.
    pub fn writable(&self) -> usize {
        let written = self.written();
        let frames = self.session.map_or(u64::MAX, |s| {
            let unread = self
                .frames
                .frames()
                .filter(|f| f.position >= s.read_end)
                .count();
            LEAD_FRAMES.saturating_sub(unread) as u64 * self.shortest
        });
        self.lead_room()
            .min(frames)
            .min(RING_CAPACITY as u64)
            .min(u64::MAX - written) as usize
    }

    /// Publish one frame the producer's framer confirmed. `false`: the frame does not match `info`
    /// or exceeds the window, and nothing changed.
    pub fn push_frame(&mut self, frame: &[u8], info: FrameInfo) -> bool {
        let published = self.frames.push_frame(frame, info);
        if published && info.sample_rate > 0 {
            // Layer III at the lowest bit rate: MPEG-1 (32 kHz and up) 32 kbit/s, else 8 kbit/s.
            let (factor, bitrate) = if info.sample_rate >= 32_000 {
                (144, 32_000)
            } else {
                (72, 8_000)
            };
            self.shortest = factor * bitrate / u64::from(info.sample_rate);
        }
        published
    }

    /// A new station: the previous frames expire.
    pub fn discontinuity(&mut self) {
        self.frames.discontinuity();
    }

    /// Session-relative read. Unavailable reads fill output with zeroes and do not advance the lead.
    /// Far-ahead probe policy is left to `StreamFile`.
    pub fn read(&mut self, offset: u64, out: &mut [u8]) -> WindowStatus {
        let Some(mut session) = self.session else {
            out.fill(0);
            return WindowStatus::Pending;
        };
        let Some(start) = session.base.checked_add(offset) else {
            out.fill(0);
            return WindowStatus::Pending;
        };
        let status = self.frames.read_at(start, out);
        if status == WindowStatus::Ready {
            session.read_end = session.read_end.max(start + out.len() as u64);
            self.session = Some(session);
        }
        status
    }

    /// Distance from `base` to the session origin: the first retained frame with no backward
    /// reservoir reference at most 4 KiB ahead of `base`; otherwise the first frame boundary there;
    /// otherwise `base` itself.
    ///
    /// The policy of the previous sparse origin table, now applied to the window's own frame index.
    /// `Mp3Stream::select_origin` is not used: it picks the nearest eligible frame on either side of
    /// its target and does not bound the distance of an independent frame, which would change where
    /// sessions start.
    fn origin_after(&self, base: u64) -> u64 {
        let mut first = None;
        for frame in self
            .frames
            .frames()
            .filter(|f| f.position >= base && f.position - base <= 4096)
        {
            if frame.main_data_begin == 0 {
                return frame.position - base;
            }
            first.get_or_insert(frame.position - base);
        }
        first.unwrap_or(0)
    }
}

impl Default for Window {
    fn default() -> Self {
        Self::new()
    }
}

/// True once enough data is buffered to present the USB disk.
pub fn is_ready(stream: &Stream) -> bool {
    stream.written() >= stream.prebuffer()
}

/// `(written, consumed)` absolute positions, for progress logs.
pub fn progress(stream: &Stream) -> (u64, u64) {
    (stream.written(), stream.session().map_or(0, |s| s.read_end))
}

/// Whether a read of absolute stream bytes starting at `start` is a far-ahead probe.
pub fn is_far_ahead(start: u64, written: u64) -> bool {
    start > written.saturating_add(FAR_AHEAD_BYTES)
}

/// Sectors of the virtual file (1 GiB).
const FILE_SECTORS: u32 = (1024 * 1024 * 1024 / SECTOR_SIZE) as u32;
/// The first sectors of the file (4 KiB) are what a host reads to recognise it; a read there is never a resume.
pub const HEAD_SECTORS: u32 = 8;
/// Last sectors of the file (1 MiB): where Windows probes the tail. Never a resume.
pub const TAIL_GUARD_SECTORS: u32 = 2048;

/// What a host that resumes at a remembered file offset needs (#31), and the counters that tell what happened.
///
/// A live stream cannot serve a position that lies in its future, and a position that lies in its past is gone.
/// A host that reopens the disk and asks for its remembered offset first therefore finds nothing, whatever the
/// disk answers (waiting makes it reset the bus, zeroes make it give up). With `enabled`, the *first* audio read of
/// an MSC session fixes the origin of the session once: the offset the host asked for is bound to the live edge
/// (minus the retained history), exactly as an enumeration binds offset 0, and the audio that follows is real.
///
/// - **New session**: `begin_session` of the file (MSC connected, or the host reopening the file at sector 0).
/// - **Trigger**: the first read of a sector `>= HEAD_SECTORS` in the session, if the stream *cannot reach it*:
///   the producer runs up to `lead_limit()` (`MAX_LEAD_BYTES`) ahead of what the session has read (`read_end`), so
///   a sector ending beyond `read_end + lead_limit()` would stay `Pending` for as long as the host does not read, which
///   is for ever (the host resets the bus after about 3 s and asks again: #31). It is not in the last
///   `TAIL_GUARD_SECTORS` of the file.
/// - **Not a resume** (no rebase): a first audio read the stream can reach, however close to the live edge: the
///   player is pacing, or resumes a little ahead, and the producer gets there within a moment.
/// - **Refused** (nothing changes, `refused` counts it): the unreachable read is in the tail guard; or the origin is
///   already fixed by an earlier audio read of the session (a later far read is a seek, answered by the unchanged
///   policy: wait if near, zeroes if beyond `FAR_AHEAD_BYTES`).
/// - **Sectors before the origin** (`offset < shift`) are `Expired`: zeroes, reported as such, never presented as
///   audio. A read of sector 0 there is the host reopening the file: the origin returns to sector 0.
/// - **Later reads** use the same offset-to-stream mapping until the window moves past them (then `Expired`).
pub struct Resume {
    enabled: bool,
    /// Positive displacement from the session's default base, fixed for the session.
    origin_delta: u64,
    /// File offset (bytes) bound to the session origin; 0 when the session was not rebased.
    shift: u64,
    /// The origin is fixed: by a rebase or by a first audio read that did not need one.
    committed: bool,
    /// Rebases done since boot, refusals since boot, and the sector of the last rebase.
    pub rebases: u32,
    pub refused: u32,
    pub last_index: u32,
}

impl Resume {
    pub const fn new(enabled: bool) -> Self {
        Self {
            enabled,
            origin_delta: 0,
            shift: 0,
            committed: false,
            rebases: 0,
            refused: 0,
            last_index: 0,
        }
    }
    pub fn enabled(&self) -> bool {
        self.enabled
    }
    /// File offset bound to the origin of the current session.
    pub fn shift(&self) -> u64 {
        self.shift
    }
    pub fn clear_origin(&mut self) {
        self.origin_delta = 0;
    }

    /// `origin_delta` is `Window::origin_after` the session base.
    fn new_session(&mut self, origin_delta: u64) {
        self.shift = 0;
        self.committed = false;
        self.origin_delta = if self.enabled { origin_delta } else { 0 };
    }
}

/// Serves the virtual file from the live stream window, applying the far-ahead policy.
pub struct StreamFile<'a> {
    stream: &'a mut Stream,
    resume: Option<&'a mut Resume>,
}

impl<'a> StreamFile<'a> {
    pub fn new(stream: &'a mut Stream) -> Self {
        Self {
            stream,
            resume: None,
        }
    }

    /// An explicit new open after an attempt confined to HEAD_SECTORS may choose a newer origin.
    /// The disk wrapper is responsible for recognizing the metadata pattern and idle gap.
    /// Never change an active playback mapping, or rebase to the same origin.
    pub fn retry_head(&mut self) -> bool {
        let Some(session) = self.stream.session() else {
            return false;
        };
        let origin_delta = self.resume.as_ref().map_or(0, |r| r.origin_delta);
        let consumed = session.read_end.saturating_sub(session.base + origin_delta);
        let head_bytes = u64::from(HEAD_SECTORS) * SECTOR_SIZE as u64;
        if !self
            .resume
            .as_ref()
            .is_some_and(|r| r.enabled && r.shift == 0)
        {
            return false;
        }
        if consumed == 0 || consumed > head_bytes {
            return false;
        }
        let base = self
            .stream
            .written()
            .saturating_sub(self.stream.prebuffer());
        let next = base + self.stream.origin_after(base);
        let current = session.base + origin_delta;
        if next.saturating_sub(current) < SECTOR_SIZE as u64 {
            return false;
        }
        self.begin_session();
        true
    }

    /// As `new`, with the resume policy of the session (`Resume::new(false)` changes nothing).
    pub fn with_resume(stream: &'a mut Stream, resume: &'a mut Resume) -> Self {
        Self {
            stream,
            resume: Some(resume),
        }
    }
}

impl FileSource for StreamFile<'_> {
    fn begin_session(&mut self) {
        let session = self.stream.begin_session();
        if let Some(r) = self.resume.as_deref_mut() {
            r.new_session(self.stream.origin_after(session.base));
        }
    }

    fn end_session(&mut self) {
        self.stream.end_session();
    }

    fn read_file_sector(&mut self, index: u32, out: &mut [u8; SECTOR_SIZE]) -> ReadStatus {
        let mut offset = index as u64 * SECTOR_SIZE as u64;
        if let Some(r) = self.resume.as_deref_mut().filter(|r| r.enabled) {
            if !r.committed
                && index >= HEAD_SECTORS
                && let Some(session) = self.stream.session()
            {
                // The first audio read of the session decides, once, where its origin is.
                let end = session
                    .base
                    .saturating_add(r.origin_delta)
                    .saturating_add(offset)
                    .saturating_add(SECTOR_SIZE as u64);
                let unreachable = end > session.read_end.saturating_add(self.stream.lead_limit());
                if unreachable && index < FILE_SECTORS - TAIL_GUARD_SECTORS {
                    let session = self.stream.begin_session();
                    r.new_session(self.stream.origin_after(session.base));
                    r.shift = offset;
                    r.rebases += 1;
                    r.last_index = index;
                } else if unreachable {
                    r.refused += 1;
                }
                r.committed = true;
            }
            if r.shift > 0 {
                if offset < r.shift {
                    if index == 0 {
                        // The host reopened the file: the origin goes back to sector 0, as at an enumeration.
                        let session = self.stream.begin_session();
                        r.new_session(self.stream.origin_after(session.base));
                    } else {
                        out.fill(0);
                        return ReadStatus::Expired;
                    }
                } else {
                    offset -= r.shift;
                }
            }
        }
        let delta = self.resume.as_ref().map_or(0, |r| r.origin_delta);
        let mut mapped = offset.saturating_add(delta);
        if let Some(session) = self.stream.session()
            && is_far_ahead(session.base.saturating_add(mapped), self.stream.written())
        {
            // Probe far beyond the live edge (e.g. Windows reading the file tail):
            // answer with zeroes now instead of blocking the MSC for hours.
            out.fill(0);
            return ReadStatus::Ready;
        }
        let mut status = self.stream.read(mapped, out);
        // Reading the first sector of the file means the player (re)opened it (e.g. stop, then
        // play on the Metronic). By then the head of the session has left the window, and
        // answering zeroes makes the player give up. Position the session exactly as an
        // enumeration does (`begin_session`: retain behind the live edge) and read again.
        // Window, prebuffer and lead are unchanged; any other expired sector is still answered
        // as expired.
        if status == WindowStatus::Expired && index == 0 {
            self.begin_session();
            mapped = self.resume.as_ref().map_or(0, |r| r.origin_delta);
            status = self.stream.read(mapped, out);
        }
        match status {
            WindowStatus::Ready => ReadStatus::Ready,
            WindowStatus::Pending => ReadStatus::Pending,
            WindowStatus::Expired => ReadStatus::Expired,
        }
    }
}

/// The frame information the producer's framer gives, for tests.
#[cfg(test)]
mod test_frames {
    /// The `FrameInfo` the producer's framer gives `frame`.
    pub(crate) fn info(frame: &[u8]) -> iobewi_mp3_stream::FrameInfo {
        let mut framer = iobewi_mp3_framer::Framer::new();
        let mut info = None;
        framer.push(frame, |_, _| unreachable!());
        framer.push(&frame[..4], |_, i| info = Some(i));
        info.expect("a complete frame")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iobewi_fat16::VirtualFat16;

    /// Publish `frame` as the producer does.
    fn push(s: &mut Stream, frame: &[u8]) {
        assert!(s.push_frame(frame, test_frames::info(frame)));
    }

    // ---- test stream ----

    /// Length of the test frames: MPEG-1 Layer III, 128 kbit/s, 48 kHz.
    const FRAME: u64 = 384;

    /// Byte `p` of the test stream: frames of `FRAME` bytes from position 0, with no backward reservoir
    /// reference, whose other bytes say which 512-byte stream sector they are in.
    fn fixture_byte(p: u64) -> u8 {
        match p % FRAME {
            0 => 0xff,
            1 => 0xfb,
            2 => 0x94,
            3..=5 => 0,
            _ => (p / 512) as u8 | 1,
        }
    }

    /// The test stream from absolute position `p`.
    fn sector_at(p: u64) -> [u8; SECTOR_SIZE] {
        core::array::from_fn(|i| fixture_byte(p + i as u64))
    }

    /// Frame `k` of the test stream; `dependent` sets a nonzero `main_data_begin`.
    fn test_frame(k: u64, dependent: bool) -> [u8; FRAME as usize] {
        let mut frame: [u8; FRAME as usize] =
            core::array::from_fn(|i| fixture_byte(k * FRAME + i as u64));
        if dependent {
            frame[4] = 1;
        }
        frame
    }

    /// Frames handed to the window so far: each is published at once.
    fn handed(s: &Stream) -> u64 {
        s.written() / FRAME
    }

    /// Hand frames until `written()` reaches `end`; `dependent(k)` chooses frame `k`'s reservoir.
    fn fill_with(s: &mut Stream, end: u64, dependent: impl Fn(u64) -> bool) {
        while s.written() < end {
            let k = handed(s);
            push(s, &test_frame(k, dependent(k)));
        }
    }

    fn fill(s: &mut Stream, end: u64) {
        fill_with(s, end, |_| false);
    }

    fn filled(n: u64) -> Stream {
        let mut s = new_stream();
        fill(&mut s, n);
        s
    }

    /// The `written()` that `fill` reaches for `end`.
    fn filled_end(end: u64) -> u64 {
        end.div_ceil(FRAME) * FRAME
    }

    #[test]
    fn origin_prefers_independent_boundary_and_never_changes_on_reread() {
        let end = filled_end(160 * 1024);
        let base = end - PREBUFFER_BYTES;
        // The first frame after the default base depends on the reservoir; the next one does not.
        let first_after = base.div_ceil(FRAME);
        let mut stream = new_stream();
        fill_with(&mut stream, end, |k| k == first_after);
        let mut resume = Resume::new(true);
        let mut file = StreamFile::with_resume(&mut stream, &mut resume);
        file.begin_session();
        let origin = (first_after + 1) * FRAME;
        assert_eq!(file.resume.as_ref().unwrap().origin_delta, origin - base);
        let (status, first) = read(&mut file, 0);
        assert_eq!(status, ReadStatus::Ready);
        assert_eq!(first, sector_at(origin));
        assert_eq!(read(&mut file, 0).1, first);
        assert_eq!(file.stream.session().unwrap().read_end, origin + 512);
    }

    #[test]
    fn retry_requires_effective_progress_before_mutating_session() {
        // A new origin must lie at least one sector after the current one: two frames (768 bytes).
        for advance in [0u64, 1, 2, 3] {
            let end = filled_end(160 * 1024);
            let base = end - PREBUFFER_BYTES;
            // Initial effective origin: the only independent frame within 4 KiB of the default base.
            let old = (base + 3072).div_ceil(FRAME);
            let target = old + advance;
            let independent = move |k: u64| k == old || k == target;
            let mut stream = new_stream();
            fill_with(&mut stream, end, |k| !independent(k));
            let mut resume = Resume::new(true);
            let mut file = StreamFile::with_resume(&mut stream, &mut resume);
            file.begin_session();
            assert_eq!(
                base + file.resume.as_ref().unwrap().origin_delta,
                old * FRAME
            );
            let first = read(&mut file, 0).1;
            let session = file.stream.session().unwrap();
            // Advance the conventional base so that the first frame after it is the target frame:
            // `written - PREBUFFER_BYTES` falls 256 bytes past a frame boundary.
            let live = (target - 1) * FRAME + 256 + PREBUFFER_BYTES;
            fill_with(file.stream, live, |k| !independent(k));
            assert_eq!(file.stream.written(), live);
            let before = file.stream.session();
            let delta = file.resume.as_ref().unwrap().origin_delta;
            let accepted = file.retry_head();
            assert_eq!(accepted, advance * FRAME >= 512, "advance={advance}");
            if accepted {
                let next = file.stream.session().unwrap();
                assert_eq!(
                    next.base + file.resume.as_ref().unwrap().origin_delta,
                    target * FRAME
                );
                assert_eq!(next.read_end, next.base);
            } else {
                assert_eq!(file.stream.session(), before);
                assert_eq!(file.resume.as_ref().unwrap().origin_delta, delta);
                assert_eq!(read(&mut file, 0).1, first);
                assert_eq!(file.stream.session(), Some(session));
            }
        }
    }

    #[test]
    fn origin_falls_back_within_4_kib_and_a_station_change_clears_candidates() {
        // Frames 0..300; only frames 100 and 120 are independent.
        let mut stream = new_stream();
        fill_with(&mut stream, 300 * FRAME, |k| k != 100 && k != 120);
        // An independent frame within 4 KiB wins over an earlier dependent boundary.
        assert_eq!(stream.origin_after(95 * FRAME + 1), 5 * FRAME - 1);
        assert_eq!(stream.origin_after(100 * FRAME), 0);
        // None within 4 KiB: the first boundary after the base.
        assert_eq!(stream.origin_after(101 * FRAME + 7), FRAME - 7);
        // Independent frame 120 is 4,224 bytes after frame 109: out of reach, the next boundary wins.
        assert_eq!(stream.origin_after(109 * FRAME), 0);
        // Nothing past the live edge.
        assert_eq!(stream.origin_after(stream.written()), 0);
        stream.discontinuity();
        assert_eq!(stream.origin_after(250 * FRAME + 1), 0);
    }

    #[test]
    fn geometry_is_the_p3_one_gib_fat16() {
        let g = FAT16_CONFIG.geometry().unwrap();
        assert_eq!(g.file_size, 1024 * 1024 * 1024);
        assert_eq!(g.total_sectors, g.data_start_lba + 32_768 * 64);
        assert_eq!(g.fat_sectors, 129);
        assert_eq!(g.data_start_lba, 1 + 2 * 129 + 2);
    }

    #[test]
    fn the_published_lead_reaches_the_limit() {
        let mut s = filled(140 * 1024);
        let session = s.begin_session();
        assert_eq!(
            s.writable() as u64,
            MAX_LEAD_BYTES - (s.written() - session.read_end)
        );
        // The producer reads while the published lead is below the limit, and every frame it then
        // holds is admitted: the lead reaches the limit, by less than two frames beyond it.
        while s.writable() > 0 {
            let k = handed(&s);
            push(&mut s, &test_frame(k, false));
        }
        let lead = s.written() - session.read_end;
        assert!(
            (MAX_LEAD_BYTES..MAX_LEAD_BYTES + FRAME).contains(&lead),
            "lead={lead}"
        );
        let k = handed(&s);
        push(&mut s, &test_frame(k, false));
        assert_eq!(s.writable(), 0);
        // A new station: the previous frames expire, the lead stays measured on published bytes.
        let written = s.written();
        s.discontinuity();
        assert_eq!(s.written(), written);
        assert_eq!(s.origin_after(0), 0);
    }

    #[test]
    fn a_short_frame_retention_scales_the_history_and_the_lead() {
        // MPEG-2 Layer III, 8 kbit/s, 24 kHz, mono: 24-byte frames; the index holds 24 KiB.
        let short: [u8; 24] = core::array::from_fn(|i| match i {
            0 => 0xff,
            1 => 0xf3,
            2 => 0x14,
            3 => 0xc0,
            _ => 0,
        });
        let mut s = new_stream();
        assert_eq!(s.prebuffer(), PREBUFFER_BYTES);
        for _ in 0..2 * RING_INDEX {
            push(&mut s, &short);
        }
        let retained = 24 * RING_INDEX as u64;
        assert_eq!(s.retained(), retained);
        assert_eq!(
            s.prebuffer(),
            retained * PREBUFFER_BYTES / RING_CAPACITY as u64
        );
        assert_eq!(s.lead_limit(), LEAD_FRAMES as u64 * 24);
        let session = s.begin_session();
        assert_eq!(session.base, s.written() - s.prebuffer());
        // The session origin is a retained frame boundary within 4 KiB of the base.
        let delta = s.origin_after(session.base);
        assert!(delta < 24);
        let mut out = [0u8; SECTOR_SIZE];
        assert_eq!(s.read(delta, &mut out), WindowStatus::Ready);
        assert_eq!(&out[..4], &short[..4]);
    }

    #[test]
    fn the_lead_is_bounded_in_frames_and_reaches_its_limit() {
        assert_eq!(LEAD_FRAMES, 1706);
        assert_eq!(SHORTEST_FRAME, iobewi_mp3_framer::MIN_FRAME_LEN as u64);
        // 24-byte frames from the start: the producer stops at LEAD_FRAMES unread frames, before
        // the index is full, and that is what the stream promises to reach.
        let short: [u8; 24] = core::array::from_fn(|i| match i {
            0 => 0xff,
            1 => 0xf3,
            2 => 0x14,
            3 => 0xc0,
            _ => 0,
        });
        let mut s = new_stream();
        for _ in 0..100 {
            push(&mut s, &short);
        }
        let session = s.begin_session();
        while s.writable() > 0 {
            let n = s.writable().div_ceil(24);
            for _ in 0..n {
                push(&mut s, &short);
            }
        }
        let lead = s.written() - session.read_end;
        assert_eq!(lead, LEAD_FRAMES as u64 * 24);
        assert_eq!(s.lead_limit(), lead);
        let mut out = [0u8; SECTOR_SIZE];
        assert_eq!(s.read(0, &mut out), WindowStatus::Ready);
        // MPEG-1: 1706 of the shortest frames at 48 kHz, 96 bytes; the byte limit at 44.1 kHz.
        let mut s = filled(140 * 1024);
        s.begin_session();
        assert_eq!(s.lead_limit(), LEAD_FRAMES as u64 * 96);
        // 128 kbit/s at 44.1 kHz, 417 bytes.
        push(&mut s, &[&[0xff, 0xfb, 0x90, 0][..], &[0; 413]].concat());
        assert_eq!(s.lead_limit(), MAX_LEAD_BYTES);
    }

    #[test]
    fn readiness_follows_prebuffer() {
        let mut s = new_stream();
        fill(&mut s, PREBUFFER_BYTES - FRAME);
        assert!(s.written() < PREBUFFER_BYTES);
        assert!(!is_ready(&s));
        fill(&mut s, PREBUFFER_BYTES);
        assert!(is_ready(&s));
    }

    #[test]
    fn session_rebases_behind_live_edge() {
        let mut s = filled(160 * 1024);
        let live = s.written();
        let mut file = StreamFile::new(&mut s);
        file.begin_session();
        let mut sector = [0u8; SECTOR_SIZE];
        assert_eq!(file.read_file_sector(0, &mut sector), ReadStatus::Ready);
        assert_eq!(sector, sector_at(live - PREBUFFER_BYTES));
    }

    #[test]
    fn read_classification_matches_the_reference() {
        let mut s = filled(160 * 1024);
        let mut file = StreamFile::new(&mut s);
        file.begin_session();
        let mut sector = [0u8; SECTOR_SIZE];
        // Just past the live edge (the Metronic pacing case): wait.
        assert_eq!(file.read_file_sector(256, &mut sector), ReadStatus::Pending);
        // Windows tail probe of the 1 GiB file: answered at once with zeroes.
        let tail = FAT16_CONFIG.geometry().unwrap().file_size / SECTOR_SIZE as u32 - 1;
        sector.fill(0xAA);
        assert_eq!(file.read_file_sector(tail, &mut sector), ReadStatus::Ready);
        assert!(sector.iter().all(|b| *b == 0));
    }

    #[test]
    fn reopening_the_file_rebases_instead_of_serving_zeroes() {
        let mut s = filled(160 * 1024);
        let mut file = StreamFile::new(&mut s);
        file.begin_session();
        let base = file.stream.session().unwrap().base;
        // A player consuming sequentially lets the live edge run far past the 192 KiB window.
        let mut sector = [0u8; SECTOR_SIZE];
        let mut pos = 0u32;
        while file.stream.written() < base + 600 * 1024 {
            while file.read_file_sector(pos, &mut sector) == ReadStatus::Ready {
                pos += 1;
            }
            let k = handed(file.stream);
            if file.stream.writable() > 0 {
                push(file.stream, &test_frame(k, false));
            }
        }
        // Any other expired sector is still answered as Expired (zeroes): no hidden rebase.
        assert_eq!(file.read_file_sector(5, &mut sector), ReadStatus::Expired);
        assert_eq!(file.stream.session().unwrap().base, base);
        // Reopening the file (first sector) rebases on the live edge and serves valid data.
        sector.fill(0);
        assert_eq!(file.read_file_sector(0, &mut sector), ReadStatus::Ready);
        let rebased = file.stream.session().unwrap().base;
        assert_eq!(sector, sector_at(rebased));
        assert!(rebased > base);
        assert_eq!(file.read_file_sector(1, &mut sector), ReadStatus::Ready);
    }

    #[test]
    fn no_session_is_pending() {
        let mut s = filled(160 * 1024);
        let mut file = StreamFile::new(&mut s);
        let mut sector = [0u8; SECTOR_SIZE];
        assert_eq!(file.read_file_sector(0, &mut sector), ReadStatus::Pending);
    }

    #[test]
    fn volume_builds_from_the_product_config() {
        let mut s = new_stream();
        let mut vol = VirtualFat16::new(StreamFile::new(&mut s), FAT16_CONFIG).unwrap();
        let mut sector = [0u8; SECTOR_SIZE];
        assert_eq!(vol.read_sector(0, &mut sector), ReadStatus::Ready);
        assert_eq!(&sector[510..512], &[0x55, 0xAA]);
    }

    // ---- the resume policy (#31) ----

    fn tagged(n: u64) -> Stream {
        filled(n)
    }

    fn read(file: &mut StreamFile<'_>, index: u32) -> (ReadStatus, [u8; SECTOR_SIZE]) {
        let mut sector = [0xAAu8; SECTOR_SIZE];
        let status = file.read_file_sector(index, &mut sector);
        (status, sector)
    }

    /// The session origin: its base plus the distance to the frame the resume policy chose.
    fn origin_of(file: &StreamFile<'_>) -> u64 {
        file.stream.session().unwrap().base + file.resume.as_ref().map_or(0, |r| r.origin_delta)
    }

    /// The stream sector the file sector `offset` sectors after the origin maps to.
    fn tag(origin: u64, offset: u64) -> [u8; SECTOR_SIZE] {
        sector_at(origin + offset * SECTOR_SIZE as u64)
    }

    #[test]
    fn resume_off_changes_nothing() {
        for enabled in [None, Some(false)] {
            let mut s = tagged(400 * 1024);
            let mut r = Resume::new(false);
            let mut file = match enabled {
                None => StreamFile::new(&mut s),
                Some(_) => StreamFile::with_resume(&mut s, &mut r),
            };
            file.begin_session();
            assert_eq!(read(&mut file, 0).0, ReadStatus::Ready);
            // 800 KiB past the edge: waits, as before; 2 MiB past: zeroes at once, as before.
            assert_eq!(read(&mut file, 1688).0, ReadStatus::Pending);
            let (status, sector) = read(&mut file, 4089);
            assert_eq!(status, ReadStatus::Ready);
            assert!(sector.iter().all(|b| *b == 0));
        }
        assert_eq!(Resume::new(false).rebases, 0);
    }

    #[test]
    fn the_first_far_audio_read_fixes_the_origin_once_and_serves_real_audio() {
        let mut s = tagged(400 * 1024);
        let mut r = Resume::new(true);
        let mut file = StreamFile::with_resume(&mut s, &mut r);
        file.begin_session();
        let base = origin_of(&file);
        // The header probe: sectors 0 to 4, served from the session origin as always.
        for i in 0..5 {
            let (status, sector) = read(&mut file, i);
            assert_eq!(status, ReadStatus::Ready);
            assert_eq!(sector, tag(base, i as u64));
        }
        // The remembered position, 800 KiB past the edge: the origin is bound to the live edge, real audio comes.
        let (status, sector) = read(&mut file, 1688);
        assert_eq!(status, ReadStatus::Ready);
        assert_eq!(
            file.stream.session().unwrap().base,
            file.stream.written() - PREBUFFER_BYTES
        );
        let origin = origin_of(&file);
        assert_eq!(
            sector,
            tag(origin, 0),
            "a whole sector of the stream, from the origin"
        );
        // Following sectors are the following stream sectors; a re-read answers the same bytes.
        for i in 1..4 {
            let (status, sector) = read(&mut file, 1688 + i);
            assert_eq!(status, ReadStatus::Ready);
            assert_eq!(sector, tag(origin, i as u64));
        }
        assert_eq!(read(&mut file, 1688).1, tag(origin, 0));
        // At the live edge the player paces as usual.
        let to_edge = (PREBUFFER_BYTES / SECTOR_SIZE as u64) as u32;
        assert_eq!(read(&mut file, 1688 + to_edge).0, ReadStatus::Pending);
        assert_eq!(r.rebases, 1);
        assert_eq!(r.last_index, 1688);
        assert_eq!(r.shift(), 1688 * 512);
    }

    #[test]
    fn a_multi_sector_command_that_straddles_the_origin_is_answered_sector_by_sector() {
        let mut s = tagged(400 * 1024);
        let mut r = Resume::new(true);
        let mut file = StreamFile::with_resume(&mut s, &mut r);
        file.begin_session();
        assert_eq!(read(&mut file, 1688).0, ReadStatus::Ready);
        let origin = origin_of(&file);
        // Sectors 1686..=1689 as one READ(10) would ask them: two before the origin, two after.
        assert_eq!(read(&mut file, 1686).0, ReadStatus::Expired);
        assert_eq!(read(&mut file, 1687).0, ReadStatus::Expired);
        assert_eq!(read(&mut file, 1688).1, tag(origin, 0));
        assert_eq!(read(&mut file, 1689).1, tag(origin, 1));
    }

    #[test]
    fn sectors_before_the_origin_are_expired_never_audio_and_sector_zero_reopens_the_file() {
        let mut s = tagged(400 * 1024);
        let mut r = Resume::new(true);
        let mut file = StreamFile::with_resume(&mut s, &mut r);
        file.begin_session();
        assert_eq!(read(&mut file, 1688).0, ReadStatus::Ready);
        let (status, sector) = read(&mut file, 100);
        assert_eq!(status, ReadStatus::Expired);
        assert!(sector.iter().all(|b| *b == 0));
        // Sector 0: the host reopened the file; the origin returns to sector 0, as at an enumeration.
        let (status, sector) = read(&mut file, 0);
        assert_eq!(status, ReadStatus::Ready);
        let origin = origin_of(&file);
        assert_eq!(sector, tag(origin, 0));
        assert_eq!(
            file.stream.session().unwrap().base,
            file.stream.written() - PREBUFFER_BYTES
        );
        assert_eq!(read(&mut file, 1).1, tag(origin, 1));
        assert_eq!(r.shift(), 0);
    }

    #[test]
    fn later_far_reads_are_seeks_answered_by_the_unchanged_policy() {
        let mut s = tagged(400 * 1024);
        let mut r = Resume::new(true);
        let mut file = StreamFile::with_resume(&mut s, &mut r);
        file.begin_session();
        assert_eq!(read(&mut file, 1688).0, ReadStatus::Ready);
        let origin = origin_of(&file);
        // 400 sectors past the edge: waits; 2 MiB past: zeroes at once. Neither moves the origin.
        assert_eq!(read(&mut file, 1688 + 128 + 400).0, ReadStatus::Pending);
        let (status, sector) = read(&mut file, 1688 + 128 + 5000);
        assert_eq!(status, ReadStatus::Ready);
        assert!(sector.iter().all(|b| *b == 0));
        assert_eq!(origin_of(&file), origin);
        assert_eq!(r.rebases, 1);
    }

    #[test]
    fn an_ordinary_audio_read_fixes_the_origin_and_a_later_far_read_does_not_rebase() {
        let mut s = tagged(400 * 1024);
        let mut r = Resume::new(true);
        let mut file = StreamFile::with_resume(&mut s, &mut r);
        file.begin_session();
        let base = origin_of(&file);
        for i in 0..5 {
            assert_eq!(read(&mut file, i).0, ReadStatus::Ready);
        }
        assert_eq!(read(&mut file, 8).1, tag(base, 8));
        // The origin is fixed by that read: a seek far ahead later waits, it does not rebase.
        assert_eq!(read(&mut file, 1688).0, ReadStatus::Pending);
        assert_eq!(r.rebases, 0);
        assert_eq!(r.shift(), 0);
    }

    #[test]
    fn pacing_at_the_live_edge_and_the_file_tail_are_not_resumes() {
        let mut s = tagged(400 * 1024);
        let mut r = Resume::new(true);
        let mut file = StreamFile::with_resume(&mut s, &mut r);
        file.begin_session();
        // Just past the edge (128 KiB of history behind the origin): the player waits for the stream.
        assert_eq!(read(&mut file, 256).0, ReadStatus::Pending);
        assert_eq!(r.rebases, 0);
        // A new session whose first audio read is the file tail (Windows): zeroes at once, refused, no rebase.
        let mut file = StreamFile::with_resume(&mut s, &mut r);
        file.begin_session();
        let tail = FILE_SECTORS - 1;
        let (status, sector) = read(&mut file, tail);
        assert_eq!(status, ReadStatus::Ready);
        assert!(sector.iter().all(|b| *b == 0));
        assert_eq!((r.rebases, r.refused), (0, 1));
        assert_eq!(r.shift(), 0);
    }

    #[test]
    fn each_session_has_its_own_origin() {
        let mut s = tagged(400 * 1024);
        let mut r = Resume::new(true);
        let mut file = StreamFile::with_resume(&mut s, &mut r);
        file.begin_session();
        assert_eq!(read(&mut file, 1688).0, ReadStatus::Ready);
        file.end_session();
        // The host reconnects and asks for another remembered position: a new origin, not the old shift.
        file.begin_session();
        assert_eq!(r.shift(), 0);
        let mut file = StreamFile::with_resume(&mut s, &mut r);
        file.begin_session();
        assert_eq!(read(&mut file, 3000).0, ReadStatus::Ready);
        assert_eq!(r.rebases, 2);
        assert_eq!(r.shift(), 3000 * 512);
    }

    /// The sector a first audio read can still reach: the producer runs `lead_limit()` past what was read.
    fn last_reachable_index(file: &StreamFile<'_>) -> u32 {
        let session = file.stream.session().unwrap();
        let end = session.read_end + file.stream.lead_limit();
        ((end - origin_of(file)) / SECTOR_SIZE as u64) as u32 - 1
    }

    fn counts(file: &StreamFile<'_>) -> (u32, u32, u64) {
        let r = file.resume.as_deref().unwrap();
        (r.rebases, r.refused, r.shift())
    }

    #[test]
    fn a_resume_just_past_the_window_is_rebased_not_left_pending() {
        // The case that kept the Metronic in a reset loop: sector 338 (172 KiB), 44 KiB past the live edge, which the
        // producer can never reach while the host does not read.
        let mut s = tagged(400 * 1024);
        let mut r = Resume::new(true);
        let mut file = StreamFile::with_resume(&mut s, &mut r);
        file.begin_session();
        for i in 0..4 {
            assert_eq!(read(&mut file, i).0, ReadStatus::Ready);
        }
        assert!(338 > last_reachable_index(&file));
        let (status, sector) = read(&mut file, 338);
        assert_eq!(status, ReadStatus::Ready);
        let origin = origin_of(&file);
        assert_eq!(sector, tag(origin, 0));
        assert_eq!(read(&mut file, 339).1, tag(origin, 1));
        assert_eq!(read(&mut file, 338).1, tag(origin, 0));
        assert_eq!(counts(&file), (1, 0, 338 * 512));
        assert_eq!(file.resume.as_deref().unwrap().last_index, 338);
    }

    #[test]
    fn a_resume_the_stream_can_reach_waits_a_moment_and_is_served_without_a_rebase() {
        let mut s = tagged(400 * 1024);
        let mut r = Resume::new(true);
        let mut file = StreamFile::with_resume(&mut s, &mut r);
        file.begin_session();
        for i in 0..4 {
            assert_eq!(read(&mut file, i).0, ReadStatus::Ready);
        }
        let base = origin_of(&file);
        // 140 KiB: 12 KiB past the live edge, reachable (the lead is 160 KiB): the producer gets there.
        let index = 280;
        assert!(index <= last_reachable_index(&file));
        assert_eq!(read(&mut file, index).0, ReadStatus::Pending);
        assert_eq!(counts(&file).0, 0);
        let more = file.stream.written() + 16384;
        fill(file.stream, more);
        let (status, sector) = read(&mut file, index);
        assert_eq!(status, ReadStatus::Ready);
        assert_eq!(sector, tag(base, index as u64));
        assert_eq!(counts(&file), (0, 0, 0));
    }

    #[test]
    fn the_limit_of_what_the_stream_can_reach_is_the_limit_of_a_rebase() {
        for (delta, rebased) in [(0u32, 0u32), (1, 1)] {
            let mut s = tagged(400 * 1024);
            let mut r = Resume::new(true);
            let mut file = StreamFile::with_resume(&mut s, &mut r);
            file.begin_session();
            assert_eq!(read(&mut file, 0).0, ReadStatus::Ready);
            let index = last_reachable_index(&file) + delta;
            let status = read(&mut file, index).0;
            assert_eq!(counts(&file).0, rebased);
            assert_eq!(status == ReadStatus::Ready, rebased == 1);
        }
    }

    #[test]
    fn after_a_close_rebase_a_later_unreachable_seek_does_not_rebase_again() {
        let mut s = tagged(400 * 1024);
        let mut r = Resume::new(true);
        let mut file = StreamFile::with_resume(&mut s, &mut r);
        file.begin_session();
        assert_eq!(read(&mut file, 338).0, ReadStatus::Ready);
        let origin = origin_of(&file);
        // 1 MiB further on: unreachable, but the origin is fixed for the session.
        assert_ne!(read(&mut file, 338 + 2048).0, ReadStatus::Expired);
        assert_eq!(origin_of(&file), origin);
        assert_eq!(counts(&file).0, 1);
    }

    #[test]
    fn a_metadata_read_of_the_head_is_never_a_resume_and_a_new_session_may_resume_again() {
        let mut s = tagged(400 * 1024);
        let mut r = Resume::new(true);
        let mut file = StreamFile::with_resume(&mut s, &mut r);
        file.begin_session();
        for i in 0..HEAD_SECTORS {
            assert_eq!(read(&mut file, i).0, ReadStatus::Ready);
        }
        assert_eq!(counts(&file).0, 0);
        file.end_session();
        // Station change: the host detaches and attaches again, the stream goes on; the new session resumes.
        file.begin_session();
        assert_eq!(read(&mut file, 338).0, ReadStatus::Ready);
        assert_eq!(counts(&file).0, 1);
        file.end_session();
        file.begin_session();
        assert_eq!(read(&mut file, 0).0, ReadStatus::Ready);
        assert_eq!((counts(&file).0, counts(&file).2), (1, 0));
    }
}
