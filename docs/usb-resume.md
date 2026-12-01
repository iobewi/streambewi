# USB MSC playback and recovery

StreamBeWI presents a read-only FAT16 volume containing a virtual
`RADIO.MP3`. The network producer continuously feeds complete confirmed frames
into a 96 KiB rolling MP3 window. USB reads, suspension and detachment never
pace the producer. The virtual volume geometry, station provisioning and OTA
layout follow the OTA-based `main`.

## Mapping the file

At startup and after a recovery or station change the disk waits for 64 KiB
of fresh confirmed audio in the current segment. A separate origin policy
requires at least 60 KiB of confirmed audio after the origin. It seeks a frame
64 KiB behind the live edge, preferring `main_data_begin == 0`. When there is no
eligible independent frame, it can select a confirmed dependent frame within
4 KiB of that target. Confirmation is structural. Audio decoding is observed
separately on the Metronic.

| Observation | Action |
| --- | --- |
| First sector zero without a context, or ROOT, first FAT sector, ROOT, then file sector zero | Select a confirmed origin and bind file offset zero. For a repeated short open, a still-valid origin only renews when the candidate advances by at least one sector. |
| Isolated head read or other read within the current mapping | Serve the same bytes while they remain available. |
| Remembered nonzero offset in or immediately after the previous completed audio range | Serve retained bytes. If expired, bind the requested file offset to a new confirmed origin before the next command's first sector. |
| Nonzero offset without a context, or a distant probe beyond the live edge | Return zeroes immediately for a cold, tail or far-ahead probe. A request still within the future-data window uses the normal Pending budget. |
| Read before an anchored continuation | Return zeroes unless an explicit new opening establishes a new mapping. |

The root/FAT/root sequence is an observed host hint. USB exposes no STOP or PLAY
event. An offset on a cold connection is ambiguous until a continuation sequence
can be identified. The current policy uses only the last contiguous range of
actual audio from a completed read, including its next sector, for nonzero
resynchronization. An isolated retry or probe does not establish this range.
If the host skips forward within retained audio, two adjacent, completed
commands consisting entirely of real audio establish a new continuation range
without moving the mapping. A cancelled command or an intervening probe breaks
the sequence.

## Command boundaries and outages

The MSC read-start callback decides whether the command may select an origin.
If an eligible origin is missing, the first audio sector can retry selection
within the command budget. Once selected, the mapping is fixed for the command.
Each sector copy and window update is serialized under the shared lock. The
lock is released before USB transfer or a Pending retry. If data expires
during a command, only the unavailable sectors become zeroes. A future sector
can wait within the shared 5 s budget for the command. No command retains
or reserves the producer's audio history.

Only a completed playback command that served audio commits a new mapping
and its range. Cancellation or an all-zero-fill transfer preserves the last
committed mapping and range. A committed mapping takes its continuation
range from that command, including a short playback that resumes inside the
first eight sectors.

HTTP closure expires the segment for readers immediately. A new HTTP body resets
the framer. Loss of framing also fences the current segment. A playback read
starved by producer silence, or expired on a closed or interrupted segment
without a fresh prebuffer, can trigger the existing 1.5 s USB detach. The link
reattaches after 64 KiB fresh in the current segment since detachment. Another
discontinuity resets that count. The old logical context can guide a legitimate
continuation after re-enumeration. Brightness saves also preserve the logical
context. A station change invalidates it and owns the reattachment.

## Qualification

The recorded STOP/PLAY reads `0, 0, 1, 2, 0` and the remembered PAUSE sector
1096 are software regression inputs. The qualification dossier records the
same opening sequence on successful and unsuccessful attempts. The audible
first PLAY after STOP, PAUSE resume, startup, sustained playback and recovery
after network loss require operator confirmation on the Metronic 477144.

The linked OTA ESP32-S3 ELF must reserve at least 36 KiB of stack. This static
measurement is separate from the observed stack high-water mark on hardware.

The `qual` profile logs up to 12 `qual-read` summaries at startup and after at
least two seconds without a READ(10). Each record gives the LBA, mapping,
playback eligibility, ready audio sectors, zero-fill decisions and command
outcome. On an aborted command, these counts describe what was prepared for
transfer. Use the operator's timestamp to associate the records with PLAY.

On the opening-audio diagnostic branch, `qual,usb-debug` additionally retains
the first distinct file sectors 0, 1 and 2 of the first new zero-offset mapping
in the MSC capture window. The delayed `msc-opening` summary includes the
origin, the producer position when sector 0 was copied, the first frame's
length and its `main_data_begin`. The masks mark sectors prepared with audio
(`ready`), included in a completed MSC command with matching bytes
(`completed`), and repeated with different bytes (`changed`).
`msc-opening-data` dumps the captured bytes with their offsets after
`msc-trace`. Missing chunks mean the sector was never available in that
capture. Wait for the dump before requesting another PLAY to compare two
openings. The capture is fixed at three sectors, without pinning the live ring.

Historical protocols and evidence: [issue #31](https://github.com/iobewi/streambewi/issues/31),
[issue #47](https://github.com/iobewi/streambewi/issues/47), and the
[qualification dossier](https://github.com/iobewi/streambewi/tree/1a9f4f6/docs/qualification-51).
