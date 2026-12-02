"""Build C: the raw Adroit slice B, unchanged, preceded by one Xing (VBR) information frame.

C differs from B only by a well-formed VBR file start: a first frame with main_data_begin = 0 that carries
the frame count, byte count and seek table (TOC) of the file. The audio frames are B's bytes, byte for byte,
so the first audio frame still references 481 reservoir bytes that are not in the file. No re-encoding.
Standard library only. Usage: build_c.py B/RADIO.MP3 C/RADIO.MP3"""
import hashlib, os, struct, sys

BR = [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 0]
SR = [44100, 48000, 32000, 0]


def frames(d):
    """Contiguous MPEG-1 Layer III frames from offset 0; fails on any gap or trailing byte."""
    out, i = [], 0
    while i < len(d):
        h = d[i:i + 4]
        assert len(h) == 4 and h[0] == 0xFF and h[1] & 0xFE == 0xFA, f"no MPEG-1 Layer III header at {i}"
        br, sr = BR[h[2] >> 4], SR[(h[2] >> 2) & 3]
        assert br and sr, f"invalid header at {i}"
        size = 144000 * br // sr + ((h[2] >> 1) & 1)
        crc = 2 if not h[1] & 1 else 0
        mdb = (d[i + 4 + crc] << 1) | (d[i + 5 + crc] >> 7)
        out.append((i, size, br, sr, h[3] >> 6, mdb))
        i += size
    assert i == len(d), "trailing bytes"
    return out


src, dst = sys.argv[1], sys.argv[2]
b = open(src, "rb").read()
fb = frames(b)
sr, mode = fb[0][3], fb[0][4]
assert all(f[3] == sr and f[4] == mode for f in fb), "sample rate or channel mode changes"
assert sr == 48000 and mode == 0, "this builder only writes a 48 kHz stereo information frame"

# Information frame: MPEG-1 Layer III, 128 kbit/s, 48 kHz, no CRC, no padding, stereo (mode 0, as B).
info_size = 144000 * 128 // 48000  # 384 bytes
header = bytes([0xFF, 0xFB, 0x94, mode << 6])
side_info = bytes(32)  # stereo side information, all zero: main_data_begin = 0, no audio
total = info_size + len(b)
n = len(fb)
# TOC: for each percent of the duration (frames have equal duration), the byte position scaled to 256.
toc = bytes(min(255, (info_size + fb[min(n - 1, i * n // 100)][0]) * 256 // total) for i in range(100))
xing = b"Xing" + struct.pack(">III", 0x7, n, total) + toc  # flags: frames, bytes, TOC
frame0 = header + side_info + xing
frame0 += bytes(info_size - len(frame0))
c = frame0 + b

fc = frames(c)
assert fc[0][5] == 0 and fc[0][1] == info_size and len(fc) == n + 1 and c[info_size:] == b
os.makedirs(os.path.dirname(dst), exist_ok=True)
open(dst, "wb").write(c)
print(f"C: {len(c)} bytes, sha256 {hashlib.sha256(c).hexdigest()}")
print(f"information frame: {info_size} bytes, Xing frames={n} bytes={total}")
print(f"first audio frame: offset {fc[1][0]}, {fc[1][2]} kbit/s, {fc[1][1]} bytes, main_data_begin {fc[1][5]}")
print(f"B unchanged after the information frame: {c[info_size:] == b}")
