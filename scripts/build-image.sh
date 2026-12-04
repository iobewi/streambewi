#!/usr/bin/env bash
# Build the firmware and package it, the one way, for the release script and for CI.
#   scripts/build-image.sh OUT_DIR                     release image
#   FEATURES=usb-debug scripts/build-image.sh OUT_DIR  same build with extra cargo features
#   FEATURES=loader-bootbewi scripts/build-image.sh OUT_DIR   BootBeWI profile: segments and manifest
#                                      (tools/package_bootbewi.py), no merged image, no second stage build
# Writes in OUT_DIR: the ELF, the merged flashable image, the product layout, SHA256SUMS and build-info.txt.
# Requires: the esp Rust toolchain, espflash 4.6.0, Python esptool 5.5.0, and the full git history.
set -euo pipefail

if [[ $# -ne 1 ]]; then
    echo "usage: $0 OUT_DIR" >&2
    exit 2
fi
OUT="$1"
source "$(dirname "${BASH_SOURCE[0]}")/build-env.sh"
cd "$ROOT_DIR"
if [[ "$(git rev-parse --is-shallow-repository)" == "true" ]]; then
    echo "error: shallow clone; the build date comes from the git history (fetch-depth: 0)" >&2
    exit 1
fi

echo "== firmware build: $BUILD_CMD"
$BUILD_CMD

mkdir -p "$OUT"
if [[ ",${FEATURES:-}," == *,loader-bootbewi,* ]]; then
    echo "== BootBeWI profile: image validator and segments"
    VALIDATOR_ONLY=1 scripts/build-bootloader.sh "$OUT"
    python3 tools/package_bootbewi.py "$ELF_SRC" "$OUT"
    python3 tools/inspect_firmware_elf.py "$ELF_SRC" > "$OUT/firmware-layout.json"
    ( cd "$OUT" && sha256sum bootbewi.bin partitions.bin bootdata-blank.bin "$NAME-app.bin" "$NAME.elf" manifest.json > SHA256SUMS )
    {
      echo "source:            $(git rev-parse HEAD)  (features: $FEATURES)"
      echo "rustc (esp):       $(rustc +esp --version)"
      echo "espflash:          $(espflash --version)"
      echo "RUSTFLAGS:         $RUSTFLAGS"
      echo "SOURCE_DATE_EPOCH: $SOURCE_DATE_EPOCH"
      echo "build:             $BUILD_CMD"
    } > "$OUT/build-info.txt"
    cat "$OUT/SHA256SUMS"
    exit 0
fi
cp "$ELF_SRC" "$OUT/$NAME.elf"
echo "== second stage and initial otadata (OTA layout, #3)"
scripts/build-bootloader.sh "$OUT"
echo "== flashable image"
IMAGE_CMD="python3 tools/package_image.py $ELF_SRC $OUT/$NAME.bin --bootloader $OUT/bootloader.bin --otadata $OUT/otadata.bin"
$IMAGE_CMD
python3 tools/inspect_firmware_elf.py "$ELF_SRC" > "$OUT/firmware-layout.json"
( cd "$OUT" && sha256sum "$NAME.bin" "$NAME-ota.bin" "$NAME.elf" bootloader.bin otadata.bin > SHA256SUMS )

{
  echo "source:            $(git rev-parse HEAD)${FEATURES:+  (features: $FEATURES)}"
  echo "rustc (esp):       $(rustc +esp --version)"
  echo "espflash:          $(espflash --version)"
  # The linker driver brings the C start-up objects; another GCC build gives another ELF (and so another
  # app_elf_sha256 in the descriptor) with the same application code and data.
  echo "xtensa gcc:        $(for g in xtensa-esp32s3-elf-gcc xtensa-esp-elf-gcc; do command -v "$g" >/dev/null && "$g" --version | head -1 && break; done || echo unknown)"
  echo "RUSTFLAGS:         $RUSTFLAGS"
  echo "SOURCE_DATE_EPOCH: $SOURCE_DATE_EPOCH"
  echo "build:             $BUILD_CMD"
  echo "image:             $IMAGE_CMD"
  echo "sha256:"
  sed 's/^/  /' "$OUT/SHA256SUMS"
} > "$OUT/build-info.txt"
cat "$OUT/SHA256SUMS"
