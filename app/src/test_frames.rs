//! Complete MP3 frames for tests: the window only holds confirmed frames.

use iobewi_fat16::SECTOR_SIZE;

/// MPEG-1 Layer III, 128 kbit/s, 48 kHz.
pub(crate) const FRAME: usize = 384;
pub(crate) const HEADER: [u8; 4] = [0xff, 0xfb, 0x94, 0];

/// Byte `i` of a frame filled with `fill` after its header and a zero `main_data_begin`.
fn filler_byte(i: usize, fill: u8) -> u8 {
    match i {
        0..4 => HEADER[i],
        4 | 5 => 0,
        _ => fill,
    }
}

/// The `FrameInfo` the producer's framer gives `frame`.
pub(crate) fn info(frame: &[u8]) -> iobewi_mp3_framer::FrameInfo {
    let mut framer = iobewi_mp3_framer::Framer::new();
    let mut info = None;
    framer.push(frame, |_, _| unreachable!());
    framer.push(&frame[..4], |_, i| info = Some(i));
    info.expect("a complete frame")
}

pub(crate) fn filler(fill: u8) -> [u8; FRAME] {
    core::array::from_fn(|i| filler_byte(i, fill))
}

/// The sector at absolute position `p` of a stream of `filler(fill)` frames from position 0.
pub(crate) fn filler_sector(p: u64, fill: u8) -> [u8; SECTOR_SIZE] {
    core::array::from_fn(|i| filler_byte(((p + i as u64) % FRAME as u64) as usize, fill))
}
