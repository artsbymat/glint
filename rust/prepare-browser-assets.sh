#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
assets=rust/.parity/visual-assets
mkdir -p "$assets"/{google-fonts,katex-0.16.11}
cp node_modules/katex/dist/katex.min.css node_modules/katex/dist/contrib/copy-tex.min.js "$assets/katex-0.16.11/"
cp -a node_modules/katex/dist/fonts "$assets/katex-0.16.11/"
cp node_modules/d3/dist/d3.min.js "$assets/d3-7.9.2.min.js"
cp node_modules/pixi.js/dist/pixi.min.js "$assets/pixi-8.23.0.min.js"
cp rust/app/src/units/fonts/*.ttf "$assets/google-fonts/"
cat > "$assets/google-fonts/fonts.css" <<'CSS'
@font-face { font-family: "Schibsted Grotesk"; src: url("/__visual_assets/google-fonts/SchibstedGrotesk-400.ttf"); font-weight: 400; }
@font-face { font-family: "Schibsted Grotesk"; src: url("/__visual_assets/google-fonts/SchibstedGrotesk-Bold.ttf"); font-weight: 700; }
@font-face { font-family: "Source Sans Pro"; src: url("/__visual_assets/google-fonts/SourceSansPro-Regular.ttf"); font-weight: 400; }
@font-face { font-family: "Source Sans Pro"; src: url("/__visual_assets/google-fonts/SourceSansPro-600.ttf"); font-weight: 600; }
@font-face { font-family: "Source Sans Pro"; src: url("/__visual_assets/google-fonts/SourceSansPro-400i.ttf"); font-weight: 400; font-style: italic; }
@font-face { font-family: "Source Sans Pro"; src: url("/__visual_assets/google-fonts/SourceSansPro-600i.ttf"); font-weight: 600; font-style: italic; }
@font-face { font-family: "IBM Plex Mono"; src: url("/__visual_assets/google-fonts/IBMPlexMono-400.ttf"); font-weight: 400; }
@font-face { font-family: "IBM Plex Mono"; src: url("/__visual_assets/google-fonts/IBMPlexMono-600.ttf"); font-weight: 600; }
CSS
