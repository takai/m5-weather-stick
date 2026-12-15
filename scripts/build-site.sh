#!/usr/bin/env bash
# Builds the web installer site published on GitHub Pages.
#
# Usage: scripts/build-site.sh <version> <image.bin> <output-dir>
#
# Writes to <output-dir> (which must not exist):
#   index.html        docs/web/index.html with {{VERSION}} replaced
#   manifest.json     docs/web/manifest.json with {{VERSION}} replaced
#   weather-stick.bin the merged image, flashed at 0x0
#   screen-daily.png  the screenshot shown on the page
set -euo pipefail

if [[ $# -ne 3 ]]; then
  echo "usage: $0 <version> <image.bin> <output-dir>" >&2
  exit 2
fi
version="$1"
image="$2"
output="$3"
root="$(cd "$(dirname "$0")/.." && pwd)"

# Also keeps the version safe to substitute into HTML, JSON, and sed.
if [[ ! "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$ ]]; then
  echo "error: invalid version '$version' (expected X.Y.Z or X.Y.Z-suffix)" >&2
  exit 1
fi

if [[ ! -f "$image" ]]; then
  echo "error: image '$image' not found" >&2
  exit 1
fi

if [[ -e "$output" ]]; then
  echo "error: output '$output' already exists" >&2
  exit 1
fi

mkdir -p "$output"
for file in index.html manifest.json; do
  sed "s/{{VERSION}}/$version/g" "$root/docs/web/$file" > "$output/$file"
  if grep -q "{{" "$output/$file"; then
    echo "error: unreplaced placeholder in $file" >&2
    exit 1
  fi
done
cp "$image" "$output/weather-stick.bin"
cp "$root/docs/images/screen-daily.png" "$output/screen-daily.png"
