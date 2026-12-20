#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root"
source parity/quartz/quartz.env
revision=${1:-$QUARTZ_REVISION}
if [[ $# -gt 1 || ! $revision =~ ^[0-9a-f]{40}$ ]]; then
  echo "Usage: bash parity/quartz/setup-quartz.sh [full Quartz commit SHA]" >&2
  exit 2
fi
core="$root/packages/quartz"
if [[ ! -d "$core/.git" ]]; then
  git init -q "$core"
  git -C "$core" remote add origin https://github.com/jackyzha0/quartz.git
fi
if ! git -C "$core" cat-file -e "$revision^{commit}" 2>/dev/null; then
  git -C "$core" fetch --depth=1 origin "$revision"
fi
git -C "$core" checkout --detach "$revision"
if [[ -n $(git -C "$core" status --porcelain --untracked-files=no) ]]; then
  echo "The Quartz checkout contains tracked changes. Use a clean reference checkout." >&2
  exit 1
fi
cd "$core"
if [[ "$revision" == "$QUARTZ_REVISION" ]]; then
  test "$(node -p 'require("./package.json").version')" = "$QUARTZ_VERSION"
fi
mkdir -p "$root/rust/.parity"
printf "preparing\n" > "$root/rust/.parity/revision"
npm ci --no-audit --no-fund
cd "$root"
npm ci --ignore-scripts --no-audit --no-fund
mkdir -p rust/.parity/default-assets
assets=$(mktemp -d "$root/rust/.parity/asset-build.XXXXXXXX")
bash parity/quartz/build-reference.sh default "$assets" --glint-assets
node rust/prepare-assets.mjs "$assets/js"
mkdir -p rust/assets-pack/fonts
cp node_modules/@expo-google-fonts/inter/400Regular/Inter_400Regular.ttf rust/assets-pack/fonts/Inter-400.ttf
cp node_modules/@expo-google-fonts/inter/700Bold/Inter_700Bold.ttf rust/assets-pack/fonts/Inter-700.ttf
cp node_modules/@expo-google-fonts/inter/LICENSE_FONT rust/assets-pack/fonts/Inter-OFL.txt
node rust/prepare-components.mjs
node rust/prepare-unit-assets.mjs
node rust/prepare-navigation.mjs
node rust/prepare-default-assets.mjs
node rust/prepare-font-metrics.mjs
node --import ./packages/quartz/node_modules/tsx/dist/loader.mjs rust/prepare-locales.mjs
bash rust/prepare-browser-assets.sh
node rust/prepare-oracles.mjs
printf '%s\n' "$revision" > rust/.parity/revision
