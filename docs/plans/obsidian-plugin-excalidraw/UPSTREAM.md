# Excalidraw compatibility baseline

[upstream.lock.json](upstream.lock.json) pins the comparison inputs for this viewer. These are development references. Glint's executable uses its own Rust SVG projection and browser controls. It reads neither this lock nor the reference checkouts at build time.

## Reproducing the reference

1. Check out [Obsidian Excalidraw 2.30.1](https://github.com/zsviczian/obsidian-excalidraw-plugin/tree/7c01bb52191e39651db34dbb170dd01a3f8c8b33) and [Quartz community 1.2.3](https://github.com/quartz-community/obsidian-plugin-excalidraw/tree/75419fb49a1cdc0525c9e23835ccf7fee56dea9f) at the locked commits outside the repository. Verify each HEAD. Use the Obsidian manifest for the plugin version. Its npm project version is 2.2.5.
2. Match the plugin dependency and package-lock entry for node_modules/@zsviczian/excalidraw to the locked renderer 0.18.155. Verify the registry archive before unpacking. The base64 output from the following command must equal the integrity value after removing its sha512- prefix. This check passed for the inspected archive.

   ```sh
   openssl dgst -sha512 -binary zsviczian-excalidraw-0.18.155.tgz | openssl base64 -A
   ```

3. Use the installed Obsidian plugin for expected output. The local stock @excalidraw/excalidraw 0.18.0 checkout and Quartz viewer are separate implementations. For the light comparison call `ExcalidrawAutomate.createSVG("Map.excalidraw.md", false, undefined, undefined, "light", 16)` in the synthetic fixture vault. See [measured differences](#baseline-and-renderer). Recheck version, archive, fonts, license files and visual baselines together on updates.

## Parser and viewer comparison

| Concern | Obsidian reference | Quartz | Glint preview |
| --- | --- | --- | --- |
| Recognition | Legacy .excalidraw JSON and Markdown drawing metadata. TextMode.ts recognizes parsed and locked markers. | Dispatches on .excalidraw and .excalidraw.md suffixes. Requires scene type excalidraw. | Also recognizes the excalidraw-plugin key on other Markdown names. Requires an elements array but currently accepts missing type. |
| Scene extraction | src/shared/excalidrawMarkdownParsing.ts matches level 1 or 2 Drawing sections, JSON and compressed-json fences and legacy fallbacks. | src/parser.ts searches %% blocks, decodes LZ-String base64, accepts JSON, unnamed fences and raw objects. | Reads direct scenes and exact level 1 or 2 Drawing sections. Synthetic fixtures cover locked Markdown with unfenced JSON and parsed Markdown with wrapped LZ-String data. Unnamed fences and unfenced compressed sections have unit coverage. |
| Text and metadata | Text Elements and block IDs, links and transclusions can affect displayed values. | Renders scene text with a fixed 1.25 line-height factor. | Uses scene text and lineHeight. Does not synchronize edited Markdown text or resolve transcluded text. |
| Images | Embedded Files maps IDs to references alongside scene files. Preserve upstream representation and resolution context. | Parser accepts lowercase hex IDs and wikilinks. src/pageType.ts uses basename lookup. Inline data URLs take priority. | Restricts inline image types and resolves local raster references from discovered files. Missing or ambiguous suffix matches fall back to placeholders. |
| Shapes and text | The plugin uses its fork, saved seeds, bindings and font metrics. | src/renderer.ts uses roughjs, perfect-freehand, SVG text and a remote Virgil font URL. | Rust emits primitive shapes, straight polylines, simple arrow tips and SVG text with locally bundled Excalifont. No remote font dependency. |
| Interaction | Original drawing and partial preview behavior define compatibility. Editing is outside Glint scope. | src/components/scripts/excalidraw.inline.ts handles camera controls. HTML overlays support notes and frames. | Camera controls and safe link projection are implemented. Interactive embedded content, exact frames and presentation playback remain open. |

## Authoring syntax and metadata

The reference contract comes from the pinned plugin README, src/constants/constants.ts, src/shared/TextMode.ts and src/shared/excalidrawMarkdownParsing.ts. These examples distinguish the target syntax from the subset currently available in [Glint](../../content/2%20Write/Draw%20a%20Route%20with%20Excalidraw.md).

- Whole drawings use `![[Plan.excalidraw]]`. Size and alignment examples include `|600`, `|600x400`, `|300|left` and `|right-wrap`. Glint handles simple numeric dimensions. Quartz's static and interactive modifiers are viewer extensions.
- Text references use `#^elementID` or a heading. Image selectors include `#^group=elementID`, `#^area=elementID,padding=120`, `#area=Section heading`, `#^frame=frameID` and `#^clippedframe=frameID`. Area padding also affects selection. Treating every bare ID as a graphical crop would change upstream behavior. Glint's page focus does not implement partial export.
- Drawing text can reference `[[Note|Alias]]`, `![[Note#Section]]` or `![[Note#^blockID]]{40}`. These are distinct from a scrollable embeddable or a raster attachment.
- Inventory viewer-relevant frontmatter including excalidraw-plugin, excalidraw-export-dark, excalidraw-export-transparent, excalidraw-export-padding, excalidraw-export-svgpadding, excalidraw-export-internal-links, excalidraw-embeddable-theme, excalidraw-font, excalidraw-font-color, excalidraw-custom-fonts, excalidraw-link-brackets and excalidraw-link-prefix. Current Glint detection does not imply support for these overrides. Never execute excalidraw-onload-script. Keep Glint publication rules authoritative.

## License and notice inventory

| Source | Evidence at the pin | Distribution checklist |
| --- | --- | --- |
| Obsidian plugin | Root LICENSE contains GNU AGPL version 3. Its package.json declares MIT. | Treat the discrepancy as unresolved. Keep the plugin reference-only. Before adopting source, clarify applicable terms, retain copyright and license notices, and review modification notices, corresponding source and network-use requirements. |
| Renderer archive | package/LICENSE contains MIT, copyright (c) 2020 Excalidraw. | If adopting code, carry the complete copyright, permission and warranty text. Audit included dependencies separately. |
| Quartz community plugin | LICENSE contains MIT, copyright (c) 2026 Quartz Community. | Preserve the full MIT notice with any adopted portions. Check roughjs, perfect-freehand, LZ-String and other shipped dependencies independently. |
| Fonts | Renderer dist/prod/fonts includes Assistant, Cascadia, ComicShanns, Excalifont, Liberation, Lilita, Nunito, Virgil and Xiaolai. | Before bundling each face or subset, verify its source, redistribution and modification terms and include its specific license and attribution. A package-level license alone is insufficient evidence. |

### Excalifont adoption

The original preview adopted seven unmodified WOFF2 subsets from dist/prod/fonts/Excalifont in the pinned renderer archive. They matched the files in [Excalidraw's font directory](https://github.com/excalidraw/excalidraw/tree/9743fa54f920249a594305c9306e8204b6dbeaf7/packages/excalidraw/fonts/Excalifont) byte for byte. Its index.ts records copyright (c) 2024 by Excalidraw, the Excalifont trademark and SIL Open Font License 1.1. The [notice](../../../rust/app/src/units/drawing_fonts/Excalifont-OFL.txt) travels with the font files in the executable and in static/excalidraw on enabled builds. The CSS ranges come from fc-query charset data for each subset. Existing baseline notices remain unchanged. No plugin or Quartz code was adopted.

### M2 font and geometry sources

The SHA-512 of the cached 0.18.155 renderer tarball matched the integrity field in [upstream.lock.json](upstream.lock.json). The additional WOFF2 files are unmodified regular faces from its `dist/prod/fonts` directory. The embedded name tables identify Virgil, Nunito, Lilita One and Assistant with the SIL Open Font License. Their [notices](../../../rust/app/src/units/drawing_fonts/DrawingFonts-OFL.txt) preserve the original attribution. Comic Shanns carries its [MIT notice](../../../rust/app/src/units/drawing_fonts/ComicShanns-MIT.txt) in the copyright record. The executable emits these notices with the fonts. The CSS uses private family names and Unicode ranges from `fc-query --format=%{charset}`.

Cascadia and Liberation Sans remain browser fallbacks because their embedded terms require further review. Xiaolai is outside this bundle. Local mappings use the fork’s saved numeric ID 4 and provider-qualified strings as lookup keys. No provider code runs and no remote fonts are fetched by the viewer.

The Rust renderer uses the published metrics in `common/src/font-metadata.ts`, the marker dimensions from `element/src/bounds.ts` and stroke factors from `element/src/shape.ts` in the pinned package's development source maps. The [renderer notice](../../../rust/app/src/units/drawing_fonts/Excalidraw-MIT.txt) accompanies the bundle. The notice also names the authors of the adapted rough.js, hachure-fill, points-on-curve, points-on-path and perfect-freehand code.

### Paired visual exports

Use the Obsidian CLI with the synthetic `fixtures/excalidraw` vault open as `excalidraw` and the pinned plugin enabled. Run at the repository root with Playwright Chromium available. The CLI is used only for development exports. Keep the work directory outside the checkout.

```sh
work=$(mktemp -d)
cargo build --offline --locked --manifest-path rust/app/Cargo.toml
rust/app/target/debug/glint build --no-og -d fixtures/excalidraw/content -c fixtures/excalidraw/glint.config.yaml -o "$work/site"
node rust/excalidraw-compare.mjs "$work/site" "$work/comparison" --export
```

The harness checks the exact vault path and plugin version before calling `ExcalidrawAutomate.createSVG` on the six fixtures. It records the [version pins](upstream.lock.json) and SHA-256 hashes of the fixtures and twelve exports in `reference.json`. Remove `--export` to reuse those files with a new build. A missing or changed input requires fresh exports. Each PNG shows, from left to right, the plugin output, the Glint page, their maximum channel difference in red and the same difference with identical font files. The harness writes `results.json` and checks viewport sizes, painted paths, text origins, image boxes and pixel tolerances. See the [inspection notes](#paired-comparisons).

The `sketch` module in the Rust port follows `sloppy/src`, `math/src`, `element/src/shape.ts`, `element/src/bounds.ts`, `element/src/stickyNote.ts` and `laser-pointer/src/state.ts` from the pinned renderer, and `perfect-freehand` 1.2.0. It draws random numbers in the same order because later coordinates depend on earlier draws. The existing Excalidraw MIT notice accompanies the distribution. Solid shape and text colors use the two rounding stages in `common/src/colors.ts`. The renderer derives the base direction once per label with unicode-bidi 0.3.18.

The Rust tests keep path prefixes from the Visual, marker and Sketch exports as expected values. The full paths are compared by the harness.

Opening the fixture vault in Obsidian can resave drawings in compressed form and drop deliberate test data such as deleted elements. Restore the fixtures with Git before running the tests.

## Embedded content

PDF page, crop and rotation values follow `pdfToDataURL` in `src/shared/EmbeddedFileLoader.ts` of the pinned plugin. Formula entries follow `src/shared/ExcalidrawData.ts`. Provider links follow `getEmbedLink` in `element/src/embeddable.ts` of the pinned renderer, with different player addresses where a provider offers one without cookies. These files served as references and no source was copied.

PDF pages are drawn by [hayro](https://github.com/LaurenzV/hayro) 0.10, used under its MIT license. Its fonts from PDFium and its CC0 color profiles are compiled into the executable. The notices are in `rust/app/baseline/licenses/`.

## Baseline and renderer

- The installed 2.30.1 plugin exported the synthetic Map through ExcalidrawAutomate.createSVG with light theme and 16 units padding. Chromium rasterized the export and the Glint SVG at 202 × 162 on white. Exact RGB differed on 2,017 of 32,724 pixels (6.16%). The diamond lacks upstream rough paths and text uses browser metrics. This comparison only covers one scene. There is no approved tolerance or dark baseline.

## Paired comparisons

The installed Obsidian Excalidraw plugin 2.30.1 exported six scenes in light and dark mode with 16 units of padding, backgrounds enabled and inline fonts. See [reproduction steps](#paired-visual-exports). Linux Chromium 160.0.8195.19 used a 1600 × 1100 viewport, 100% zoom and a device pixel ratio of 2. The harness screenshots the drawing in the built Glint page with the site styles active and the export in a page without Glint styles. Both sit at the same origin at their natural size. Repeated reference screenshots are identical, so every RGB difference counts. Results of 24 December 2026:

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
