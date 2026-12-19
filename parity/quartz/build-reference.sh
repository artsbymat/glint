#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
core="$root/packages/quartz"
work=$(realpath "$2")
case $1 in
  default) config="$core/quartz.config.default.yaml" ;;
  docs) config="$core/quartz/cli/templates/docs.yaml" ;;
  *) echo "Expected the default or docs profile." >&2; exit 2 ;;
esac
mkdir "$work/original"
cp "$config" "$work/quartz.config.yaml"
git -C "$core" archive HEAD quartz quartz.ts package.json tsconfig.json docs | tar -x -C "$work/original"
mv "$work/original/docs" "$work/content"
cp "$config" "$work/original/quartz.config.yaml"
ln -s "$core/node_modules" "$work/original/node_modules"
git init -q "$work"
if [[ ${3:-} == --glint-assets ]]; then
  popover="$work/original/quartz/components/scripts/popover.inline.ts"
  spa="$work/original/quartz/components/scripts/spa.inline.ts"
  variables="$work/original/quartz/styles/variables.scss"
  # Backport only when building Glint's asset pack. Reference builds use Quartz as pinned.
  if ! grep -qF 'new CustomEvent("popover"' "$popover"; then
    git -C "$work" apply --directory=original "$root/parity/quartz/patches/popover-event.patch"
  fi
  if ! grep -qF 'popoverChain' "$popover"; then
    git -C "$work" apply --directory=original "$root/parity/quartz/patches/nested-popovers.patch"
  fi
  if ! grep -qF 'ownHeadElements' "$spa"; then
    git -C "$work" apply --directory=original "$root/parity/quartz/patches/spa-head-elements.patch"
  fi
  if ! grep -qF '< width <=' "$variables"; then
    git -C "$work" apply --directory=original "$root/parity/quartz/patches/layout-breakpoints.patch"
  fi
fi
cd "$work/original"
export TZ=UTC QUARTZ_FIXED_NOW=1797120000000
export NODE_OPTIONS="${NODE_OPTIONS:+$NODE_OPTIONS }--require=$root/parity/quartz/reference-clock.cjs"
node quartz/bootstrap-cli.mjs build -d "$work/content" -o "$work/js" --concurrency 1 > "$work/js.log" 2>&1 || {
  cat "$work/js.log" >&2
  exit 1
}
