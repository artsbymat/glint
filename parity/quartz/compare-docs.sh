#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root"
profile=${1:-default}
case $profile in
  default|docs) ;;
  *) echo "Usage: bash parity/quartz/compare-docs.sh [default|docs]" >&2; exit 2 ;;
esac
if [[ ! -f rust/.parity/revision ]]; then
  echo "Run bash parity/quartz/setup-quartz.sh first." >&2
  exit 1
fi
if [[ $(git -C packages/quartz rev-parse HEAD) != "$(cat rust/.parity/revision)" ]]; then
  echo "Run bash parity/quartz/setup-quartz.sh to refresh assets for this Quartz revision." >&2
  exit 1
fi
work=$(mktemp -d "$root/rust/.parity/docs-$profile.XXXXXXXX")
echo "Comparison directory: $work"
bash parity/quartz/build-reference.sh "$profile" "$work"
cd "$work"
# Parity compares against upstream Quartz, so keep its static logo and social
# image instead of the embedded glint brand defaults.
TZ=UTC QUARTZ_FIXED_NOW=1797120000000 \
  cargo run --quiet --locked --features quartz-html-parity --manifest-path "$root/rust/app/Cargo.toml" --bin glint -- \
    build -d "$work/content" -o "$work/rs" \
    --static "$root/packages/quartz/quartz/static" > rs.log 2>&1 || {
  cat rs.log >&2
  exit 1
}
python3 "$root/parity/quartz/compare-docs.py"
