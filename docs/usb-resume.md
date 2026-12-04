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
| Production position (written/live) | Absolute count of bytes published in the MP3 frame window, not bytes received from HTTP. A frame is published as soon as the producer confirms it |
| Consumption position (read_end/consumed) | Highest successfully read absolute byte end in the current window session |
| File origin and shift | Mapping from logical file offsets into the rolling window |
| MSC connection | USB attachment and protocol lifecycle; not necessarily one logical file session |
| Reopening / REBASE | A new logical mapping under the explicit policies described here |
| Drain | Read and discard excess network bytes without advancing the production position |
| Starvation recovery | Detach after a pending read under a silent producer, then wait for a fresh prebuffer before reattaching |

StreamBeWI is a live radio adapter, not a time-shift cache. Temporal audio continuity is not guaranteed;
stable retained bytes within a committed mapping and recovery of the audible service are the goals.

## Inactive consumer and head-only retry (#47)

The network pump uses `iobewi-mp3-framer` for each HTTP body, including during drain.
Only complete, structurally confirmed MP3 frames are handed to the window (`iobewi-mp3-stream`,
`Mp3Stream<98304, 1024>`, `push_frame`): each is published at once, without a second confirmation, so
a change of sample rate or version between HTTP bodies keeps the retained frames.
It reads while the published lead is below the limit; after two seconds without room
(`CONSUMER_IDLE_LIMIT`) it consumes the body and discards whole frames.
The retained bytes and virtual offsets do not move during drain. On forward consumer progress,
normal writes resume. A connection or station change drops the incomplete framer tail.
Genuine EOF, body errors and read timeout remain visible during drain.

This is a live radio, not a time-shift recorder. At a new HTTP body or after discarded frames,
the producer prefers a frame with `main_data_begin == 0`. It skips at most eight dependent frames
before accepting a complete frame regardless of the reservoir, avoiding an unbounded wait on
stations that never reset it. Observable loss of framer synchronization between input chunks
also resets this policy. Loss and reacquisition within a single input chunk cannot be detected
through the current framer API; that limitation is accepted pending material evidence (R2).
This is a best-effort decoder restart, not a decoding guarantee.

New logical sessions choose a retained frame boundary within 4 KiB ahead of the default retained
origin, preferring a zero-reservoir frame, from the window's own frame index. If no frame starts there
the original byte origin is used. The positive displacement is fixed throughout the session, including
repeated reads and remembered-offset handling. A station change is a discontinuity of the window: the
previous station's frames expire. `Mp3Stream::select_origin` is not used for this: it does not bound
the distance to an independent frame, so it would move session origins. Existing head retry recognition
and expired-sector reopening remain in effect. No extra audio cache or USB detach is introduced.

**Retained range.** The window's frame index (1,024 entries) can retain fewer than 96 KiB when frames
are short: 24-byte MPEG-2 frames at 8 kbit/s fill it with 24 KiB. The session history (64 KiB, also the
fresh prebuffer awaited before the disk is presented) then keeps its share of what is retained (2/3),
so a new session never starts on bytes already gone. With MPEG-1 frames the byte capacity binds and it
keeps its historical value.

**Temporary producer lead.** The producer still waits for the consumer: the window wrapper keeps the
previous window's lead limit over the session's read end, so that the storage migration changes the
storage only. The limit applies to published bytes, as the file source's reachability rule does: the
producer reads the HTTP body while the published lead is below the limit, and every confirmed frame it
then holds is admitted, so every sector the file source waits for is produced (the previous read
reservation stopped production about 1.4 KiB short of what was judged reachable). The window itself
never waits. The gate is marked `TEMPORARY` in `stream_policy.rs` and goes with the step that makes the
producer independent of the consumer.

The lead is also bounded in frames, so that frame sizes falling in a VBR stream cannot expire unread
bytes: at most 853 frames (`LEAD_FRAMES`, 5/6 of the index, as 80 KiB is of 96 KiB) start at or past
the read end, whether or not the index is full. A producer read is sized so that it cannot publish
more frames than remain: at most the remaining frames times the shortest Layer III frame at the
current version and sample rate (96 bytes at 48 kHz, 24 bytes at 24 kHz). The producer's framer keeps
less than one frame and a header, so a read of `n` bytes publishes at most `ceil(n / shortest)` frames;
a read that changes the format publishes at most 86 (2 KiB at 24 bytes), and one that loses
synchronization at most 60 more from the framer's tail. The unread frames stay below 1,024 and only
frames already read leave the index. The file source treats as reachable the lead the producer is sure
to publish (`lead_limit()`): 80 KiB, or 853 frames of the shortest length if less (81,888 bytes at
48 kHz, 20,472 at 24 kHz), and at least what is already published. The producer stops only at one of the
two limits, so every sector judged reachable is produced.

Audible first-PLAY recovery, including STOP and HTTPS PAUSE, remains to be qualified; neither
structural framing nor the bounded reservoir policy proves audio decoding.

The product disk wrapper recognizes the observed Metronic root/FAT/root/file-head sequence. A new
such sequence after at least two seconds without a file read (`HEAD_REOPEN_IDLE_LIMIT`, independent of
the saturation timeout despite the same initial value) can restart a **head-only** session
(one to `HEAD_SECTORS` sectors consumed, at most 4 KiB, no shifted origin), only if the
effective origin (rolling base plus MP3 displacement) can move forward by at least a sector.
The candidate is computed before any session mutation; refusal preserves the current mapping and read end. Q47-06 showed that a refused open may read
three sectors before stopping; the previous single-sector guard prevented every subsequent retry. Immediate or isolated re-reads keep the same bytes, and a session that progressed
beyond the recognition zone cannot use this retry rule. Existing expired-sector-zero reopening is unchanged.
This is a bounded-memory recovery opportunity, not a guarantee that a reader accepts the new content.
No USB detach is requested by either policy. The existing starvation recovery is only eligible when
the held session has enough free space for the complete recovery prebuffer; a far-ahead pending
read against a full window must not initiate an unrecoverable disconnect. The capacity guard
reserves the prebuffer (65,536 bytes, or its share of a shorter retention) + 1,444 + 1,441 bytes of
byte lead. A host test exercises the real framed producer and link
supervisor at this boundary, without consumer progress during the detach. While the disk is off the
bus, the awaited prebuffer follows the retention as frames arrive, and the wait also ends when the
producer reaches its lead limit: nothing read moves that limit during the detach, so shorter frames
that stop the producer at 853 frames bring the disk back with what the window holds instead of
keeping it off the bus.

For qualification (R5), a newly connected HTTP body may remain Connected but not Ready during
STOP/PAUSE while accepted bytes are below 64 KiB. After PLAY, verify the `fresh prebuffer accepted,
ready` log, health.stream=ready and steady green LED with healthy Wi-Fi (unless a higher-priority
warning applies). Record actual sound and LED independently; do not infer either from successful
MSC commands. Preserve the qualified Wi-Fi #113 revision in the classical hardware candidate;
the OTA-based PR still retains its historical Wi-Fi dependencies.

Not addressed here, tracked in #31: the host stopping after its first 16 audio sectors (also seen without a
rebase, with valid MP3 data and correct answers), and the rare absence of enumeration.
