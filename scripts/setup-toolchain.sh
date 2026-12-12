#!/usr/bin/env bash
# Installs the pinned Xtensa Rust toolchain ("esp") with espup. Idempotent.
set -euo pipefail

version="${ESP_RUST_TOOLCHAIN_VERSION:?ESP_RUST_TOOLCHAIN_VERSION is not set}"
export_file="${ESPUP_EXPORT_FILE:-$HOME/export-esp.sh}"

if [[ -f "$export_file" ]] &&
  rustup run esp rustc --version 2>/dev/null | grep -qF "($version)"; then
  exit 0
fi

espup install \
  --targets esp32s3 \
  --std \
  --toolchain-version "$version" \
  --export-file "$export_file"
