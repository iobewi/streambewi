# StreamBeWI

StreamBeWI turns an ESP32-S3 into a live internet-radio source for USB players such as the
Metronic 477144 children's player: the board streams an HTTP MP3 over Wi-Fi and presents it to
the player as a read-only USB disk holding one virtual `RADIO.MP3`.

It consumes the reusable crates of `rust-mcu-libs`, pinned to
`671ca69b1103cabc1ca24f40c043e8fa73a9d21f`. The product owns S3 startup and composition.
The historical stages below describe earlier hardware evidence; the new migration
still requires its own network/Metronic acceptance.

Target stream:

```text
http://icecast.radiofrance.fr/monpetitfranceinter-midfi.mp3
```

## Goal

Make the Metronic see an ESP32-S3 as a USB mass-storage device containing a readable
`RADIO.MP3`, then progressively replace the static/diagnostic payload with the live MP3
stream.

## Architecture

- `targets/esp32`: explicit esp-hal / esp-rtos startup, one flash owner, one EKV
  Store, UART0 and boot-selected USB-JTAG or OTG, concrete S3 Wi-Fi transport,
  recovery reset and resource reservations. No Board/entry framework dependency.
- `app`: product provisioning/recovery policy, HTTP/HTTPS producer, bounded
  shared stream and USB radio composition. Its APIs accept prepared resources.
- `app/src/stream_policy.rs`: pure product policy, including 1 GiB RADIO.MP3, 96 KiB window,
  64 KiB prebuffer, 80 KiB maximum lead and far-ahead zero probes, and a one-time rebase for a host that resumes at a remembered offset (docs/usb-resume.md).
- `rust-mcu-libs`: ConfigSpace/EKV, logging, Improv, Wi-Fi mechanics, rolling,
  virtual FAT16, MSC and ESP adaptations. All Git dependencies are pinned to the
  same revision; no path patches or legacy iobewi dependencies remain.

The persisted USB flag is read before either native USB controller is constructed.
Provisioning uses UART0 plus USB-JTAG for that boot. MassStorage uses UART0 plus
OTG; the disk is exposed only after configuration and audio prebuffer are ready.
Saving credentials does not switch USB in the current boot. BOOT held for three
seconds saves provisioning mode, clears credentials, then requests a broad RTC
system reset. The logger captures to RAM without writing on Improv transports.

The target reserves a 68 KiB heap plus a 72 KiB second region in the DRAM the bootloader frees (see [HTTPS streaming](docs/https-streaming.md)), five network sockets (STA; SNTP needs the fifth) and a minimum 36 KiB
linker stack (boot assertion; a local UI request peaks around 31 KiB on the S3). The ELF inspection gate reports actual product TaskPool storage and
linker stack reservation; these are not runtime stack high-water measurements.

See [migration inventory and verification](docs/rust-mcu-libs-migration.md).
The [former Board migration](docs/board-entry-migration.md) and
[USB boot policy](docs/usb-boot-policy.md) preserve the historical rationale.

## Historical stages


### P0 — virtual FAT16 model

The `stream_policy` module defines the product policy for a deterministic read-only FAT16 disk:

- 512-byte sectors;
- 4 MiB virtual medium;
- one root file: `RADIO.MP3`;
- 2 MiB file extent;
- data supplied by a `FileSource` trait;
- host unit tests validate the BPB, FAT chain and root entry.

This layer has no ESP or USB dependency.

### P1 — ESP32-S3 USB MSC

The `streambewi-esp32` crate exposes the virtual disk through the ESP32-S3 native
USB OTG peripheral using `esp-hal` + `embassy-usb`.

The MSC implementation is intentionally small and read-only. It supports the SCSI
commands needed by a normal removable-disk host and logs every READ(10) request:

```text
msc: READ10 lba=<...> blocks=<...>
```

This trace is the main deliverable of the first Metronic test. It tells us whether the
player reads sequentially, reads ahead, seeks, or rereads old sectors.

At this stage the contents of `RADIO.MP3` are diagnostic bytes, not playable audio.
The acceptance criterion is enumeration + FAT mount + file discovery.

### P2 — live HTTP MP3 source — PASS

P1 proved on real hardware that the Metronic enumerates the device, finds `RADIO.MP3`,
shows `MP3` / `F001` and starts its playback counter. P2 then proved the complete live
path on the real Metronic: Radio France audio is audible without perceptible lag.

The ESP32-S3:

- joins Wi-Fi and gets an IPv4 configuration through DHCP;
- opens the Radio France HTTP MP3 stream;
- prebuffers 64 KiB before enabling USB MSC;
- keeps a 96 KiB rolling window;
- limits the network producer to at most 80 KiB ahead of the highest file offset consumed
  by USB;
- maps the live bytes to the existing `RADIO.MP3` sectors;
- waits when the Metronic asks for a sector that has not arrived yet.

The P1 FAT16 geometry is intentionally unchanged for the first streaming test. The
virtual file remains 2 MiB; this is enough to validate audible streaming before changing
file-system geometry or long-run behaviour.

Acceptance:

- Wi-Fi connects;
- the HTTP stream returns status 200;
- the 64 KiB prebuffer fills;
- USB enumeration starts only after prebuffer;
- Metronic shows `MP3` / `F001`;
- the Radio France stream is audible.

### P3 — continuous stream and USB-session rebasing

P3 removes the measured ~131 s P2 limit without turning the ESP into a huge storage
device.

The HTTP stream now uses a monotonic absolute byte position and runs continuously. Each
USB MSC connection creates a new session:

```text
infinite HTTP stream
        |
        | rolling 96 KiB RAM window
        v
current live position
        |
        +-- retain about 64 KiB before "now"
        |
        v
USB session base = RADIO.MP3 offset 0
```

If the Metronic disconnects and re-enumerates, offset 0 is therefore mapped to a fresh
position near the current live stream instead of the expired bytes from the first boot.

The virtual FAT16 geometry is also expanded:

- sector: 512 bytes;
- cluster: 32 KiB (64 sectors);
- `RADIO.MP3`: 1 GiB virtual size;
- about 18 h 38 min at 128 kbit/s before the host reaches the logical EOF;
- FAT entries are still generated on demand; the 1 GiB file is not stored in RAM/flash.

The network producer remains bounded to 80 KiB ahead of the USB consumer while a session
is active. With no USB session, the live stream keeps moving and the ring retains only
the latest window.

MSC logging is aggregated (one progress line per 256 READ(10) commands) instead of one
blocking UART line per read. Embassy USB internal trace is disabled by default and can be
restored with the `usb-debug` Cargo feature.

P3 hardware acceptance:

- provisioned Wi-Fi reconnects normally;
- Radio France becomes audible as in P2;
- playback continues beyond the former ~2 min 10 s boundary;
- no `stream: ... full` condition exists;
- after USB unplug/replug or host re-enumeration, a new `stream: session start ...`
  appears and playback starts from the current stream window rather than expired offset 0;
- no repeated `stream data expired` appears in normal forward playback.

## Development container

Open this repository in VS Code with the Dev Containers extension and select **Dev Containers: Reopen in Container**. The configuration uses the shared `ghcr.io/iobewi/rust-dev:latest` image from [rust_dev](https://github.com/iobewi/rust_dev); no local Dockerfile is needed. Project sources remain mounted on the host, and the project installs its pinned `esptool==5.5.0` packaging dependency when the container is created. If the stable Rust toolchain alias is absent, it is installed for the existing `cargo +stable` commands.

The image currently contains ESP Rust 1.97.0.0 and espflash 4.7.0, whereas firmware CI uses ESP Rust 1.98.1.0 and espflash 4.6.0. The container is for development; the manual Build firmware workflow remains authoritative for release builds until toolchain parity is verified. For exact release reproduction use the workflow tool versions. If GHCR requires authentication, sign in with an authorized package-read token before opening the container. USB is not passed through; use the independent [IDLab](https://github.com/iobewi/idlab) for hardware operations or the existing host-side flashing workflow.

## Build

From the repository root:

```sh
# (already at the repository root)
cargo +stable test -p streambewi --locked --target x86_64-unknown-linux-gnu

cargo +esp build -p streambewi-esp32 --release \
  -Z build-std=core,alloc \
  --target xtensa-esp32s3-none-elf
```

The firmware contains **no Wi-Fi credentials**: they are entered at runtime (see
[Wi-Fi provisioning](#wi-fi-provisioning-improv-serial)), so `dist/` can be versioned.

Packaging and flashing use `scripts/build-release.sh` and `scripts/flash.sh` below.
There is no `cargo run` flash runner: espflash 4.6.0 panics on custom data/0x40.
The packaging helper uses espflash 4.6.0 for its app image and upstream bootloader,
Espressif's v6.0 partition generator (SHA-256 checked) for the table, and
`python3 -m esptool` 5.5.0 for merging/writing. Install Python dependencies with
`python3 -m pip install esptool==5.5.0`. The partition generator is downloaded once
to ignored `target/tools`; first packaging needs network access.

## BootBeWI profile

An optional profile starts the product under the precompiled BootBeWI loader, without OTA:
[docs/bootbewi-profile.md](docs/bootbewi-profile.md).

## Radio interface

The default page now presents station favorites with their logos, a Wi-Fi panel and settings.
It is served on the setup AP or on the device's local IPv4 in a normal STA boot.
Favorites persist without reflashing; selecting a station applies it with an automatic restart.
See [radio interface](docs/radio-ui.md) for operation, limits and hardware acceptance.
See [diagnostic logs](docs/diagnostic-logs.md) for the recent-log and log-policy HTTP API (#15).

## Wi-Fi provisioning (Improv Serial)

A provisioning boot also exposes a WPA2 setup AP and a local Web form.
See [AP provisioning](docs/ap-provisioning.md) for the address, development password,
build-time override, reboot policy and hardware acceptance checklist.


Wi-Fi is configured over the USB-UART bridge (UART0) or the native USB-Serial-JTAG port, whichever the board exposes (both are served; replies go back on the requesting port), with [Improv Serial](https://www.improv-wifi.com/serial/),
the protocol ESP Web Tools speaks after flashing.

- The current Improv, Wi-Fi policy and ConfigSpace crates come from rust-mcu-libs.
- Credentials are validated through association/DHCP before their ConfigSpace commit.
  The target mounts EKV in a `config` partition of type data/0x40. Only a wholly blank
  partition is initialized. Mount failures never trigger formatting.
- NVS and EKV formats differ. There is no automatic migration of old credentials.
  Use the product partition table on a backed-up development board and provision
  again when starting from a fresh configuration region. A merged factory image
  spans the config region (4 MiB, OTA layout) and replaces it with blank bytes: provision again after
  flashing that image. Do not erase the entire
  board as an implicit recovery procedure.
- During provisioning the native port serves JTAG and no OTG driver is created.
- Credentials are committed first, then the OTG flag; a flag commit failure is an
  Improv error and a fresh provisioning request retries it.
- BOOT held 3 seconds while running commits provisioning mode before clearing
  credentials and restarting. See the policy document for partial failures.

After a successful provisioning, restart or power-cycle the board to enter MSC.
Saving credentials/flag does not switch native USB in the current boot.

Flow: flash with ESP Web Tools, choose **Connect to Wi-Fi** in its dialog (it lists the
networks seen by the board), enter the password. Boot log on success:

```text
wifi: no saved credentials; waiting for Improv provisioning
improv: provisioning ssid=...
wifi: associated ...
wifi: got IP ...
improv: provisioned, credentials saved
```

On later boots the saved network is connected automatically (`wifi: ready`), with
reconnection/backoff handled by `WifiManager`.

## Status LED

With a board feature (`board-devkitc-1`, `board-devkitc-1-v1-1` or `board-s3-zero`) the firmware shows
its main states on the board's RGB LED; without one the product has no LED. See
[docs/status-led.md](docs/status-led.md) for the states, the policy and the wiring.

## Flash StreamBeWI

Board: ESP32-S3. Two different USB connectors are involved:

| Port | Pins | Role |
| --- | --- | --- |
| native USB OTG | D+ GPIO20, D- GPIO19 | the StreamBeWI USB mass-storage device: plug into the Metronic |
| USB-UART (CP210x/CH340 bridge, "UART" label) | UART0 | flashing and serial console: plug into the PC |

The native port is JTAG in a provisioning boot and OTG in an MSC boot. UART0
continues to serve Improv in both modes. This composition installs no physical
console/panic output; stage logs below describe the historical measured firmware.
The versioned dist image has not been rebuilt for this migration.

`dist/` holds the current (P2, Improv-provisioned) image; it contains no credentials. The
older P1-only image remains in Git history (commit `5277330`).

The flashable image is a single merged image (bootloader + partition table + app) written
at `0x0`; the matching ELF is emitted beside it.

### Browser (ESP Web Tools)

Serve `dist/` (it has its own `index.html` + `manifest.json`). If your local
web flasher expects the image under `web/firmware/esp32s3-streambewi/`, copy the BIN there;
that directory is ignored by Git.

### Command line

```sh
scripts/flash.sh
scripts/flash.sh --port /dev/ttyUSB0
```

The script refuses the historical dist until `scripts/build-release.sh` has
produced an image with the new runtime metadata. The port is auto-detected by
`espflash` unless `--port` is given. Monitor only:
`espflash monitor --chip esp32s3`.

### Rebuild the artefacts

```sh
scripts/build-release.sh
```

Runs host tests, the release build (real link), and `tools/package_image.py`
with `targets/esp32/partitions.csv` and a 4 MB image header. The standalone development
layout is the OTA layout of system A (`docs/ota.md`): otadata 0xd000, ota_0 0x20000 and ota_1 0x1D0000
(1.6875 MiB each), config 0x380000/512 KiB, second stage of `rust-mcu-libs`. The merged image is a first
install of the board: it replaces the whole configuration with blank bytes. Later updates are OTA. The
earlier layout (config 0x9000, factory 0x50000) is abandoned, with no migration. Regenerates `dist/`.

`SOURCE_DATE_EPOCH` is the date of the last commit touching the sources, excluding
both delivery directories. This also avoids the old false "uncommitted changes" report
caused solely by regenerating `dist/`.

### Expected boot log

```text
streambewi: continuous HTTP MP3 -> USB MSC
stream: http://icecast.radiofrance.fr/monpetitfranceinter-midfi.mp3
```

When a host enumerates the device:

```text
msc: connected
msc: READ10 lba=... blocks=...
```

Only with `--features usb-debug` (not in the delivered image): bus lifecycle
(`usb: enabled=true`, `usb: bus reset`, `usb: addressed=N`, `usb: configured=true`,
`usb: suspended=...`), `msc: cmd op=0x.. xfer=.. tag=..` (first 24 non-READ10 commands per
session), `msc: get max lun`, and embassy-usb control-request tracing. No `bus reset` = the
host never drove the bus; reset/addressed without `configured=true` = enumeration stops
before SET_CONFIGURATION.

Other lines: `msc: bulk-only reset`, `msc: unsupported SCSI opcode=0x.. xfer=..`
(answered with CSW status 1 + sense ILLEGAL REQUEST), `msc: disconnected`.

## Gate P1-METRONIC (hardware, manual)

Precondition: StreamBeWI flashed on the ESP32-S3.

1. Start the serial monitor on the USB-UART port.
2. Plug the **native OTG** port into the Metronic 477144.
3. Wait for detection; check whether the player shows a drive / a file.
4. Save the full serial log.

Record: USB enumeration OK or not; `msc: connected` present or not; unsupported SCSI
opcodes; the READ10 sequence (first LBA, transfer sizes, re-reads, backward/forward
jumps); behaviour on unplug (`msc: disconnected`).

Not PASS without real hardware.

## Wiring

ESP32-S3 native USB FS:

- D+ = GPIO20
- D- = GPIO19

Use the board's native USB/OTG connector or a connector wired to those pins. Do not use a
USB-UART bridge port and assume it is the native OTG peripheral.

## Important limitation

P3 provides a long-lived view, not a mathematically infinite FAT file. One USB session
exposes 1 GiB (about 18 h 38 min at the measured ~128 kbit/s). A new USB session rebases
the file to the current live window. The rolling RAM window remains 96 KiB, so very large
backward seeks are intentionally unsupported; the measured Metronic access pattern is
forward-only.

### GitHub Actions

Automatic CI runs host tests and checks, and links one generic ESP32-S3 release ELF. It does not package or upload firmware. To generate a flashable image, select **Actions → Build firmware → Run workflow**, choose the board and profile, and download the resulting artifact. The manual workflow uses the existing reproducible packaging script, including bootloader, OTA image validation and checksums. Board-specific and instrumented builds are no longer checked automatically on each PR.
