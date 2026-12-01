//! Bounded snapshot of the first three file sectors of one qualified opening.

use iobewi_fat16::SECTOR_SIZE;
use iobewi_mp3_stream::FrameDescriptor;

pub const CHUNK_BYTES: usize = 32;
pub const HEAD_BYTES: usize = 3 * SECTOR_SIZE;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpeningSummary {
    pub frame: FrameDescriptor,
    pub written: u64,
    pub ready: u8,
    pub completed: u8,
    pub changed: u8,
}

pub struct OpeningAudio {
    bytes: [u8; HEAD_BYTES],
    summary: Option<OpeningSummary>,
    frozen: bool,
}

impl OpeningAudio {
    // Public only across the classic crate boundary; the PR keeps `OpeningAudio` crate-private.
    #[allow(clippy::new_without_default)]
    pub const fn new() -> Self {
        Self {
            bytes: [0; HEAD_BYTES],
            summary: None,
            frozen: false,
        }
    }

    /// Keep the first image of each sector. Repeated reads only add evidence.
    /// The returned bit belongs to the current command until its outcome is known.
    pub fn record(
        &mut self,
        candidate_at_zero: bool,
        origin: FrameDescriptor,
        written: u64,
        sector: u32,
        out: &[u8; SECTOR_SIZE],
    ) -> u8 {
        if self.frozen || sector >= 3 {
            return 0;
        }
        if self.summary.is_none() && candidate_at_zero && sector == 0 {
            self.summary = Some(OpeningSummary {
                frame: origin,
                written,
                ready: 0,
                completed: 0,
                changed: 0,
            });
        }
        let Some(summary) = self
            .summary
            .as_mut()
            .filter(|summary| summary.frame == origin)
        else {
            return 0;
        };
        let bit = 1 << sector;
        let start = sector as usize * SECTOR_SIZE;
        let slot = &mut self.bytes[start..start + SECTOR_SIZE];
        if summary.ready & bit == 0 {
            slot.copy_from_slice(out);
            summary.ready |= bit;
        } else if slot != out {
            summary.changed |= bit;
            // Do not attribute a completed retransmission with different bytes
            // to the first image.
            return 0;
        }
        bit
    }

    pub fn complete(&mut self, mask: u8) {
        if !self.frozen
            && let Some(summary) = &mut self.summary
        {
            summary.completed |= mask;
        }
    }

    pub fn freeze(&mut self) -> Option<OpeningSummary> {
        self.frozen = true;
        self.summary
    }

    pub fn chunk(&self, offset: usize) -> Option<[u8; CHUNK_BYTES]> {
        if !self.frozen || offset >= HEAD_BYTES || !offset.is_multiple_of(CHUNK_BYTES) {
            return None;
        }
        let mask = self.summary?.ready;
        if mask & (1 << (offset / SECTOR_SIZE)) == 0 {
            return None;
        }
        self.bytes[offset..offset + CHUNK_BYTES].try_into().ok()
    }

    pub fn rearm(&mut self) {
        self.summary = None;
        self.frozen = false;
    }
}
