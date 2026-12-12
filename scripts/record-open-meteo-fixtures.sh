#!/usr/bin/env bash
# Records Open-Meteo forecast responses used by tests/open_meteo.rs.
# The query must match weather::open_meteo::forecast_url. After recording,
# update the expected values in tests/open_meteo.rs.
set -euo pipefail

dir="$(cd "$(dirname "$0")/.." && pwd)/tests/fixtures/open_meteo"
fields="daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max&hourly=weather_code,temperature_2m,precipitation_probability&forecast_days=7&forecast_hours=24"

record() {
  local name="$1" query="$2"
  curl --fail --silent --show-error \
    "https://api.open-meteo.com/v1/forecast?${query}&${fields}" \
    -o "${dir}/${name}.json"
  echo >>"${dir}/${name}.json"
}

record tokyo "latitude=35.6895&longitude=139.6917&timezone=Asia%2FTokyo"
record st_johns "latitude=47.5615&longitude=-52.7126&timezone=America%2FSt_Johns"
