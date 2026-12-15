#!/usr/bin/env bash
# Usage: check-image.sh <image> <partitions.csv>
#
# Fails unless the merged firmware image ends before the NVS partition, so
# writing it at 0x0 leaves stored settings untouched.
set -euo pipefail

image="$1"
partitions="$2"

nvs_offset="$(awk -F, '
  /^[[:space:]]*#/ { next }
  {
    for (i = 1; i <= NF; i++) gsub(/^[[:space:]]+|[[:space:]]+$/, "", $i)
    if ($2 == "data" && $3 == "nvs") { print $4; exit }
  }
' "$partitions")"

if [[ ! "$nvs_offset" =~ ^(0x[0-9a-fA-F]+|[0-9]+)$ ]]; then
  echo "error: no nvs partition with an explicit offset in $partitions" >&2
  exit 1
fi

size="$(wc -c <"$image")"
size="${size//[[:space:]]/}"
if ((size >= nvs_offset)); then
  printf 'error: %s is %d bytes and reaches the NVS offset %#x; flashing it would erase settings\n' \
    "$image" "$size" "$((nvs_offset))" >&2
  exit 1
fi

printf '%s: %d bytes, ends before NVS at %#x\n' "$image" "$size" "$((nvs_offset))"
