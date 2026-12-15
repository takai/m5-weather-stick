#!/usr/bin/env bash
# Checks that a release tag may be published, then prints the version.
#
# Usage: scripts/release-preflight.sh <tag> [project-dir]
#
# Fails if the tag is not `v` + `version` from Cargo.toml's [package], or if
# config.toml exists: build.rs would embed its Wi-Fi credentials into the
# firmware (ADR 0001), and such builds must never be distributed.
set -euo pipefail

if [[ $# -lt 1 || $# -gt 2 ]]; then
  echo "usage: $0 <tag> [project-dir]" >&2
  exit 2
fi
tag="$1"
dir="${2:-.}"

version="$(awk '
  /^\[/ { in_package = ($0 == "[package]") }
  in_package && /^version[[:space:]]*=/ {
    sub(/^version[[:space:]]*=[[:space:]]*"/, "")
    sub(/".*$/, "")
    print
    exit
  }
' "$dir/Cargo.toml")"

if [[ -z "$version" ]]; then
  echo "error: no [package] version found in $dir/Cargo.toml" >&2
  exit 1
fi

if [[ "$tag" != "v$version" ]]; then
  echo "error: tag '$tag' does not match Cargo.toml version '$version' (expected 'v$version')" >&2
  exit 1
fi

if [[ -e "$dir/config.toml" ]]; then
  echo "error: config.toml exists; its Wi-Fi credentials would be embedded in the release firmware" >&2
  exit 1
fi

echo "$version"
