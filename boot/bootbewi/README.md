# Precompiled BootBeWI loader (ESP32-S3)

`bootbewi.bin` is consumed as is, never rebuilt here. It comes from the S3 artifact of the BootBeWI
"Bootloader" workflow (https://github.com/iobewi/bootbewi), `main` at
`8705ceb28b4886aa45e06b74f5aa7b4b51548cb0`; `manifest.json` is the one of that artifact.

- 30 368 bytes, SHA-256 `ae24e17dba1d27ed7dd0ba9189d2e037d8645ec14a6a964b9ede4d6284df3728`
- offset 0x0, partition table at 0x8000, DIO, 4 MiB, `verified_boot: false` (structural image checks only)

`tools/package_bootbewi.py` refuses any other binary. The ELF of the artifact (symbols) is not stored.
