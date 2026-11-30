# USB MSC: resuming at a remembered position (#31)

The Metronic remembers the file offset it had reached (a byte offset, applied as is across stations and bit
rates). When it reopens the disk it may ask for that offset as its *first audio read*, before any sequential
read. A live stream cannot serve it: a position in the past has left the window, a position in the future does
not exist yet. Waiting makes the host reset the bus after about 3 s and ask again (a re-enumeration loop);
answering zeroes makes it give up.

`streambewi::stream_policy::Resume` (always on in the product, `RESUME_REBASE` in `app/src/stream.rs`) therefore fixes the
origin of an MSC session once, on its first audio read, when the stream could not serve that read.

| Event | Rule |
|---|---|
| New session | `begin_session` of the file: MSC connected, or the host reopening sector 0 |
| Metadata | Reads below the volume data area (boot, FAT, root) never reach the file; sectors 0 to 7 of the file (`HEAD_SECTORS`) are never a resume |
| Trigger | The first read of a file sector `>= HEAD_SECTORS` of the session whose end lies beyond `read_end + MAX_LEAD_BYTES` |
| Why that limit | The producer may run `MAX_LEAD_BYTES` (80 KiB) past what the session has read. A sector beyond that stays `Pending` for as long as the host does not read: for ever |
| Operation | `begin_session()` (origin at the live edge minus 64 KiB of history) and the file offset the host asked for is bound to it (`shift`). Audio is real stream bytes, never fabricated |
| Reachable first read | No rebase, however close to the live edge: the producer gets there within a moment (at most 80 KiB, a few seconds at 16 KB/s) |
| Refused | In the last 1 MiB of the file (Windows tail probe: zeroes at once, as before); or the origin is already fixed by an earlier audio read |
| Before the origin | `Expired`, zeroes. Sector 0 reopens the file: the origin returns to sector 0 |
| Later reads | Same mapping (`offset - shift`) for re-reads and multi-sector commands, until the window moves past them (`Expired`) |
| Seeks later in a session | The unchanged policy: wait if near, zeroes beyond `FAR_AHEAD_BYTES`. The origin never moves again |

Invariants of a logical file session: the first audio read can commit its origin (including the remembered-offset
rebase). Within the committed mapping, a retained sector answers the same bytes; expired sectors are not
presented as audio. A recognized reopening starts a new logical file session, even if the USB connection
itself stays up.

Terminology:

| Concept | Meaning |
|---|---|
| Production position (written/live) | Absolute count of bytes accepted into the rolling window, not bytes received from HTTP |
| Consumption position (read_end/consumed) | Highest successfully read absolute byte end in the current window session |
| File origin and shift | Mapping from logical file offsets into the rolling window |
| MSC connection | USB attachment and protocol lifecycle; not necessarily one logical file session |
| Reopening / REBASE | A new logical mapping under the explicit policies described here |
| Drain | Read and discard excess network bytes without advancing the production position |
| Starvation recovery | Detach after a pending read under a silent producer, then wait for a fresh prebuffer before reattaching |

StreamBeWI is a live radio adapter, not a time-shift cache. Temporal audio continuity is not guaranteed;
stable retained bytes within a committed mapping and recovery of the audible service are the goals.

## Inactive consumer and head-only retry (#47)

The network pump keeps the same 96 KiB rolling window and 80 KiB protected lead.
After two seconds of saturation without an active audio command or held detach, it
switches to overwrite: new complete MP3 frames replace old bytes. The mapping is
not changed by writing. No second audio cache is allocated. A command pins only
its remaining requested bytes, and its pin advances after a sector is copied.
A Pending sector retains its pin, not the entire historical window. Writes in
overwrite mode respect that pin even while a command is active. Real forward
progress restores protected pacing. The residual drain is reserved for blocked
commands or held sessions; discarded frames still trigger FrameJoin. Switching
policies alone is not a discontinuity.

A recognized expired sequential continuation can establish a new mapping before
the first audio sector of a command, using a confirmed retained frame boundary.
An available sector keeps its mapping; an arbitrary expired historical read
does not rebase. A recognized metadata-to-head open may renew an expired head
in overwrite mode, including an established session, with the existing minimum
512-byte effective forward displacement. Within a command the mapping is fixed
after the first audio-sector attempt, even if that attempt is unavailable.
Station changes invalidate the remaining audio command until its completion.

The existing USB starvation supervisor retains a usable session only when its
protected write allowance can accommodate the recovery prebuffer. If its next
position has expired, the held mapping is dropped and the existing attachment
path establishes a new logical session. No additional detach trigger is added.
The recovery wait still uses newly accepted production bytes, not elapsed time.

This is a live radio, not a time-shift recorder. At a new HTTP body or after discarded frames,
the producer prefers a frame with `main_data_begin == 0`. It skips at most eight dependent frames
before accepting a complete frame regardless of the reservoir, avoiding an unbounded wait on
stations that never reset it. Observable loss of framer synchronization between input chunks
also resets this policy. Loss and reacquisition within a single input chunk cannot be detected
through the current framer API; that limitation is accepted pending material evidence (R2).
This is a best-effort decoder restart, not a decoding guarantee.

A sparse, bounded index records accepted frame starts (one candidate per 1 KiB bucket, 128 buckets).
New logical sessions choose a known frame boundary within 4 KiB ahead of the default retained
origin, preferring a zero-reservoir candidate. If no candidate is available the original byte origin
is used. The positive displacement is fixed throughout the session, including repeated reads and
remembered-offset handling. Station change invalidates the index. Existing head retry recognition
and expired-sector reopening remain in effect. No extra audio cache or USB detach is introduced.

Audible first-PLAY recovery, including STOP and HTTPS PAUSE, remains to be qualified; neither
structural framing nor the bounded reservoir policy proves audio decoding.

The product disk wrapper recognizes the observed Metronic root/FAT/root/file-head sequence. A new
such sequence after at least two seconds without a file read (`HEAD_REOPEN_IDLE_LIMIT`, independent of
the saturation timeout despite the same initial value) can restart a **head-only** session
(one to `HEAD_SECTORS` sectors consumed, at most 4 KiB, no shifted origin), only if the
effective origin (rolling base plus MP3 displacement) can move forward by at least a sector.
The candidate is computed before any session mutation; refusal preserves the current mapping and read end. Q47-06 showed that a refused open may read
three sectors before stopping; the previous single-sector guard prevented every subsequent retry. Immediate or isolated re-reads keep the same bytes, and a session that progressed
beyond the recognition zone cannot use this retry rule. Expired head reopening in overwrite mode requires the recognized open or an expired sequential continuation; historical protected-mode behavior remains.
This is a bounded-memory recovery opportunity, not a guarantee that a reader accepts the new content.
No USB detach is requested by either policy. The existing starvation recovery is only eligible when
the held session has enough free space for the complete recovery prebuffer; a far-ahead pending
read against a full window must not initiate an unrecoverable disconnect. The capacity guard
reserves 65,536 + 1,444 + 1,441 bytes. A host test exercises the real framed producer and link
supervisor at this boundary, without consumer progress during the detach.

For qualification (R5), a newly connected HTTP body may remain Connected but not Ready during
STOP/PAUSE while accepted bytes are below 64 KiB. After PLAY, verify the `fresh prebuffer accepted,
ready` log, health.stream=ready and steady green LED with healthy Wi-Fi (unless a higher-priority
warning applies). Record actual sound and LED independently; do not infer either from successful
MSC commands. Preserve the qualified Wi-Fi #113 revision in the classical hardware candidate;
the OTA-based PR still retains its historical Wi-Fi dependencies.

Not addressed here, tracked in #31: the host stopping after its first 16 audio sectors (also seen without a
rebase, with valid MP3 data and correct answers), and the rare absence of enumeration.
