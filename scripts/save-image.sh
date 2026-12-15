#!/usr/bin/env bash
# Usage: save-image.sh <output.bin>
#
# Writes the merged firmware image (bootloader, partition table, app) that is
# flashed at 0x0, using the same partition table and flash size as
# `mise run flash`, then checks that it ends before NVS.
set -euo pipefail

output="$1"
root="$(cd "$(dirname "$0")/.." && pwd)"

mkdir -p "$(dirname "$output")"
espflash save-image --chip esp32s3 --merge --skip-padding \
  --partition-table "$root/partitions.csv" --flash-size 8mb \
  "$root/target/xtensa-esp32s3-espidf/release/weather-stick" \
  "$output"
bash "$root/scripts/check-image.sh" "$output" "$root/partitions.csv"
