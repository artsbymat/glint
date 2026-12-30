# Drawing release fixtures

Use these synthetic inputs from the repository root. Keep generated sites and reference exports outside the checkout.

| Inputs | Checks |
| --- | --- |
| `content/` and `glint.config.yaml` | Shapes, bindings, fonts, themes, images, animation, presentation, partial views, nested notes, Canvas, Bases, PDF, media, provider activation and blocked references |
| `formats/` | Legacy Markdown and compressed JSON |
| `resolution/` | Nested paths, sibling reuse and cross-format cycles |
| `custom-fonts/` | Local font resolution with temporary copies of licensed faces |
| `release/` | Truncated JSON, draft transclusion, sentinel exclusion, strict failure and social image generation |

Run the following with a built executable. The release script also compares Markdown, Canvas, Bases, search, graph and multilingual outputs with the plugin absent, disabled and enabled. The Rust customization tests create conflicting pairs and change publication permissions in temporary projects.

```sh
BIN=rust/app/target/release/glint
python3 rust/excalidraw-release.py "$BIN"
sh rust/excalidraw-offline-test.sh "$BIN"
node rust/excalidraw-live-test.mjs "$BIN"
node rust/excalidraw-bench.mjs "$BIN"
```

The benchmark generates 100 through 50,100 rectangles and 50 inline copies on demand in a temporary directory. Never publish the negative cases as a production vault.

For browser checks, set SITE to a temporary directory and REF to a separate working copy of the six pinned light and dark SVG exports and their reference.json manifest. The comparison script checks input hashes before rendering. Missing exports leave the visual gate open.

```sh
"$BIN" build --no-og -d fixtures/excalidraw/content -c fixtures/excalidraw/glint.config.yaml -o "$SITE"
export GLINT_BROWSER=chromium
node rust/excalidraw-compare.mjs "$SITE" "$REF"
# Check fallback links separately from the default external player tests.
"$BIN" build --no-og -d fixtures/excalidraw/content -c fixtures/excalidraw/no-external.yaml -o "$SITE-no-external"
node rust/excalidraw-test.mjs "$SITE-no-external"
node rust/excalidraw-embed-test.mjs "$SITE"
node rust/excalidraw-viewer-test.mjs "$SITE"
node rust/excalidraw-interaction-test.mjs "$SITE"
node rust/viewer-controls-test.mjs "$SITE"
```

Repeat the first three Node commands with firefox, webkit, chrome and msedge. For a nonstandard Chrome or Edge installation, set GLINT_BROWSER_PATH to its executable. The last two suites require Chromium clipboard permissions or DevTools input. Playwright WebKit and touch emulation do not establish Safari or physical device compatibility.
