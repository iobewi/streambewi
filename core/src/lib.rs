#![cfg_attr(not(test), no_std)]

//! StreamBeWI product policy on top of the IOBEWI USB radio framework: the 1 GiB virtual
//! `RADIO.MP3` geometry, the live-stream window and the far-ahead probe policy. FAT layout,
//! rolling window and USB MSC themselves live in `iobewi-fat16`, `iobewi-rolling-stream` and
//! `iobewi-usb-msc`.

pub use iobewi_fat16::{Fat16Config, Geometry};
use iobewi_fat16::{FileSource, ReadStatus, SECTOR_SIZE};
use iobewi_rolling_stream::{ReadStatus as WindowStatus, RollingStream};

/// Rolling window capacity in RAM.
pub const RING_CAPACITY: usize = 96 * 1024;
/// History kept behind a new USB session's origin, and the amount buffered before the USB
/// disk is presented.
pub const PREBUFFER_BYTES: u64 = 64 * 1024;
/// Producer lead over the consumer (backpressure).
pub const MAX_LEAD_BYTES: u64 = 80 * 1024;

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

pub type Stream = RollingStream<RING_CAPACITY>;

pub const fn new_stream() -> Stream {
    RollingStream::new(PREBUFFER_BYTES, MAX_LEAD_BYTES)
}

/// True once enough data is buffered to present the USB disk.
pub fn is_ready(stream: &Stream) -> bool {
    stream.written() >= PREBUFFER_BYTES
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

/// Sparse frame origins: one candidate per 1 KiB of accepted stream bytes.
const ORIGIN_BUCKET: u64 = 1024;
const ORIGIN_SLOTS: usize = 128;
const NO_ORIGIN: u64 = u64::MAX;

struct FrameOrigins {
    positions: [u64; ORIGIN_SLOTS],
    independent: [bool; ORIGIN_SLOTS],
}

impl FrameOrigins {
    const fn new() -> Self {
        Self {
            positions: [NO_ORIGIN; ORIGIN_SLOTS],
            independent: [false; ORIGIN_SLOTS],
        }
    }

    fn record(&mut self, position: u64, independent: bool) {
        let bucket = position / ORIGIN_BUCKET;
        let slot = (bucket % ORIGIN_SLOTS as u64) as usize;
        let old = self.positions[slot];
        if old == NO_ORIGIN
            || old / ORIGIN_BUCKET != bucket
            || independent && !self.independent[slot]
        {
            self.positions[slot] = position;
            self.independent[slot] = independent;
        }
    }

    // Search only ahead of the default origin, at most 4 KiB. Prefer a frame
    // with no backward reservoir reference; otherwise use the first boundary.
    fn choose(&self, base: u64, written: u64) -> u64 {
        self.choose_confirmed(base, written).unwrap_or(0)
    }

    fn choose_confirmed(&self, base: u64, written: u64) -> Option<u64> {
        let mut first = None;
        let mut independent = None;
        for (&position, &safe) in self.positions.iter().zip(&self.independent) {
            if position < base || position >= written || position - base > 4096 {
                continue;
            }
            first = Some(first.map_or(position, |old: u64| old.min(position)));
            if safe {
                independent = Some(independent.map_or(position, |old: u64| old.min(position)));
            }
        }
        independent.or(first).map(|position| position - base)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BufferMode {
    Protected,
    Overwrite,
}

#[derive(Clone, Copy)]
struct AudioCommand {
    first: bool,
    pin: u64,
    end_offset: u64,
    pending_offset: Option<u64>,
    invalidated: bool,
}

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
///   the producer may run at most `MAX_LEAD_BYTES` ahead of what the session has read (`read_end`), so a sector
///   ending beyond `read_end + MAX_LEAD_BYTES` would stay `Pending` for as long as the host does not read, which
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
    #[cfg(feature = "opening-diag")]
    diagnostic_synthetic: bool,
    pub mode: BufferMode,
    command: Option<AudioCommand>,
    enabled: bool,
    origins: FrameOrigins,
    /// Positive displacement from RollingStream's default base, fixed for the session.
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
            #[cfg(feature = "opening-diag")]
            diagnostic_synthetic: false,
            mode: BufferMode::Protected,
            command: None,
            enabled,
            origins: FrameOrigins::new(),
            origin_delta: 0,
            shift: 0,
            committed: false,
            rebases: 0,
            refused: 0,
            last_index: 0,
        }
    }
    pub fn begin_audio_command(&mut self, stream: &Stream, first: u32, end: u32) {
        let offset = u64::from(first) * SECTOR_SIZE as u64;
        self.command = Some(AudioCommand {
            first: true,
            pin: self
                .mapped_start(stream, offset)
                .unwrap_or(stream.written())
                .max(stream.oldest_position()),
            end_offset: u64::from(end) * SECTOR_SIZE as u64,
            pending_offset: None,
            invalidated: false,
        });
    }

    pub fn finish_audio_command(&mut self) {
        self.command = None;
    }

    pub fn command_active(&self) -> bool {
        self.command.is_some()
    }

    pub fn overwrite_allowed(&self) -> bool {
        self.mode == BufferMode::Overwrite
    }

    pub fn session_expired(&self, stream: &Stream) -> bool {
        stream.session().is_some_and(|session| {
            session
                .read_end
                .max(session.base.saturating_add(self.origin_delta))
                < stream.oldest_position()
        })
    }

    pub fn writable(&self, stream: &Stream) -> usize {
        let pin_allowance = self.command.filter(|command| !command.invalidated).map_or(
            RING_CAPACITY as u64,
            |command| {
                command
                    .pin
                    .saturating_add(RING_CAPACITY as u64)
                    .saturating_sub(stream.written())
            },
        );
        let allowed = if self.overwrite_allowed() {
            RING_CAPACITY as u64
        } else {
            stream.writable() as u64
        };
        allowed.min(pin_allowance).min(u64::MAX - stream.written()) as usize
    }

    fn mapped_start(&self, stream: &Stream, offset: u64) -> Option<u64> {
        let session = stream.session()?;
        session
            .base
            .checked_add(self.origin_delta)?
            .checked_add(offset.checked_sub(self.shift)?)
    }

    // Only the first audio sector of a command may change its mapping.
    fn may_rebase(&self) -> bool {
        self.command
            .is_none_or(|command| command.first && !command.invalidated)
    }

    fn pin_sector(&mut self, stream: &Stream, offset: u64, ready: bool, pending: bool) {
        // Keep the requested sector while Pending. Once copied, only the next
        // sector is needed. Unavailable historical sectors do not pin the ring.
        let next = if pending {
            offset
        } else {
            offset + SECTOR_SIZE as u64
        };
        let end = self.command.map_or(next, |command| command.end_offset);
        let pin = if next >= end {
            stream.written().saturating_add(RING_CAPACITY as u64)
        } else {
            self.mapped_start(stream, next)
                .unwrap_or(stream.written())
                .max(stream.oldest_position())
        };
        if let Some(command) = self.command.as_mut() {
            command.pin = pin;
            command.pending_offset = pending.then_some(offset);
            // A pending retry is not a new opening. Never remap after an
            // unavailable sector, either: MSC may already have sent zeroes.
            command.first = false;
        }
        if ready
            && offset
                >= self
                    .shift
                    .saturating_add(u64::from(HEAD_SECTORS) * SECTOR_SIZE as u64)
        {
            self.committed = true;
        }
    }

    pub fn abandon_pending_sector(&mut self, stream: &Stream) {
        if let Some(offset) = self.command.and_then(|command| command.pending_offset) {
            self.pin_sector(stream, offset, false, false);
        }
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }
    /// File offset bound to the origin of the current session.
    pub fn shift(&self) -> u64 {
        self.shift
    }
    pub fn record_frame(&mut self, position: u64, independent: bool) {
        self.origins.record(position, independent);
    }

    pub fn clear_origins(&mut self) {
        self.origins = FrameOrigins::new();
        self.origin_delta = 0;
        self.mode = BufferMode::Protected;
        self.invalidate_command();
    }

    pub fn invalidate_command(&mut self) {
        if let Some(command) = self.command.as_mut() {
            command.invalidated = true;
        }
    }

    fn new_session(&mut self, base: u64, written: u64) {
        self.mode = BufferMode::Protected;
        self.shift = 0;
        self.committed = false;
        self.origin_delta = if self.enabled {
            self.origins.choose(base, written)
        } else {
            0
        };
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
        let Some(resume) = self.resume.as_ref().filter(|r| r.enabled) else {
            return false;
        };
        let head_expired = resume.shift != 0
            || session.base.saturating_add(origin_delta) < self.stream.oldest_position();
        let retry_head_only = resume.shift == 0 && consumed > 0 && consumed <= head_bytes;
        let reopen_expired = resume.mode == BufferMode::Overwrite && head_expired;
        if !resume.may_rebase() || !(retry_head_only || reopen_expired) {
            return false;
        }
        let written = self.stream.written();
        let base = written.saturating_sub(PREBUFFER_BYTES);
        let delta = if resume.mode == BufferMode::Overwrite {
            let Some(delta) = resume.origins.choose_confirmed(base, written) else {
                return false;
            };
            delta
        } else {
            resume.origins.choose(base, written)
        };
        let next = base + delta;
        let current = session.base + origin_delta;
        if next.saturating_sub(current) < SECTOR_SIZE as u64 {
            return false;
        }
        let overwrite = resume.mode == BufferMode::Overwrite;
        self.begin_session();
        if overwrite && let Some(r) = self.resume.as_deref_mut() {
            r.origin_delta = delta;
        }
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

#[cfg(feature = "opening-diag")]
#[derive(Clone, Copy, Debug)]
pub struct OpeningSnapshot {
    pub base: Option<u64>,
    pub origin: Option<u64>,
    pub mapped: Option<u64>,
    pub shift: u64,
    pub read_end: u64,
    pub written: u64,
    pub oldest: u64,
    pub mode: BufferMode,
    pub committed: bool,
    pub confirmed: bool,
    pub independent: bool,
    pub synthetic: bool,
}

#[cfg(feature = "opening-diag")]
impl StreamFile<'_> {
    pub fn opening_snapshot(&self, index: u32) -> OpeningSnapshot {
        let session = self.stream.session();
        let resume = self.resume.as_ref();
        let delta = resume.map_or(0, |r| r.origin_delta);
        let shift = resume.map_or(0, |r| r.shift);
        let origin = session.and_then(|s| s.base.checked_add(delta));
        let mapped = origin.and_then(|p| {
            p.checked_add((u64::from(index) * SECTOR_SIZE as u64).checked_sub(shift)?)
        });
        let (confirmed, independent) = resume
            .and_then(|r| {
                let position = origin?;
                let slot = ((position / ORIGIN_BUCKET) % ORIGIN_SLOTS as u64) as usize;
                Some((
                    r.origins.positions[slot] == position,
                    r.origins.positions[slot] == position && r.origins.independent[slot],
                ))
            })
            .unwrap_or((false, false));
        OpeningSnapshot {
            base: session.map(|s| s.base),
            origin,
            mapped,
            shift,
            read_end: session.map_or(0, |s| s.read_end),
            written: self.stream.written(),
            oldest: self.stream.oldest_position(),
            mode: resume.map_or(BufferMode::Protected, |r| r.mode),
            committed: resume.is_some_and(|r| r.committed),
            confirmed,
            independent,
            synthetic: resume.is_some_and(|r| r.diagnostic_synthetic),
        }
    }
}

impl FileSource for StreamFile<'_> {
    fn begin_session(&mut self) {
        let session = self.stream.begin_session();
        if let Some(r) = self.resume.as_deref_mut() {
            r.new_session(session.base, self.stream.written());
        }
    }

    fn end_session(&mut self) {
        self.stream.end_session();
    }

    fn read_file_sector(&mut self, index: u32, out: &mut [u8; SECTOR_SIZE]) -> ReadStatus {
        #[cfg(feature = "opening-diag")]
        if let Some(r) = self.resume.as_deref_mut() {
            r.diagnostic_synthetic = false;
        }
        let file_offset = index as u64 * SECTOR_SIZE as u64;
        if self
            .resume
            .as_ref()
            .is_some_and(|r| r.command.is_some_and(|command| command.invalidated))
        {
            out.fill(0);
            return ReadStatus::Expired;
        }
        // While the producer overwrites idle history, the candidate origin
        // follows the live edge. Resolve it only when a new head command
        // actually needs it, before copying any sector of that command.
        // No physical ring rotation or metadata pattern is required.
        if index == 0
            && let Some(r) = self.resume.as_deref_mut()
            && r.enabled
            && r.mode == BufferMode::Overwrite
            && r.may_rebase()
            && let Some(session) = self.stream.session()
        {
            let written = self.stream.written();
            let base = written.saturating_sub(PREBUFFER_BYTES);
            let current = session.base.saturating_add(r.origin_delta);
            if let Some(delta) = r.origins.choose_confirmed(base, written)
                && base.saturating_add(delta).saturating_sub(current) >= SECTOR_SIZE as u64
            {
                let session = self.stream.begin_session();
                r.new_session(session.base, written);
                r.origin_delta = delta;
            }
        }
        let mut offset = file_offset;
        let mut allow_rebase = self.resume.as_ref().is_none_or(|r| r.may_rebase());
        if let Some(r) = self.resume.as_deref_mut()
            && r.enabled
            && r.mode == BufferMode::Overwrite
            && allow_rebase
            && let Some(session) = self.stream.session()
        {
            let mapped = r.mapped_start(self.stream, file_offset);
            let expected = session
                .read_end
                .saturating_sub(session.base.saturating_add(r.origin_delta))
                .saturating_add(r.shift);
            // Only a forward continuation, never an arbitrary historical or tail probe.
            if mapped.is_some_and(|start| start < self.stream.oldest_position())
                && file_offset == expected
                && index < FILE_SECTORS - TAIL_GUARD_SECTORS
            {
                let written = self.stream.written();
                let base = written.saturating_sub(PREBUFFER_BYTES);
                if let Some(delta) = r.origins.choose_confirmed(base, written)
                    && base.saturating_add(delta)
                        >= mapped.unwrap_or(0).saturating_add(SECTOR_SIZE as u64)
                {
                    let session = self.stream.begin_session();
                    r.new_session(session.base, written);
                    r.origin_delta = delta;
                    r.shift = file_offset;
                    r.committed = true;
                    r.rebases += 1;
                    r.last_index = index;
                    allow_rebase = false;
                }
            }
        }
        if let Some(r) = self.resume.as_deref_mut().filter(|r| r.enabled) {
            if allow_rebase
                && !r.committed
                && index >= HEAD_SECTORS
                && let Some(session) = self.stream.session()
            {
                // The first audio read of the session decides, once, where its origin is.
                let end = session
                    .base
                    .saturating_add(r.origin_delta)
                    .saturating_add(offset)
                    .saturating_add(SECTOR_SIZE as u64);
                let written = self.stream.written();
                let limit = if r.mode == BufferMode::Overwrite {
                    written.saturating_add(FAR_AHEAD_BYTES)
                } else {
                    session.read_end.saturating_add(MAX_LEAD_BYTES)
                };
                let unreachable = end > written && end > limit;
                if unreachable && index < FILE_SECTORS - TAIL_GUARD_SECTORS {
                    let written = self.stream.written();
                    let base = written.saturating_sub(PREBUFFER_BYTES);
                    let delta = if r.mode == BufferMode::Overwrite {
                        r.origins.choose_confirmed(base, written)
                    } else {
                        Some(r.origins.choose(base, written))
                    };
                    if let Some(delta) = delta {
                        let session = self.stream.begin_session();
                        r.new_session(session.base, written);
                        r.origin_delta = delta;
                        r.shift = offset;
                        r.rebases += 1;
                        r.last_index = index;
                    } else {
                        r.refused += 1;
                    }
                } else if unreachable {
                    r.refused += 1;
                }
                r.committed = true;
            }
            if r.shift > 0 {
                if offset < r.shift {
                    if index == 0 && allow_rebase && r.mode == BufferMode::Protected {
                        // The host reopened the file: the origin goes back to sector 0, as at an enumeration.
                        let session = self.stream.begin_session();
                        r.new_session(session.base, self.stream.written());
                    } else {
                        r.pin_sector(self.stream, file_offset, false, false);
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
            if let Some(r) = self.resume.as_deref_mut() {
                r.pin_sector(self.stream, file_offset, false, false);
            }
            #[cfg(feature = "opening-diag")]
            if let Some(r) = self.resume.as_deref_mut() {
                r.diagnostic_synthetic = true;
            }
            out.fill(0);
            return ReadStatus::Ready;
        }
        // A protected session cannot produce beyond its fixed lead without
        // a successful read. Do not wait for an impossible sector in READ(10).
        if let Some(r) = self.resume.as_deref_mut()
            && r.command_active()
            && r.mode == BufferMode::Protected
            && let Some(session) = self.stream.session()
        {
            let end = session
                .base
                .saturating_add(mapped)
                .saturating_add(SECTOR_SIZE as u64);
            if end > self.stream.written() && end > session.read_end.saturating_add(MAX_LEAD_BYTES)
            {
                r.pin_sector(self.stream, file_offset, false, false);
                out.fill(0);
                return ReadStatus::Expired;
            }
        }
        let previous_end = self.stream.session().map(|session| session.read_end);
        let mut status = self.stream.read(mapped, out);
        // Reading the first sector of the file means the player (re)opened it (e.g. stop, then
        // play on the Metronic). By then the head of the session has left the window, and
        // answering zeroes makes the player give up. Position the session exactly as an
        // enumeration does (`begin_session`: retain behind the live edge) and read again.
        // Window, prebuffer and lead are unchanged; any other expired sector is still answered
        // as expired.
        if status == WindowStatus::Expired
            && index == 0
            && allow_rebase
            && self
                .resume
                .as_ref()
                .is_none_or(|r| r.mode == BufferMode::Protected)
        {
            self.begin_session();
            mapped = self.resume.as_ref().map_or(0, |r| r.origin_delta);
            status = self.stream.read(mapped, out);
        }
        if let Some(r) = self.resume.as_deref_mut() {
            if status == WindowStatus::Ready
                && self
                    .stream
                    .session()
                    .is_some_and(|s| previous_end.is_none_or(|end| s.read_end > end))
            {
                r.mode = BufferMode::Protected;
            }
            r.pin_sector(
                self.stream,
                file_offset,
                status == WindowStatus::Ready,
                status == WindowStatus::Pending,
            );
        }
        match status {
            WindowStatus::Ready => ReadStatus::Ready,
            WindowStatus::Pending => ReadStatus::Pending,
            WindowStatus::Expired => ReadStatus::Expired,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iobewi_fat16::VirtualFat16;

    #[test]
    fn idle_head_command_uses_latest_origin_without_metadata_pattern() {
        let mut stream = tagged(RING_CAPACITY);
        let mut resume = Resume::new(true);
        let mut file = StreamFile::with_resume(&mut stream, &mut resume);
        file.begin_session();
        for tag in [0x91, 0x92, 0x93] {
            // Simulate another abandoned opening followed by idle overwrite.
            assert!(file.stream.try_push_overwrite(&vec![tag; RING_CAPACITY]));
            let base = file.stream.written() - PREBUFFER_BYTES;
            let resume = file.resume.as_deref_mut().unwrap();
            resume.mode = BufferMode::Overwrite;
            resume.record_frame(base, true);
            resume.begin_audio_command(file.stream, 0, 2);
            assert_eq!(read(&mut file, 0), (ReadStatus::Ready, [tag; SECTOR_SIZE]));
            assert_eq!(file.stream.session().unwrap().base, base);
            assert_eq!(read(&mut file, 1), (ReadStatus::Ready, [tag; SECTOR_SIZE]));
            assert_eq!(file.stream.session().unwrap().base, base);
            let resume = file.resume.as_deref_mut().unwrap();
            resume.finish_audio_command();
            assert_eq!(resume.mode, BufferMode::Protected);
            assert_eq!(read(&mut file, 0).1, [tag; SECTOR_SIZE]);
            assert_eq!(file.stream.session().unwrap().base, base);
            for index in 2..=HEAD_SECTORS {
                assert_eq!(read(&mut file, index).1, [tag; SECTOR_SIZE]);
            }
            assert_eq!(file.resume.as_ref().unwrap().mode, BufferMode::Protected);
        }
    }

    #[test]
    fn explicit_retry_protects_mapping_across_head_commands() {
        let mut stream = tagged(RING_CAPACITY);
        let mut resume = Resume::new(true);
        let mut file = StreamFile::with_resume(&mut stream, &mut resume);
        file.begin_session();
        assert_eq!(read(&mut file, 0).0, ReadStatus::Ready);
        for tag in [0x91, 0x92] {
            assert!(file.stream.try_push_overwrite(&vec![tag; RING_CAPACITY]));
            let base = file.stream.written() - PREBUFFER_BYTES;
            let resume = file.resume.as_deref_mut().unwrap();
            resume.mode = BufferMode::Overwrite;
            resume.record_frame(base, true);
            resume.begin_audio_command(file.stream, 0, 2);
            assert!(file.retry_head());
            assert_eq!(file.resume.as_ref().unwrap().mode, BufferMode::Protected);
            assert_eq!(read(&mut file, 0).1, [tag; SECTOR_SIZE]);
            assert_eq!(read(&mut file, 1).1, [tag; SECTOR_SIZE]);
            assert_eq!(file.stream.session().unwrap().base, base);
            file.resume.as_deref_mut().unwrap().finish_audio_command();
            assert_eq!(file.resume.as_ref().unwrap().mode, BufferMode::Protected);
        }
        for index in 2..=HEAD_SECTORS {
            assert_eq!(read(&mut file, index).1, [0x92; SECTOR_SIZE]);
        }
        assert_eq!(file.resume.as_ref().unwrap().mode, BufferMode::Protected);
    }

    #[test]
    fn protected_command_refuses_unreachable_future_without_remapping() {
        let mut stream = tagged(RING_CAPACITY);
        let mut resume = Resume::new(true);
        let mut file = StreamFile::with_resume(&mut stream, &mut resume);
        file.begin_session();
        assert_eq!(read(&mut file, 8).0, ReadStatus::Ready);
        let before = file.stream.session();
        let index = 200;
        file.resume
            .as_deref_mut()
            .unwrap()
            .begin_audio_command(file.stream, index, index + 1);
        assert_eq!(read(&mut file, index).0, ReadStatus::Expired);
        assert_eq!(file.stream.session(), before);
        assert_eq!(file.resume.as_ref().unwrap().rebases, 0);
        assert!(
            file.resume
                .as_ref()
                .unwrap()
                .command
                .unwrap()
                .pending_offset
                .is_none()
        );
    }

    #[test]
    fn overwrite_initial_remembered_offset_rebases_but_tail_does_not() {
        for index in [4096, FILE_SECTORS - 1] {
            let mut stream = tagged(RING_CAPACITY);
            let mut resume = Resume::new(true);
            let mut file = StreamFile::with_resume(&mut stream, &mut resume);
            file.begin_session();
            assert!(file.stream.try_push_overwrite(&vec![0x91; RING_CAPACITY]));
            let base = file.stream.written() - PREBUFFER_BYTES;
            let resume = file.resume.as_deref_mut().unwrap();
            resume.mode = BufferMode::Overwrite;
            resume.record_frame(base, true);
            resume.begin_audio_command(file.stream, index, index + 1);
            let (status, data) = read(&mut file, index);
            assert_eq!(status, ReadStatus::Ready);
            if index == 4096 {
                assert_eq!(data, [0x91; SECTOR_SIZE]);
                assert_eq!(
                    file.resume.as_ref().unwrap().shift(),
                    u64::from(index) * 512
                );
                assert_eq!(file.resume.as_ref().unwrap().rebases, 1);
            } else {
                assert_eq!(data, [0; SECTOR_SIZE]);
                assert_eq!(file.resume.as_ref().unwrap().rebases, 0);
            }
        }
    }

    #[test]
    fn abandoned_pending_sector_releases_its_pin() {
        let mut stream = tagged(RING_CAPACITY);
        let mut resume = Resume::new(true);
        let mut file = StreamFile::with_resume(&mut stream, &mut resume);
        file.begin_session();
        let index = 128;
        file.resume
            .as_deref_mut()
            .unwrap()
            .begin_audio_command(file.stream, index, index + 2);
        assert_eq!(read(&mut file, index).0, ReadStatus::Pending);
        let resume = file.resume.as_deref_mut().unwrap();
        let pin = resume.command.unwrap().pin;
        resume.abandon_pending_sector(file.stream);
        assert_eq!(resume.command.unwrap().pin, pin + SECTOR_SIZE as u64);
        assert!(resume.command.unwrap().pending_offset.is_none());
        assert!(!resume.may_rebase());
    }

    #[test]
    fn hybrid_pending_and_copied_sectors_advance_protection() {
        let mut stream = tagged(RING_CAPACITY);
        let mut resume = Resume::new(true);
        let mut file = StreamFile::with_resume(&mut stream, &mut resume);
        file.begin_session();
        assert_eq!(read(&mut file, 0).0, ReadStatus::Ready);
        let base = file.stream.session().unwrap().base;
        let index = ((file.stream.written() - base) / SECTOR_SIZE as u64) as u32;
        let resume = file.resume.as_deref_mut().unwrap();
        resume.mode = BufferMode::Overwrite;
        resume.begin_audio_command(file.stream, index, index + 2);
        assert_eq!(read(&mut file, index).0, ReadStatus::Pending);
        let resume = file.resume.as_deref_mut().unwrap();
        assert!(resume.writable(file.stream) >= 2 * SECTOR_SIZE);
        assert!(file.stream.try_push_overwrite(&[0x91; 2 * SECTOR_SIZE]));
        assert_eq!(read(&mut file, index).1, [0x91; SECTOR_SIZE]);
        let resume = file.resume.as_deref_mut().unwrap();
        assert_eq!(
            resume.command.unwrap().pin,
            base + u64::from(index + 1) * 512
        );
        assert_eq!(read(&mut file, index + 1).1, [0x91; SECTOR_SIZE]);
        let resume = file.resume.as_deref_mut().unwrap();
        assert_eq!(resume.mode, BufferMode::Protected);
        resume.finish_audio_command();
        assert!(!resume.command_active());
    }

    #[test]
    fn hybrid_expired_sequential_resume_not_historical_probe() {
        let mut stream = tagged(RING_CAPACITY);
        let mut resume = Resume::new(true);
        let mut file = StreamFile::with_resume(&mut stream, &mut resume);
        file.begin_session();
        for index in 0..16 {
            assert_eq!(read(&mut file, index).0, ReadStatus::Ready);
        }
        let old = file.stream.session();
        assert!(file.stream.try_push_overwrite(&vec![0x91; RING_CAPACITY]));
        let base = file.stream.written() - PREBUFFER_BYTES;
        let resume = file.resume.as_deref_mut().unwrap();
        resume.mode = BufferMode::Overwrite;
        resume.record_frame(base, true);
        resume.begin_audio_command(file.stream, 3, 4);
        assert_eq!(read(&mut file, 3).0, ReadStatus::Expired);
        assert_eq!(file.stream.session(), old);
        let resume = file.resume.as_deref_mut().unwrap();
        resume.finish_audio_command();
        resume.begin_audio_command(file.stream, 16, 18);
        assert_eq!(read(&mut file, 16).1, [0x91; SECTOR_SIZE]);
        assert_eq!(file.resume.as_ref().unwrap().shift(), 16 * 512);
        let new = file.stream.session().unwrap().base;
        assert_eq!(new, base);
        assert_eq!(read(&mut file, 17).1, [0x91; SECTOR_SIZE]);
        assert_eq!(file.stream.session().unwrap().base, new);
    }

    #[test]
    fn hybrid_station_change_invalidates_command_until_completion() {
        let mut stream = tagged(RING_CAPACITY);
        let mut resume = Resume::new(true);
        let mut file = StreamFile::with_resume(&mut stream, &mut resume);
        file.begin_session();
        file.resume
            .as_deref_mut()
            .unwrap()
            .begin_audio_command(file.stream, 0, 2);
        assert_eq!(read(&mut file, 0).0, ReadStatus::Ready);
        file.stream.end_session();
        file.resume.as_deref_mut().unwrap().clear_origins();
        assert!(file.stream.try_push_overwrite(&vec![0x91; RING_CAPACITY]));
        file.begin_session();
        assert_eq!(read(&mut file, 1).0, ReadStatus::Expired);
        file.resume.as_deref_mut().unwrap().finish_audio_command();
        assert_eq!(read(&mut file, 0).1, [0x91; SECTOR_SIZE]);
    }

    #[test]
    fn origin_prefers_independent_boundary_and_never_changes_on_reread() {
        let mut stream = tagged(80 * 1024);
        let mut resume = Resume::new(true);
        let base = stream.written() - PREBUFFER_BYTES;
        resume.record_frame(base + 123, false);
        resume.record_frame(base + 700, true);
        let mut file = StreamFile::with_resume(&mut stream, &mut resume);
        file.begin_session();
        assert_eq!(file.resume.as_ref().unwrap().origin_delta, 700);
        let (status, first) = read(&mut file, 0);
        assert_eq!(status, ReadStatus::Ready);
        assert_eq!(first[0], tag(base, 1));
        assert_eq!(read(&mut file, 0).1, first);
        assert_eq!(file.stream.session().unwrap().read_end, base + 1212);
    }

    #[test]
    fn retry_requires_effective_progress_before_mutating_session() {
        for advance in [0u64, 511, 512, 1024] {
            let mut stream = tagged(80 * 1024);
            let mut resume = Resume::new(true);
            let base = stream.written() - PREBUFFER_BYTES;
            // Initial effective origin is three buckets ahead of the default base.
            let old = base + 3072;
            resume.record_frame(old, true);
            let mut file = StreamFile::with_resume(&mut stream, &mut resume);
            file.begin_session();
            let first = read(&mut file, 0).1;
            let session = file.stream.session().unwrap();
            // Advance the conventional base beyond the old candidate.
            let target = old + advance;
            let count = (target - base) as usize;
            assert_eq!(file.stream.push(&vec![0x91; count]), count);
            if advance != 0 {
                file.resume
                    .as_deref_mut()
                    .unwrap()
                    .record_frame(target, true);
            }
            let before = file.stream.session();
            let delta = file.resume.as_ref().unwrap().origin_delta;
            let accepted = file.retry_head();
            assert_eq!(accepted, advance >= 512, "advance={advance}");
            if accepted {
                let next = file.stream.session().unwrap();
                assert_eq!(
                    next.base + file.resume.as_ref().unwrap().origin_delta,
                    target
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
    fn sparse_index_wraps_and_station_clear_invalidates_candidates() {
        let mut resume = Resume::new(true);
        for bucket in 0..300u64 {
            resume.record_frame(bucket * ORIGIN_BUCKET + 37, true);
        }
        let base = 250 * ORIGIN_BUCKET;
        let written = 300 * ORIGIN_BUCKET;
        assert_eq!(resume.origins.choose(base, written), 37);
        assert_eq!(resume.origins.choose(40 * ORIGIN_BUCKET, written), 0);
        resume.clear_origins();
        assert_eq!(resume.origins.choose(base, written), 0);
    }

    #[test]
    fn origin_fallback_is_bounded_and_ignores_expired_candidates() {
        let mut origins = FrameOrigins::new();
        origins.record(900, true);
        origins.record(1200, false);
        origins.record(7000, true);
        assert_eq!(origins.choose(1000, 9000), 200);
        assert_eq!(origins.choose(2000, 9000), 0);
        assert_eq!(origins.choose(1000, 1100), 0);
    }

    #[test]
    fn geometry_is_the_p3_one_gib_fat16() {
        let g = FAT16_CONFIG.geometry().unwrap();
        assert_eq!(g.file_size, 1024 * 1024 * 1024);
        assert_eq!(g.total_sectors, g.data_start_lba + 32_768 * 64);
        assert_eq!(g.fat_sectors, 129);
        assert_eq!(g.data_start_lba, 1 + 2 * 129 + 2);
    }

    fn filled(n: usize) -> Stream {
        let mut s = new_stream();
        let data: [u8; 1024] = core::array::from_fn(|i| i as u8);
        let mut left = n;
        while left > 0 {
            let k = left.min(1024);
            assert_eq!(s.push(&data[..k]), k);
            left -= k;
        }
        s
    }

    #[test]
    fn readiness_follows_prebuffer() {
        assert!(!is_ready(&filled(PREBUFFER_BYTES as usize - 1)));
        assert!(is_ready(&filled(PREBUFFER_BYTES as usize)));
    }

    #[test]
    fn session_rebases_behind_live_edge() {
        let mut s = filled(80 * 1024);
        let mut file = StreamFile::new(&mut s);
        file.begin_session();
        let mut sector = [0u8; SECTOR_SIZE];
        // base = live - 64 KiB = 16 KiB; byte 16 KiB of the stream is (16384 % 256)=0 pattern.
        assert_eq!(file.read_file_sector(0, &mut sector), ReadStatus::Ready);
        assert_eq!(sector[1], 1);
    }

    #[test]
    fn read_classification_matches_the_reference() {
        let mut s = filled(80 * 1024);
        let mut file = StreamFile::new(&mut s);
        file.begin_session();
        let mut sector = [0u8; SECTOR_SIZE];
        // Just past the live edge (the Metronic pacing case): wait.
        assert_eq!(file.read_file_sector(128, &mut sector), ReadStatus::Pending);
        // Windows tail probe of the 1 GiB file: answered at once with zeroes.
        let tail = FAT16_CONFIG.geometry().unwrap().file_size / SECTOR_SIZE as u32 - 1;
        sector.fill(0xAA);
        assert_eq!(file.read_file_sector(tail, &mut sector), ReadStatus::Ready);
        assert!(sector.iter().all(|b| *b == 0));
    }

    #[test]
    fn reopening_the_file_rebases_instead_of_serving_zeroes() {
        let mut s = filled(80 * 1024);
        let mut file = StreamFile::new(&mut s);
        file.begin_session();
        let base = file.stream.session().unwrap().base;
        // A player consuming sequentially lets the live edge run far past the 96 KiB window.
        let data: [u8; 1024] = core::array::from_fn(|i| (i as u8) | 1);
        let mut sector = [0u8; SECTOR_SIZE];
        let mut pos = 0u32;
        while file.stream.written() < base + 300 * 1024 {
            while file.read_file_sector(pos, &mut sector) == ReadStatus::Ready {
                pos += 1;
            }
            let n = file.stream.writable().min(1024);
            file.stream.push(&data[..n]);
        }
        // Any other expired sector is still answered as Expired (zeroes): no hidden rebase.
        assert_eq!(file.read_file_sector(5, &mut sector), ReadStatus::Expired);
        assert_eq!(file.stream.session().unwrap().base, base);
        // Reopening the file (first sector) rebases on the live edge and serves valid data.
        sector.fill(0);
        assert_eq!(file.read_file_sector(0, &mut sector), ReadStatus::Ready);
        assert!(sector.iter().all(|b| *b != 0));
        assert!(file.stream.session().unwrap().base > base);
        assert_eq!(file.read_file_sector(1, &mut sector), ReadStatus::Ready);
    }

    #[test]
    fn no_session_is_pending() {
        let mut s = filled(80 * 1024);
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

    /// A stream whose byte at absolute position `p` is `(p / 512) as u8`: a sector read says where it came from.
    fn tagged(n: usize) -> Stream {
        let mut s = new_stream();
        let mut pos = 0usize;
        while pos < n {
            let k = 1024.min(n - pos);
            let chunk: Vec<u8> = (pos..pos + k).map(|p| (p / 512) as u8).collect();
            assert_eq!(s.push(&chunk), k);
            pos += k;
        }
        s
    }

    fn read(file: &mut StreamFile<'_>, index: u32) -> (ReadStatus, [u8; SECTOR_SIZE]) {
        let mut sector = [0xAAu8; SECTOR_SIZE];
        let status = file.read_file_sector(index, &mut sector);
        (status, sector)
    }

    /// The tag of the stream sector `index` of the file maps to, given the session base.
    fn tag(base: u64, delta: u64) -> u8 {
        ((base + delta * SECTOR_SIZE as u64) / 512) as u8
    }

    #[test]
    fn resume_off_changes_nothing() {
        for enabled in [None, Some(false)] {
            let mut s = tagged(200 * 1024);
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
        let mut s = tagged(200 * 1024);
        let mut r = Resume::new(true);
        let mut file = StreamFile::with_resume(&mut s, &mut r);
        file.begin_session();
        let base = file.stream.session().unwrap().base;
        // The header probe: sectors 0 to 4, served from the session origin as always.
        for i in 0..5 {
            let (status, sector) = read(&mut file, i);
            assert_eq!(status, ReadStatus::Ready);
            assert_eq!(sector[0], tag(base, i as u64));
        }
        // The remembered position, 800 KiB past the edge: the origin is bound to the live edge, real audio comes.
        let (status, sector) = read(&mut file, 1688);
        assert_eq!(status, ReadStatus::Ready);
        let origin = file.stream.session().unwrap().base;
        assert_eq!(origin, file.stream.written() - PREBUFFER_BYTES);
        assert_eq!(sector[0], tag(origin, 0));
        assert!(
            sector.iter().all(|b| *b == sector[0]),
            "a whole sector of the stream, not a mix"
        );
        // Following sectors are the following stream sectors; a re-read answers the same bytes.
        for i in 1..4 {
            let (status, sector) = read(&mut file, 1688 + i);
            assert_eq!(status, ReadStatus::Ready);
            assert_eq!(sector[0], tag(origin, i as u64));
        }
        assert_eq!(read(&mut file, 1688).1[0], tag(origin, 0));
        // At the live edge the player paces as usual.
        let to_edge = (PREBUFFER_BYTES / SECTOR_SIZE as u64) as u32;
        assert_eq!(read(&mut file, 1688 + to_edge).0, ReadStatus::Pending);
        assert_eq!(r.rebases, 1);
        assert_eq!(r.last_index, 1688);
        assert_eq!(r.shift(), 1688 * 512);
    }

    #[test]
    fn a_multi_sector_command_that_straddles_the_origin_is_answered_sector_by_sector() {
        let mut s = tagged(200 * 1024);
        let mut r = Resume::new(true);
        let mut file = StreamFile::with_resume(&mut s, &mut r);
        file.begin_session();
        assert_eq!(read(&mut file, 1688).0, ReadStatus::Ready);
        let origin = file.stream.session().unwrap().base;
        // Sectors 1686..=1689 as one READ(10) would ask them: two before the origin, two after.
        assert_eq!(read(&mut file, 1686).0, ReadStatus::Expired);
        assert_eq!(read(&mut file, 1687).0, ReadStatus::Expired);
        assert_eq!(read(&mut file, 1688).1[0], tag(origin, 0));
        assert_eq!(read(&mut file, 1689).1[0], tag(origin, 1));
    }

    #[test]
    fn sectors_before_the_origin_are_expired_never_audio_and_sector_zero_reopens_the_file() {
        let mut s = tagged(200 * 1024);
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
        let origin = file.stream.session().unwrap().base;
        assert_eq!(sector[0], tag(origin, 0));
        assert_eq!(
            file.stream.session().unwrap().base,
            file.stream.written() - PREBUFFER_BYTES
        );
        assert_eq!(read(&mut file, 1).1[0], tag(origin, 1));
        assert_eq!(r.shift(), 0);
    }

    #[test]
    fn later_far_reads_are_seeks_answered_by_the_unchanged_policy() {
        let mut s = tagged(200 * 1024);
        let mut r = Resume::new(true);
        let mut file = StreamFile::with_resume(&mut s, &mut r);
        file.begin_session();
        assert_eq!(read(&mut file, 1688).0, ReadStatus::Ready);
        let origin = file.stream.session().unwrap().base;
        // 400 sectors past the edge: waits; 2 MiB past: zeroes at once. Neither moves the origin.
        assert_eq!(read(&mut file, 1688 + 128 + 400).0, ReadStatus::Pending);
        let (status, sector) = read(&mut file, 1688 + 128 + 5000);
        assert_eq!(status, ReadStatus::Ready);
        assert!(sector.iter().all(|b| *b == 0));
        assert_eq!(file.stream.session().unwrap().base, origin);
        assert_eq!(r.rebases, 1);
    }

    #[test]
    fn an_ordinary_audio_read_fixes_the_origin_and_a_later_far_read_does_not_rebase() {
        let mut s = tagged(200 * 1024);
        let mut r = Resume::new(true);
        let mut file = StreamFile::with_resume(&mut s, &mut r);
        file.begin_session();
        let base = file.stream.session().unwrap().base;
        for i in 0..5 {
            assert_eq!(read(&mut file, i).0, ReadStatus::Ready);
        }
        assert_eq!(read(&mut file, 8).1[0], tag(base, 8));
        // The origin is fixed by that read: a seek far ahead later waits, it does not rebase.
        assert_eq!(read(&mut file, 1688).0, ReadStatus::Pending);
        assert_eq!(r.rebases, 0);
        assert_eq!(r.shift(), 0);
    }

    #[test]
    fn pacing_at_the_live_edge_and_the_file_tail_are_not_resumes() {
        let mut s = tagged(200 * 1024);
        let mut r = Resume::new(true);
        let mut file = StreamFile::with_resume(&mut s, &mut r);
        file.begin_session();
        // Just past the edge (64 KiB of history behind the origin): the player waits for the stream.
        assert_eq!(read(&mut file, 128).0, ReadStatus::Pending);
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
        let mut s = tagged(200 * 1024);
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

    /// The sector a first audio read can still reach: the producer may run `MAX_LEAD_BYTES` past what was read.
    fn last_reachable_index(file: &StreamFile<'_>) -> u32 {
        let session = file.stream.session().unwrap();
        let end = session.read_end + MAX_LEAD_BYTES;
        ((end - session.base) / SECTOR_SIZE as u64) as u32 - 1
    }

    fn counts(file: &StreamFile<'_>) -> (u32, u32, u64) {
        let r = file.resume.as_deref().unwrap();
        (r.rebases, r.refused, r.shift())
    }

    #[test]
    fn a_resume_just_past_the_window_is_rebased_not_left_pending() {
        // The case that kept the Metronic in a reset loop: sector 169 (86 KiB), 22 KiB past the live edge, which the
        // producer can never reach while the host does not read.
        let mut s = tagged(200 * 1024);
        let mut r = Resume::new(true);
        let mut file = StreamFile::with_resume(&mut s, &mut r);
        file.begin_session();
        for i in 0..4 {
            assert_eq!(read(&mut file, i).0, ReadStatus::Ready);
        }
        assert!(169 > last_reachable_index(&file));
        let (status, sector) = read(&mut file, 169);
        assert_eq!(status, ReadStatus::Ready);
        let origin = file.stream.session().unwrap().base;
        assert_eq!(sector[0], tag(origin, 0));
        assert_eq!(read(&mut file, 170).1[0], tag(origin, 1));
        assert_eq!(read(&mut file, 169).1[0], tag(origin, 0));
        assert_eq!(counts(&file), (1, 0, 169 * 512));
        assert_eq!(file.resume.as_deref().unwrap().last_index, 169);
    }

    #[test]
    fn a_resume_the_stream_can_reach_waits_a_moment_and_is_served_without_a_rebase() {
        let mut s = tagged(200 * 1024);
        let mut r = Resume::new(true);
        let mut file = StreamFile::with_resume(&mut s, &mut r);
        file.begin_session();
        for i in 0..4 {
            assert_eq!(read(&mut file, i).0, ReadStatus::Ready);
        }
        let base = file.stream.session().unwrap().base;
        // 70 KiB: 6 KiB past the live edge, reachable (the lead is 80 KiB): the producer gets there.
        let index = 140;
        assert!(index <= last_reachable_index(&file));
        assert_eq!(read(&mut file, index).0, ReadStatus::Pending);
        assert_eq!(counts(&file).0, 0);
        let data: [u8; 8192] =
            core::array::from_fn(|i| ((file.stream.written() + i as u64) / 512) as u8);
        assert!(file.stream.push(&data) > 0);
        let (status, sector) = read(&mut file, index);
        assert_eq!(status, ReadStatus::Ready);
        assert_eq!(sector[0], tag(base, index as u64));
        assert_eq!(counts(&file), (0, 0, 0));
    }

    #[test]
    fn the_limit_of_what_the_stream_can_reach_is_the_limit_of_a_rebase() {
        for (delta, rebased) in [(0u32, 0u32), (1, 1)] {
            let mut s = tagged(200 * 1024);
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
        let mut s = tagged(200 * 1024);
        let mut r = Resume::new(true);
        let mut file = StreamFile::with_resume(&mut s, &mut r);
        file.begin_session();
        assert_eq!(read(&mut file, 169).0, ReadStatus::Ready);
        let origin = file.stream.session().unwrap().base;
        // 1 MiB further on: unreachable, but the origin is fixed for the session.
        assert_ne!(read(&mut file, 169 + 2048).0, ReadStatus::Expired);
        assert_eq!(file.stream.session().unwrap().base, origin);
        assert_eq!(counts(&file).0, 1);
    }

    #[test]
    fn a_metadata_read_of_the_head_is_never_a_resume_and_a_new_session_may_resume_again() {
        let mut s = tagged(200 * 1024);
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
        assert_eq!(read(&mut file, 169).0, ReadStatus::Ready);
        assert_eq!(counts(&file).0, 1);
        file.end_session();
        file.begin_session();
        assert_eq!(read(&mut file, 0).0, ReadStatus::Ready);
        assert_eq!((counts(&file).0, counts(&file).2), (1, 0));
    }
}
