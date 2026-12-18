#!/usr/bin/env bash
set -euo pipefail

if [[ $# -lt 1 || $# -gt 2 || (${2-} != "" && ${2-} != --browser) ]]; then
  echo "Usage: bash parity/quartz/capture-pr.sh <output-directory> [--browser]" >&2
  exit 2
fi
mkdir -p "$1"
output=$(cd "$1" && pwd)
if [[ -e "$output/glint-revision" ]]; then
  echo "The capture directory already contains a run. Choose a new directory." >&2
  exit 2
fi
cd "$(git rev-parse --show-toplevel)"

git rev-parse HEAD > "$output/glint-revision"
git -C packages/quartz rev-parse HEAD > "$output/quartz-revision"
status=0
for profile in default docs; do
  log="$output/$profile.log"
  if ! bash rust/compare-docs.sh "$profile" 2>&1 | tee "$log"; then
    status=1
    continue
  fi
  run=$(sed -n 's/^Comparison directory: //p' "$log" | head -n 1)
  cp "$run/comparison.json" "$output/$profile.json"
  if [[ ${2-} == --browser ]]; then
    browser="$run/pr-browser"
    if node rust/browser-interaction.mjs --profile "$profile" \
      --js-dir "$run/js" --rs-dir "$run/rs" --out "$browser" \
      --scenarios spa-navigation,search-open-close,darkmode-persistence 2>&1 | tee "$output/$profile-browser.log"; then
      cp "$browser/report/report.json" "$output/$profile-browser.json"
    else
      status=1
    fi
  fi
done
exit "$status"
