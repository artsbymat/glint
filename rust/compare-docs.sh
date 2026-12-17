#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
profile=${1:-default}
case $profile in
  default|docs) ;;
  *) echo "Usage: bash rust/compare-docs.sh [default|docs]" >&2; exit 2 ;;
esac
if [[ ! -f rust/.parity/revision ]]; then
  echo "Run bash rust/setup-quartz.sh first." >&2
  exit 1
fi
if [[ $(git -C packages/quartz rev-parse HEAD) != "$(cat rust/.parity/revision)" ]]; then
  echo "Run bash rust/setup-quartz.sh to refresh assets for this Quartz revision." >&2
  exit 1
fi
work=$(mktemp -d "$root/rust/.parity/docs-$profile.XXXXXXXX")
echo "Comparison directory: $work"
bash rust/build-reference.sh "$profile" "$work"
cargo build --quiet --locked --release --manifest-path rust/app/Cargo.toml --bin quartz-rs
cd "$work"
TZ=UTC QUARTZ_FIXED_NOW=1797120000000 \
  "$root/rust/app/target/release/quartz-rs" \
    build -d "$work/content" -o "$work/rs" > rs.log 2>&1 || {
  cat rs.log >&2
  exit 1
}
python3 "$root/rust/compare-docs.py"
