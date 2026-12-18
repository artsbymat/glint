#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
core="$root/packages/quartz"
if [[ ! -d "$core/node_modules" ]]; then
  echo "Run bash parity/quartz/setup-quartz.sh first." >&2
  exit 1
fi
if [[ ${1:-} == build ]]; then
  if [[ $# == 4 && $2 != -* ]]; then
    set -- build -d "$3" -o "$4" -C "$root/rust/.parity/build-config.json"
  elif [[ "$PWD" == "$root" ]]; then
    shift
    set -- build -d "$root/fixtures/site/content" -C "$core/quartz.config.default.yaml" "$@"
  fi
fi
exec node "$core/quartz/bootstrap-cli.mjs" "$@"
