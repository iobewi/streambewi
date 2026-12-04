# BootBeWI profile (ESP32-S3)

An explicit second profile: the product starts under the precompiled BootBeWI loader
(`boot/bootbewi/`, BootBeWI `8705ceb`, SHA-256 `ae24e17d…3728`). The historical A/B profile stays the
default, the reference and the way back. The BootBeWI profile has **no OTA**.

## What changes with `loader-bootbewi`

Compiled out: the A/B boot gate (probation, confirmation, rollback), its TIMG0 watchdog, `otadata` and
slot discovery, the OTA metadata claim, the maintenance start and its OTA server. `POST /api/maintenance`
answers 501. Unchanged: entry point, HAL/RTOS start, USB policy, network, and the `config` manifest,
including the historical `ota` space, so an existing store mounts without reformatting.

## Build

From a full (not shallow) clone, with the `esp` and `stable` toolchains, espflash 4.6.0, esptool 5.5.0:

```sh
cargo +stable test -p streambewi --locked --target x86_64-unknown-linux-gnu
python3 tools/package_image.py --check-layout
python3 tools/package_bootbewi.py --check-layout
FEATURES=loader-bootbewi scripts/build-image.sh out/bootbewi             # product
FEATURES=qual,loader-bootbewi scripts/build-image.sh out/bootbewi-qual   # heap and stack probe
scripts/build-image.sh out/ab                                            # historical A/B reference
```

A board feature (`board-devkitc-1`, …) combines with these. The manual "Build firmware" workflow has a
`loader` choice. The profile produces separate segments and `manifest.json`, never a merged image.

## Flash plan

| Segment | Offset | Sectors erased |
|---|---|---|
| `bootbewi.bin` (30 368 B) | 0x000000 | 0x000000–0x008000 |
| `partitions.bin` (3 072 B) | 0x008000 | 0x008000–0x009000 |
| `bootdata-blank.bin` (4 096 B of 0xFF) | 0x009000 | 0x009000–0x00A000 |
| `streambewi-esp32s3-app.bin` | 0x020000 | 0x020000–size rounded up to 4 KiB (see `manifest.json`) |

Never written: `otadata` (0x00D000–0x00F000), the second slot `ota_1` (0x1D0000–0x380000) and `config`
(0x380000–0x400000). No global erase, no merged image (the A/B first-install image blanks `config`).

The APP is `ota_0`, 0x20000 + 0x1B0000; its last 4 KiB stay free. `bootdata` is at 0x9000, a sector unused
by the A/B table but possibly holding stale data: writing `bootdata-blank.bin` establishes the blank state.
Check it by reading 0x9000–0xA000 back: all 0xFF.

## Installation on a qualification board (after the maintainer's authorization)

1. Establish the functional reference with the current firmware (Wi-Fi, station, audio) and note which
   slot it runs.
2. Back up the whole 4 MiB (0x000000–0x400000). It holds the Wi-Fi credentials: keep it private, never
   commit it or attach it to a report. Record only SHA-256 values, including those of `otadata` and `config`.
3. Program the four segments, read each back, and compare with `manifest.json`.
4. Before starting the product: read `bootdata`, `otadata`, `ota_1` and `config` back; all but `bootdata`
   must equal the backup.
5. Capture UART0 (115200) from the ROM banner.
6. After the product has run, read `otadata` and `ota_1` again (unchanged). `config` may then differ by the
   product's own writes (journal, settings); report them apart from the installation.

## Way back to A/B

Write back, from the backup of that board, 0x000000–0x00A000 and the range erased for the APP
(0x020000–end in `manifest.json`), read back and compare. `otadata` and `ota_1` were never written, so the
board returns to the slot it was running. `config` is not restored by default: the product's own writes use
the same manifest. Restoring it is a separate decision and loses later settings.

## Memory contract

The loader refuses a loaded segment in its window (0x3FCC8000–0x3FD00000 on the data bus). All loaded
segments of the product are below it. `.bss`, the stack and `dram2` are not loaded (NOBITS): the product uses
them after the jump, when the loader no longer runs. `dram2` (0x3FCDB700, 73 744 B) holds the loader's own
code and data during loading; its reuse as the second heap region must still be confirmed on a board under
HTTPS load before this profile is accepted.

## Limits

Structural image validation only (no signature, no hash check at boot). No OTA. A single APP and no fallback:
an image that fails to start needs a wired reflash.
