# Implementation checklist

Implementation is in progress. Use [SPEC.md](SPEC.md) as the acceptance contract. Record evidence, remaining gaps and test environments per milestone. Keep generated sites, captures, caches and external checkouts outside tracked files.

## M0 · Feasibility and baseline (Q1–Q8, Q42–Q45, Q97–Q102, Q117)

- [x] Inspect repository instructions, Rust workspace, CLI, baseline, config, Canvas and publish pipeline. Capture unchanged builds with absent and disabled plugin.
- [x] Pin upstream Obsidian plugin and renderer versions. Compare Quartz parsing and rendering. Record supported formats, metadata, syntax, licenses and required notices. See [reference audit](UPSTREAM.md) and [version pins](upstream.lock.json).
- [x] Prototype the highest-risk paths with synthetic content. Demonstrate offline preview generation without external browser or Node at build time, bundled fonts, faithful geometry and safe interactive overlays. Document renderer choice and unresolved differences. See [prototype results](#m0-prototype-results).

## M1 · Input and trust boundaries (after M0, Q24–Q41, Q62–Q78, Q118–Q121)

- [x] Add opt-in config and validate precedence, invalid options and disabled behavior. Implement bounded format detection, decompression, legacy parsing and contextual diagnostics. See [M1 input checks](#m1-input-checks).
- [x] Resolve assets and transclusions with path confinement, publication checks, safe partial subsets, ambiguity handling, cycle detection and depth limits. Test repeated siblings and cross-format cycles.
- [x] Build sanitized viewer data. Verify forbidden content is absent from every artifact using synthetic sentinel strings. Test malicious HTML, SVG, links, malformed data, oversized input, traversal, symlinks and denied remote requests. See [M1 publication checks](#m1-publication-checks).

## M2 · Visual renderer (after M1, Q42–Q61)

- [x] Implement shapes, arrows, text, fonts, images, pressure, frames, clipping, link indicators, themes, CSS isolation, resolution scaling and safe fallbacks. See [renderer progress](#m2-renderer-progress).
- [x] Compare identical upstream scenes at fixed viewport, zoom, fonts, pixel ratio and theme. Verify geometry and compare screenshots for both themes. Calibrate tolerances for rasterization and antialiasing only. Record upstream provenance and inspect differences manually. See [paired comparisons](#m2-paired-comparisons).

## M3 · Viewer and embedding (after M2, Q9–Q41, Q71, Q94–Q96)

- [x] Deliver standalone, inline, partial, static, popover, fullscreen and presentation modes. Verify independent cameras, history, focus, deep links, text copy and scroll restoration. See [viewer progress](#m3-viewer-progress).
- [x] Cover Markdown, Canvas in both directions, nested drawings, PDF crops and overlays, local media, providers, websites, math, Mermaid and enabled Glint outputs. Verify fallback and activation boundaries. See [embedded content](#m3-embedded-content).
- [x] Automate pointer, keyboard, touch, theme, SPA lifecycle and nested interactions with Playwright. Assert no mutations, editing tools or Obsidian app launches including encoded links and new tabs. See [interaction checks](#m3-interaction-checks).

## M4 · Site integration (after M3, Q77–Q96)

- [x] Verify routes, aliases, equivalent and conflicting pairs, base paths, multilingual sites, explorer, tags, folders, graph, backlinks, search and other embed contexts.
- [x] Verify cached thumbnails, Open Graph, indexing, sitemap and no-script previews. Recheck authorization after changes and remove stale output.

## M5 · Runtime and distribution (after M4, Q97–Q117)

- [x] Bundle reproducibly with notices. Verify lazy loading, deduplication, deterministic builds, dependency invalidation and live reload.
- [x] Disable networking and build from cold caches using the distributed executable and local fixtures only. Check DNS and HTTP attempts, external references, thumbnails and local viewing. Record commands and results.
- [x] Benchmark 100, 1,000, 5,000, 10,000 and 50,000+ elements plus 50 inline drawings. Record hardware, build time, peak memory, bundle size, initial render, input latency and retained memory after navigation. Tune limits and verify final fidelity.

## M6 · Release gate (after M5, Q122–Q131)

- [x] Maintain English synthetic fixtures under fixtures/excalidraw with glint.config.yaml covering every prior gate. Include legacy, corrupted, restricted and large cases. Generate bulky stress data on demand.
- [x] Run Cargo formatting and workspace tests from the actual workspace. Build existing site, Canvas, Markdown, Bases, multilingual, Graph and Search cases with plugin absent, disabled and enabled. Compare original paths and CLI behavior.
- [ ] Run visual and interaction suites across the browser matrix. Distinguish emulation from real devices. Missing upstream baselines or untested targets remain open.
- [x] Document activation, configuration, formats, syntax, controls, fonts, offline use, security, troubleshooting, limitations, version provenance and licenses in English.
- [ ] Review staged changes and any commit messages for secrets, personal data and machine paths. Report evidence against every gate. Claim completion only when all requirements pass.

## Implementation evidence · experimental preview

Only completed gates are checked. The implementation advances portions of M0–M6. It is unsuitable for a full compatibility or privacy claim.

### Baseline and renderer

- Baseline fixture with an empty plugin mapping copied flow.excalidraw and generated map.excalidraw.html from Markdown. The original named mapping returned Unknown plugin. The new false setting retains the legacy output, verified on the fixture. With true, both are HTML viewer pages and index embeds both.
- Inspected Quartz parser, page type, SVG renderer and controls. Its basename lookup and SVG approximations are insufficient as an accuracy reference. Glint uses a Rust SVG projection and a custom element to test local operation. The initial preview used browser fonts. The M0 prototype adds the Excalifont subsets documented in [the reference audit](UPSTREAM.md).
- Upstream reference pin [7c01bb5](https://github.com/zsviczian/obsidian-excalidraw-plugin/tree/7c01bb52191e39651db34dbb170dd01a3f8c8b33) has manifest 2.30.1, AGPLv3, and pins @zsviczian/excalidraw 0.18.155 (MIT package). Its production font directories include Assistant, Cascadia, ComicShanns, Excalifont, Liberation, Lilita, Nunito, Virgil and Xiaolai. Other font families still need individual review.
- The installed 2.30.1 plugin exported the synthetic Map through ExcalidrawAutomate.createSVG with light theme and 16 units padding. Chromium rasterized the export and the Glint SVG at 202 × 162 on white. Exact RGB differed on 2,017 of 32,724 pixels (6.16%). The diamond lacks upstream rough paths and text uses browser metrics. This comparison only covers one scene. There is no approved tolerance or dark baseline.

### Verification

- Run cargo fmt and cargo test --offline with each manifest under rust/app and rust/obsidian-plugin-excalidraw-rs. The app workspace requires local sockets for two server tests. The separate unit tests cover compressed input, malformed input and escaping. The customization test covers opt-in, raw output removal, strict errors, invalid options, internal link conversion and deleted data.
- Build fixtures/excalidraw/content with its sibling glint.config.yaml. A debug executable emitted 174 files with an empty temporary HOME, empty PATH and a local guard terminating on libc getaddrinfo or internet socket calls under network restrictions. No guard triggered. Release packaging and full network tracing remain open.
- Run node rust/excalidraw-test.mjs with the output directory. Chromium passed isolated viewer checks for static and interactive embeds, zoom, fit, standalone links and absence of editing inputs. The harness blocks other resources. Full SPA, touch and cross-browser coverage remain open. Existing site, bases and multilingual fixture builds passed with --no-og.
- Search data included visible Start and Map text and internal graph edges. Deleted and Markdown source sentinels were absent in the enabled output. This does not cover protected dependencies, cache revocation or all metadata.

### Initial performance observations

Single debug runs on a Ryzen 7 4700U with synthetic 20 × 20 rectangles, no OG, isolated Chromium HTML loads, and a two-animation-frame wait. Timings in milliseconds are diagnostic only. The 100-element build also contained a note with 50 copies. Browser tests used a separate combined site.

| Elements | Build | HTML bytes | Navigation through paint | Zoom through paint |
| --- | ---: | ---: | ---: | ---: |
| 100 | 457 | 42000 | 96 | 33 |
| 1000 | 176 | 242403 | 97 | 33 |
| 5000 | 431 | 1141321 | 250 | 34 |
| 10000 | 723 | 2265289 | 451 | 35 |
| 50000 | 3340 | 11335470 | 1819 | 164 |
| 50 embeds | included above | — | 297 | 34 |

Peak child RSS across the initial builds reached 187432 KiB. The inline viewer script was 5147 bytes. Repeated embeds duplicate SVG. Retained memory, culling, resource sharing, production performance and cache behavior need further measurement.

### Outstanding work

Prioritize publication-safe dependency resolution, protected and partial embeds, theme and font parity, upstream path fidelity, complete Markdown and media composition, presentation controls, SPA navigation, responsive loading, invalidation and automated browser comparisons. Verify each unchecked gate above before release. See the [user guide](../../content/features/excalidraw.md) for current options and limitations.

### M0 prototype results

Rust emits a static SVG for each scene. Native SVG anchors keep the clickable area and scene geometry in the same coordinate system. The browser adds camera controls after loading. This keeps the offline path independent of Node, a DOM renderer and Obsidian. Use the projection as a preview while evaluating upstream stroke fidelity in M2.

Run these checks at repository root with the pinned synthetic fixture. Put the original Map SVG from the upstream export outside the repository. Omit the last argument to skip the optional RGB comparison.

```sh
cargo build --offline --manifest-path rust/app/Cargo.toml
sh rust/excalidraw-offline-test.sh
site=$(mktemp -d)
rust/app/target/debug/glint build -d fixtures/excalidraw/content -c fixtures/excalidraw/glint.config.yaml -o "$site"
node rust/excalidraw-test.mjs "$site" "$MAP_REFERENCE_SVG"
```

- The Linux smoke test emitted 185 files with an empty HOME and PATH. Its developer-side C guard aborts on libc Internet sockets and DNS resolution. It does not trace direct syscalls. Seven WOFF2 subsets and the OFL notice matched the originals. A separate disabled build omitted static/excalidraw. Chromium loaded the Latin subset from generated assets.
- The Geometry fixture covers negative coordinates, a rotated rectangle, a rotated ellipse, and a reversed polyline. Analytical unit checks verified rotated shape extents with 16 units of padding. Chromium confirmed the combined viewBox of -46 -46 352 297.
- A rotated internal overlay retained its hit target at 100% and 125% zoom and Enter navigated to /map.excalidraw. The external card made no request to its destination and uses noopener noreferrer. A rejected JavaScript link and embedded HTML sentinel were absent. No iframe or foreignObject runs in the preview.
- Repeating the light Map comparison with the emitted Latin font embedded for isolated SVG rasterization gave 1,873 different RGB pixels out of 32,724 (5.72%). This single diagnostic supersedes the original browser-font measurement for this prototype. Rough strokes, text layout, exact arrowheads, other fonts, dark mode, clipping and live media remain unresolved. Link cards demonstrate safe interaction only. Complete embedded content and publication tests remain M1–M3 work.

### M1 input checks

- The [configuration guide](../../content/features/excalidraw.md) records supported keys, numeric ceilings and precedence. Global interaction policy wins over embed policy. Explicit embed modifiers override the optional Glint drawing preference when the site leaves the choice open. Unknown options fail for enabled configurations.
- The [format fixtures](../../../fixtures/excalidraw/formats) exercise a locked Markdown note with an unfenced legacy scene and a parsed drawing with a wrapped LZ-String Unicode payload. Both passed a cold and a warm incremental build. The warm run reread two drawing sources for input validation and rendered zero pages.
- Unit tests cover exact headings, BOM and CRLF, malformed fences, missing and incorrect types, element limits, malformed dictionary data, truncated payloads and UTF-8 byte boundaries. CLI tests cover disabled behavior, unknown and invalid options, override order, warnings versus strict errors, and oversized frontmatter-identified drawings alongside a longer ordinary note.
- Default ceilings are 16 MiB per source, 16 MiB decoded JSON, 100,000 elements and one million dictionary entries. The first three can be lowered. Oversized Markdown classification may inspect up to 64 KiB when the configured source limit is lower. Skipping unclassifiable input prevents publication of a raw drawing. These are input limits, not a bound on total process memory.
- The offline smoke test and documentation build passed. Dependency traversal, partial publication and full artifact security checks remain separate M1 gates.

### M1 dependency resolution

- The drawing catalog indexes discovered paths, aliases and output routes. It checks publication before expanding a document. Unavailable or conflicting Embedded Files entries suppress cached rasters. An active branch tracks ancestors with a default depth of eight, a 4,096 visit budget and a 64 MiB input budget per traversal.
- `fixtures/excalidraw/resolution` and the customization tests exercise Drawing → Markdown → Canvas → Drawing, repeated siblings, independent blocks, depth limits, named frames, groups, Canvas subpaths, nested element selections, path escape, ambiguous attachments and denied sources. Unit tests cover branch cleanup after errors and subset filtering.
- A three-build cache check changed the referenced heading and then marked the note unlisted. Both the drawing and its Markdown host reflected the update and dropped the text after access changed.
- Partial previews require a public source. Static note text and Canvas projections omit rich layout. Area selection uses axis-aligned bounds and clipped frames select explicit members. Exact clipping and live media remain renderer and viewer work.

### M1 publication checks

- `drawing_publication_scans_every_artifact` walks every public directory and reads every file as bytes, including generated previews, bundled assets and indexes. It checks filenames, rejects symlinks and searches for synthetic markers and rejected base64 payloads. Positive assertions require the visible label in standalone, Markdown, nested drawing and search output.
- [Boundary fixture](../../../fixtures/excalidraw/content/Boundary.excalidraw.md) covers hidden and deleted fields, device metadata, inert literal text, hostile HTML and SVG, invalid link schemes, credentials, forged PNG data and denied remote references. The CLI test adds malformed and oversized sources, mixed-case extensions, ignored paths, traversal and an escaping symlink on Unix.
- The Linux offline guard ran the fixture build with an empty home and PATH, trapping Internet sockets and DNS calls. Playwright intercepted browser requests, checked for no requests to the denied fixture host and verified no active markup, script effects or injected anchors in the boundary viewer.
- Inline raster tests decode a rebuilt PNG and check that an appended marker has been removed. The preview uses the first frame and bounded decoded dimensions. The Rust build uses base64 0.22, image 0.25 and its GIF decoder (MIT or Apache-2.0). No external codec tool is required to build a site.
- These checks cover the current static viewer and the synthetic public output. They do not sanitize separately published attachments or provide a security guarantee for future interactive renderers. Re-run the suite when adding new output formats or embed providers.

### M2 renderer progress

- The SVG projection ports the pinned renderer's seeded generator. It covers rectangles, diamonds, ellipses, ellipse arcs, sticky notes, lines, curves, elbow paths, every fill style, dashed and dotted strokes, all arrowhead types, both ink generators with custom pen options, multiline labels, link badges and cropped, flipped or rounded images. Frame members use a rotated clip path. As in the plugin export, arrows and their labels extend past frames, a frame's opacity fades its members and marker frames are omitted. The clipped frame selector keeps the selected frame geometry without publishing its label or link.
- Scoped viewer CSS and the page and fullscreen theme selector retain the same SVG and camera. The viewer CSS restores drawing colors and weights where site rules target `text` and `a`. Vector geometry scales through the viewBox. Raster images keep their source dimensions within the M1 limits.
- Linux checks include Cargo unit and application tests, the offline guard and `rust/excalidraw-test.mjs` with Playwright Chromium at device scale 2. [Visual fixture](../../../fixtures/excalidraw/content/Visual.excalidraw.md) exercises frame hit testing, multiline text, changing stroke widths, elbow geometry and local theme switching after zoom.
- Paired comparisons ran in Chromium on Linux. Other engines belong to the M6 browser matrix. Cascadia, Liberation Sans and Xiaolai use browser fallbacks with a warning. Advanced SVG attachments fall back to a PNG or a placeholder. Fills that need more than 8,192 lines use a repeating pattern. Sticky note dates use UTC and always show the year when there is room, so builds stay reproducible. Upstream truncates tiny exponents such as `-4.28e-16` to `-4.28` in ink paths. Glint writes zero. The placeholder path never inserts raw vault SVG.
- The [font fixture](../../../fixtures/excalidraw/content/Fonts.excalidraw.md) verifies five additional families, the dark export setting and per-image SVG theme exceptions. See the [upstream audit](UPSTREAM.md) for the package integrity, metrics and licenses. Static SVG projection rejects active and external content. The opt-in export fallback checks same-directory SVG then PNG and never substitutes a full export for a failed selection. The customization suite covers disabled behavior, both formats and partial selection failure.

- [Bindings fixture](../../../fixtures/excalidraw/content/Bindings.excalidraw.md) checks modern fixed-point endpoints, orthogonal waypoints, label placement and viewport bounds in Chromium. Rust tests cover rotated targets, missing targets, inside and orbit modes, and distance-based labels. The projection preserves saved endpoints for legacy bindings and rotated arrows. Saved endpoints within one unit of the projection are kept. Orbit intersections approximate rounded corners. Labels follow the sampled curve.
- [Motion fixture](../../../fixtures/excalidraw/content/Motion.excalidraw.md) uses synthetic FFmpeg test patterns. The renderer decodes bounded GIF and WebP frame sequences, writes a PNG poster and rebuilds motion with the png 0.18 encoder. Rust tests decode the resulting APNG, compare the first and last frames, check metadata removal and force poster fallback. Chromium tests toggle reduced motion, verify local WebM playback only after activation and check that zoom and theme changes preserve playback position. MP4 playback and other browsers remain unverified.

- [Custom font fixture](../../../fixtures/excalidraw/custom-fonts) covers numeric family 4, directory discovery, provider aliases and an unmapped URL. Run `node rust/excalidraw-font-test.mjs` from the repository root after building the debug CLI. It copies two licensed WOFF2 faces into a temporary project and verifies both fonts load in Chromium without JavaScript. The Rust customization test checks subpaths, explicit overrides, ambiguous filenames, ignored files, invalid settings, strict failures and content changes. Browser testing of other font formats remains open.

### M2 paired comparisons

The installed Obsidian Excalidraw plugin 2.30.1 exported six scenes in light and dark mode with 16 units of padding, backgrounds enabled and inline fonts. See [reproduction steps](UPSTREAM.md#paired-visual-exports). Linux Chromium 160.0.8195.19 used a 1600 × 1100 viewport, 100% zoom and a device pixel ratio of 2. The harness screenshots the drawing in the built Glint page with the site styles active and the export in a page without Glint styles. Both sit at the same origin at their natural size. Repeated reference screenshots are identical, so every RGB difference counts. Results of 24 December 2026:

| Scene | Pixels | Changed, plugin fonts (light / dark) | Changed, identical fonts (light / dark) | Largest level difference |
| --- | ---: | ---: | ---: | ---: |
| Map | 130,896 | 354 / 354 | 0 / 0 | 0 |
| Visual | 230,656 | 901 / 898 | 0 / 0 | 0 |
| Bound | 316,416 | 188 / 176 | 0 / 0 | 0 |
| Sketch | 6,363,456 | 275 / 245 | 87 / 69 | 3 of 255 |
| Text | 1,113,200 | 15,468 / 15,313 | 45 / 39 | 6 of 255 |
| Images | 788,096 | 36,853 / 3,648 | 36,853 / 3,648 | 5 of 255 |

The export embeds a reduced subset of each font without all spacing data. The identical-font columns replace it with Glint's bundled files. Path numbers must match within 1e-8, and transforms, text origins and image boxes within 0.01 pixels, in every scene. Map, Visual and Bound allow no pixel difference with identical fonts. Sketch, Text and Images allow at most 6 levels, with at most 60 pixels above 2 levels. The remaining differences are rounding on label masks, rotated text and the half-transparent image. All twelve montages were inspected by eye.

Moving the comparison into the real page exposed two defects that the earlier isolated rasterization hid. Both are fixed and covered by `rust/excalidraw-test.mjs`:

- Site rules for `text` and `a` replaced saved text colors with the theme gray and made linked labels bold.
- The viewer measured labels before fonts loaded and at the display scale. Hinting changes text width by several percent, so correct fonts were sometimes stretched or squeezed. It now loads the fonts first and measures without hinting.

- Map measures 202 × 162 CSS pixels. Both diamond paths match the reference vertices and Bézier controls.
- Visual measures 272 × 212.5 CSS pixels. The frame geometry and all eight path coordinate sequences match in both themes. These cover the cross-hatch, rounded outline, elbow shaft, circle and triangle fills and strokes, and pressure outline. Removing the 8-unit corner radius changed 601 light and 639 dark pixels in the identical-font control. Chromium hit testing verifies the clipped corner excludes pointer targets.
- [Sketch](../../../fixtures/excalidraw/content/Sketch.excalidraw.md) measures 1572 × 1012 CSS pixels and combines the shape, fill, line, arrowhead, ink, sticky note, arc, curved label and frame cases. All 68 painted paths match the reference coordinates in both themes. This scene exposed a frame clip that let members show past the right edge. The clip now uses the same clip path as upstream.
- [Text](../../../fixtures/excalidraw/content/Text.excalidraw.md) covers five bundled families and the Helvetica fallback, alignment, blank lines, repeated spaces, Hebrew, accents, rotation, opacity, container labels and labels on curved arrows. Saved widths come from the plugin's own measurement.
- [Images](../../../fixtures/excalidraw/content/Images.excalidraw.md) covers crop, flip, rotation, rounded corners, opacity, frame clipping, SVG and bitmap dark inversion and the inversion exception. Its scene origin is a whole unit. At a fractional origin, clip edges differ by up to 56 levels along one device pixel row.
- A larger generated set outside the repository compared 60 filled shapes, 63 sizes and corner settings, 72 lines, 72 arrowhead cases, 12 elbow routes, 42 ink strokes and 22 notes and arcs with plugin exports in both themes. Coordinates, colors, widths, dashes and opacities matched except for the ink exponent difference noted above.
- [Bound](../../../fixtures/excalidraw/content/Bound.excalidraw.md) measures 412 × 192 CSS pixels. The fixture stores reciprocal binding references, saved endpoints, original text and the measured label width. Both themes match the label origin and seven path coordinate sequences. The arrow mask leaves five units of space around the label without covering underlying objects.
- [Bindings](../../../fixtures/excalidraw/content/Bindings.excalidraw.md) separately exercises recovery from stale endpoints and label coordinates. The pinned plugin opens the drawing and exports its label, but it draws the saved endpoints. Glint moves stale endpoints to their targets, so this case remains a Glint geometry test.

### M3 viewer progress

`node rust/excalidraw-viewer-test.mjs SITE` serves the built fixture site with all of its scripts and drives it in Playwright Chromium on Linux. It uses the [slides fixture](../../../fixtures/excalidraw/content/Slides.excalidraw.md) and the [viewer note](../../../fixtures/excalidraw/content/Viewer.md).

- Standalone pages fill the viewport. Element, group, frame and heading links move the camera and outline the target. Back and Forward restore the camera of each entry, and a reload restores the session camera.
- Two embeds of one drawing keep separate cameras. The wheel scrolls the page until the viewer has focus, and again after Escape. Explicit dimensions survive the viewer script. Partial embeds omit unselected elements and slides.
- Fullscreen and presentation return to the earlier page position. A presentation also restores the camera and focus.
- Slides follow `readFrameSlideshowData`, `orderFrames` and the line records in `ea-scripts/Slideshow.md` at the pinned plugin commit. Build animations and choosing among several line presentations are not implemented. Members stay clipped to their frames while presenting.
- Popovers contain the fitted SVG without controls. Client-side navigation between notes and drawings stops and restarts viewers around the page morph.
- The viewer script is part of the hashed `postscript` file and runs before the other site scripts. Module scripts do not load from `file://`, where drawings stay static.
- Touch gestures, screen readers and other browser engines have not been tested for these modes.

### M3 embedded content

`node rust/excalidraw-embed-test.mjs SITE` checks the [embeds fixture](../../../fixtures/excalidraw/content/Embeds.excalidraw.md), its [note](../../../fixtures/excalidraw/content/Rich.md) and its [Canvas](../../../fixtures/excalidraw/content/Board.canvas) in Playwright Chromium on Linux. External requests get a local reply.

- Notes and bases in drawings reuse the embed pass of ordinary pages. Publication, encryption, cycle and link rules therefore apply once, in the page that shows the drawing.
- The test compares pixels of a PDF crop and a page rotated by 90 degrees. The Rust tests cover missing pages, malformed files and oversized crops. Crops of pages rotated by 90 or 270 degrees copy the plugin's arithmetic and were not compared with Obsidian.
- Interactive drawings load eligible website and YouTube frames immediately when `embed.external` is enabled. YouTube displays its own thumbnail before playback. Local media and PDF players still open on click. The test covers sandbox and referrer attributes, closing, client-side navigation, the `embed.external` switch and pages without JavaScript.
- Provider addresses have unit tests. Live providers were not contacted, so playback and their frame policies are unverified.
- Formulas and Mermaid diagrams are regenerated only when the drawing has no saved picture. Their fonts differ from Obsidian's MathJax and Mermaid output.
- Not implemented: per-element note styling (`mdProps`), Markdown in Canvas text cards, Canvas edge labels and curves, provider thumbnails and gist frames.

### M3 interaction checks

`node rust/excalidraw-interaction-test.mjs SITE` drives the [launch fixture](../../../fixtures/excalidraw/content/Launch.excalidraw.md) and the other built drawings in Playwright Chromium on Linux.

- Dragging, typing, editing shortcuts, paste and drop leave the SVG unchanged. The viewer stores only the camera and sends no data. The comparison ignores camera, focus and accessibility attributes, and notes that site scripts decorate.
- Touch input uses synthetic touch points in an emulated phone. A swipe scrolls the page until a tap activates the drawing. Real devices remain untested.
- Repeated client-side visits keep the number of outside listeners, controls and players constant.
- Every address in every built drawing is decoded repeatedly and limited to web, mail and telephone schemes. Click, double click, middle click, Control click and the menu open no other application, and new tabs have no opener. Chromium reports attempted navigations through its debugging protocol, so the test does not need an installed handler.
- The suite detected an altered link, a missing touch activation rule and missing listener cleanup when each was introduced on purpose.

### M4 site integration checks

- Linux, Chromium via Playwright. A synthetic site under `/garden` exposed the drawing in Explorer, rendered local and global graph canvases, highlighted a search hit inside SVG text and displayed Indonesian zoom controls. The drawing text stayed visible with JavaScript disabled. Playwright served D3 7.9.2 and PixiJS locally at the configured URLs with browser integrity checks enabled. Standalone drawings intentionally omit graph and backlinks panels. Other browsers were outside this check.
- The customization suite checks alias redirects, canonical URLs, tags, folder listings, explicit social images, search content, sitemap, normalized collisions, matching and conflicting exports, Indonesian and English targets, Canvas edges and backlinks on linked notes. Pair equality compares live elements only.
- Eleven isolated cache scenarios compare the rebuilt output with a clean build at fixed time. They cover nested drawing withdrawal by draft, password, deletion, exclusion or unlisting, draft and password changes to notes, deleted PNG and PDF sources, and draft and password changes to the outer drawing. Encrypted HTML varies by salt. Tests scan for withdrawn text, check unlisted index and feed omissions, and check social card replacement or deletion for PNG and outer drawing changes. The cached SVG input includes resolved images. HTML notes and formulas are omitted from social cards.
- Both Rust crates passed formatting and tests (146 app tests and 31 plugin tests, one external Shiki corpus test ignored). The interaction, embed, viewer, render, font, offline and incremental cache suites passed. The comparison script passed all six existing reference scenes in both themes using saved upstream exports.

### M5 runtime and distribution checks

Linux x86-64, Ryzen 7 4700U, 8 logical CPUs, 7.1 GiB RAM, Chromium 160.0.8195.19, 1280 × 800. Run from the repository root. SITE is temporary and REF is a working copy of the paired M2 reference directory.

```sh
cargo build --manifest-path rust/app/Cargo.toml --release --locked
BIN=rust/app/target/release/glint
SITE=$(mktemp -d)
sh rust/excalidraw-offline-test.sh "$BIN"
node rust/excalidraw-live-test.mjs "$BIN"
node rust/excalidraw-bench.mjs "$BIN"
"$BIN" build --no-og -d fixtures/excalidraw/content -c fixtures/excalidraw/glint.config.yaml -o "$SITE"
for suite in viewer-test interaction-test embed-test test; do
  node "rust/excalidraw-$suite.mjs" "$SITE"
done
node rust/excalidraw-font-test.mjs "$BIN"
node rust/excalidraw-compare.mjs "$SITE" "$REF"
```

Two isolated builds with a copied release executable, empty PATH, separate fresh homes, fixed time and local fixtures produced byte-identical sites including WebP cards. Linux seccomp blocked socket creation and libc guards detected no DNS or Internet socket attempts. YouTube and Gist links survived. Browser tests with external requests blocked passed for local drawings, fonts and media. The site shell still references CDN KaTeX and graph libraries. Remote players and websites require connectivity after activation.

The release executable was 42,306,400 bytes. The shared postscript and CSS were 48,726 and 26,632 bytes. The 20 unique font files and four MIT/OFL notices totaled 254,040 bytes and matched the shipped sources. One viewer definition serves every embed. SVG markup still repeats per instance for independent cameras and no-script viewing. The reproducibility check covers site output from one binary.

Live reload propagated a note edit through a drawing to its embedding page and removed draft text. See M4 for clean versus incremental dependency checks. Viewer, touch, SPA, embed and font checks passed. All 12 paired light/dark comparisons passed the existing geometry and pixel tolerances.

| Rectangles | Build ms | Peak RSS KiB | HTML bytes | Load ms | Zoom ms | JS heap delta bytes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 100 | 34 | 22120 | 57621 | 103 | 27 | 1490136 |
| 1000 | 65 | 25896 | 443457 | 107 | 33 | 1234280 |
| 5000 | 127 | 45160 | 2167039 | 351 | 33 | 1856240 |
| 10000 | 252 | 69860 | 4324243 | 572 | 50 | 1838728 |
| 50100 | 971 | 237404 | 21675639 | 3222 | 218 | 1018564 |
| 50 × 100 inline | 161 | 42560 | 2178390 | 224 | 34 | 1170588 |

Single release runs without OG. Load and zoom use two animation frames after page load and a scripted zoom click. Heap delta compares a fresh home page with the home page 500 ms after SPA return, after forced GC. It excludes native memory and includes runtime warmup. Every rectangle was present. A 1200 px preload margin activated 3 of 50 viewers initially and the last on scroll. Keep the 100000 parser ceiling for compatibility. Prefer a 10000-element budget for latency-sensitive publishing on comparable hardware. The largest scene still incurred 218 ms zoom latency.

### M6 release evidence

Release remains open. The [fixture guide](../../../fixtures/excalidraw/README.md) lists commands, input sets and browser requirements.

1. **Fixtures.** The existing gallery, formats, resolution and custom font sets cover the M1–M5 checks alongside the Rust tests and on-demand M5 benchmark. The release fixture adds a draft dependency and truncated scene. The release script verified strict rejection, safe default output, no sentinel text, a public WebP card and both legacy formats.
2. **Workspace and compatibility.** From `rust/app`, `cargo fmt --all -- --check` and `cargo test --workspace --locked` passed with 146 tests and one ignored external Shiki corpus. The separate `rust/obsidian-plugin-excalidraw-rs` manifest passed formatting and 31 tests. The release script checked three plugin modes across site (5 routes), canvas-move (6), bases (20) and multilingual (18). The absent and disabled inventories matched. All modes preserved HTML/XML paths, parsed content indexes and build help. The script checked graph and search markup and CLI rejection of an unknown flag. The comparison baseline was the same executable with the plugin absent. The existing docs build emitted 330 files with zero broken links.
3. **Browsers.** Linux headless runs used the six pinned upstream M2 scenes in both themes. The comparison checked fixture and export hashes. Unmeasured scenes remain outside the fidelity claim. See the results below.
4. **Documentation.** The [English guide](../../content/features/excalidraw.md) covers activation, configuration, formats, interaction, fonts, offline behavior, security and limitations. Added troubleshooting, reference versions and redistribution notices. The [upstream audit](UPSTREAM.md) records source details.
5. **Review.** Reviewed 15 changed and new files. No credentials, personal identifiers or machine paths found in the additions. The browser gate remains open.

| Target | Visual comparison | Interaction and media |
| --- | --- | --- |
| Chromium 160, Chrome for Testing 160, Edge 159 | All 12 passed per browser | Render, embed, viewer and interaction suites passed. Touch input used DevTools emulation. |
| Firefox 162 | Images failed geometry and pixel limits in both themes | Render and embed suites passed. Zoom, fit, keyboard and inline controls passed at 1280 and 390 CSS pixels. Chromium clipboard and DevTools checks remain unverified. |
| Playwright WebKit 27.2 | Text and Images exceeded pixel limits in both themes | Zoom, fit, keyboard and inline controls passed at both widths. WebM playback timed out and the embed suite closed during its audio check. Full interaction coverage remains open. |
| Safari on macOS, iOS Safari, Android Chrome | Untested | No physical devices or native Safari sessions available. Narrow viewports and WebKit do not establish these results. |
