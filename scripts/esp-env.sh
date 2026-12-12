#!/usr/bin/env bash
# Runs a command with the environment exported by espup (LIBCLANG_PATH, PATH).
set -euo pipefail

export_file="${ESPUP_EXPORT_FILE:-$HOME/export-esp.sh}"
if [[ ! -f "$export_file" ]]; then
  echo "error: $export_file not found; run 'mise run setup' first" >&2
  exit 1
fi

# shellcheck source=/dev/null
. "$export_file"
exec "$@"
