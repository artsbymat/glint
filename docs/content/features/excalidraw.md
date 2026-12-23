---
title: Excalidraw viewer preview
description: Publish local drawings with a read-only SVG preview.
publish: true
tags:
  - features
---

Try the [[features/drawings/index|interactive gallery]] or open [[garden.excalidraw|From seed to bloom]] and choose **Present**.

![[garden.excalidraw|interactive|720x320|center]]

The experimental viewer builds local SVG previews directly in Glint. Enable it explicitly in `glint.config.yaml`.

```yaml
plugins:
  obsidian-plugin-excalidraw: true
```

To customize the viewer, replace the boolean with a mapping.

```yaml
plugins:
  obsidian-plugin-excalidraw:
    enabled: true
    interaction: true
    fullscreen: true
    presentation: true
    embed:
      external: true
      maxDepth: 8
    build:
      strict: false
      exportFallback: false
    limits:
      maxSourceBytes: 16777216
      maxDecodedBytes: 16777216
      maxElements: 100000
```

You can also put these settings under `options` alongside `enabled`. Use one form per plugin. An absent plugin or `enabled: false` leaves the legacy pipeline in place. Enabled configurations reject unknown keys, non-boolean switches, and invalid limits. The limits above are both defaults and ceilings. Each accepts a positive integer.

## How interaction settings combine

1. Site-wide `interaction: false` disables camera controls on standalone and embedded drawings. `fullscreen: false` removes the fullscreen control. These switches do not disable ordinary links.
2. An explicit `embed.interaction` boolean under the plugin forces all embedded previews to be interactive or static within the site-wide policy. Leave it unset to allow per-embed choices.
3. The author can use `|static` or `|interactive` on individual embeds.
4. When neither the site nor the embed specifies a preference, the drawing's optional `glint-excalidraw-interaction: false` frontmatter makes its embeds static. Otherwise embeds are interactive. This frontmatter key is specific to Glint.

## Custom drawing fonts

To use a local font, put a web font you have permission to publish in the content tree and add a `fonts` mapping. Directory discovery and explicit mappings are both optional.

```yaml
plugins:
  obsidian-plugin-excalidraw:
    enabled: true
    fonts:
      directory: faces
      families:
        "4": faces/Hand.woff2
        "org.example:Print": faces/Print.woff2
```

Glint matches a drawing’s saved `fontFamily` against the keys in `families`. Use the quoted key `"4"` for Obsidian’s legacy numeric local font. Provider names such as `org.example:Print` are exact lookup keys. They never trigger a network request to the provider.

Directory discovery uses the filename without its extension. For example, `faces/Hand.woff2` matches `Hand`. Matching is case sensitive and limited to direct children of the configured directory. If multiple files have the same stem, use an explicit mapping to select one. Explicit mappings take precedence.

Paths are relative to the content root. Glint uses only discovered, publication-eligible files and rejects hidden path components, traversal, absolute paths, URLs and symlinks. It never scans system fonts or private settings. Supported extensions are WOFF2, WOFF, TTF and OTF. Files must fit within 16 MiB. Glint checks the file header and leaves full font validation to the browser. Missing or invalid files produce a warning and a fallback. Strict builds fail on unavailable configured files.

Font files use the site's ordinary public asset paths. Glint emits a font rule only when a drawing uses the face, with a content-based version in the URL. Keep private fonts outside published content, even if no drawing references them.

## Drawing formats

Use a raw `.excalidraw` scene or a Markdown drawing with a JSON or compressed-json Drawing section. Glint recognizes the `.excalidraw.md` suffix and the `excalidraw-plugin` frontmatter key. Keep only one source per drawing path.

Both `# Drawing` and `## Drawing` headings are recognized. Older files can contain unfenced JSON, an unnamed code fence, or LZ-String base64 after a Drawing heading. A scene must have an elements array. Legacy scenes can omit the top-level type. Each element must have a string type. Glint does not run scripts from drawing files.

Embed the drawing in a note with `![[Flow.excalidraw]]`. Use `![[Flow.excalidraw|static]]` for a preview without controls. Open the dedicated page through the link below the embed. Click or tap an inline drawing before using the wheel or touch gestures, and press Escape to give the wheel back to the page. Drag the background to pan. Use the zoom buttons or the + and - keys. Press 0 to fit the drawing. Each embed has its own camera, which resets on reload. Standalone camera state lasts for the browser session. Hovering a link to a drawing shows a small preview without controls.

Separate embed modifiers with `|`, in any order.

| Modifier | Effect |
| --- | --- |
| `static`, `interactive` | Hide or show the controls |
| `400` or `600x400` | Width, or width and height, in pixels |
| `left`, `center`, `right` | Position of an embed with a width |
| `left-wrap`, `right-wrap` | Same, with text flowing around it |

Select text in a drawing to copy it. Right-click for a menu with **Copy text**, **Copy element link**, **Open link in new tab**, **Zoom to element**, **Fit drawing** and **Fullscreen**. Copying needs HTTPS or localhost. Hold Shift for the browser's own menu.

### Link to part of a drawing

`[[Flow.excalidraw#^a]]` opens the drawing at element a and outlines it briefly. Use `#^group=a` for its outermost group, and `#^frame=First` or `#^area=a` for the bounds of a frame or element. Names ignore case when only one element matches. The Back button returns to the earlier camera position.

### Presentations

A drawing with frames gets a **Present** button. Slides follow the order saved by the Obsidian Slideshow script, or frame names when there is none. Excluded slides are skipped. Without frames, Glint uses the first line that the script turned into a presentation. Presenter notes are not published. Build animations show their final state.

Use the arrow keys, Space, Page Up and Page Down to move between slides, End for the last slide and Home to center the current one. F toggles fullscreen. Escape or Backspace ends the presentation. Set `presentation: false` in the plugin options to remove the button.

## Local references and selections

Glint looks for a local reference beside its source first. Use `../images/Badge.png` for a relative path or `/images/Badge.png` to start at the vault root. A short name must be unique when there is no local match. Paths that escape the vault and ambiguous matches are rejected. An invalid Embedded Files reference suppresses the cached image for that ID.

## Content inside drawings

| Content | What readers see |
| --- | --- |
| Note, heading or block as an embed | The published note with callouts, tables, tasks, code, math, Mermaid and its own embeds |
| Note as an image | The same note, still and without links |
| `.base` file | The published table or cards |
| Drawing | A still image, or an embed with its own camera |
| Canvas | Markdown cards, groups, curved edges and embedded files |
| PDF page or `rect` crop | The page drawn at build time, with your marks on top. An embed also opens the PDF on click |
| Local video or audio | A card that loads the player on click |
| `https` website | A live page or player that loads when the interactive drawing opens |
| LaTeX formula, Mermaid image | The saved picture, or a new one made from the source |

Click a note or nested drawing to scroll or move it, or focus it with Tab and press Enter. Escape returns to the drawing around it. Text elements can include note text with `![[Note#Visible]]` or `![[Note#^focus]]`. Add `{40}` to wrap that text at 40 characters.

Drawings also work inside Canvas, both as cards and inside notes on cards. Canvas pages load website cards immediately. A Canvas inside an interactive drawing also loads eligible website cards when external embeds are enabled.

YouTube uses its cookie-free address and displays the video thumbnail in its player before playback. Vimeo uses its do-not-track setting. Google Drive, Figma, X, Reddit, Instagram, GIPHY, Val Town and Microsoft Forms use their embed pages. Some websites refuse to load in a frame. Use **Open in new tab** below the frame. Plain `http` pages and GitHub gists stay links. Set `embed.external: false` to keep every external card a link.

For local preview, open the `localhost` URL printed by Glint. YouTube may reject playback for some videos when the preview is opened through `127.0.0.1`.

Formulas need the KaTeX stylesheet that Glint loads from its CDN for math in notes. PDF pages have at most 4 million pixels and follow the attachment exclusion rules.

References inside embedded content follow the same rules. Repeating the same reference in separate elements is supported. Glint stops a branch when it revisits an ancestor or exceeds `embed.maxDepth` (default 8, range 1–32). Failed references normally produce a warning and a placeholder. Use `build.strict` to fail the build.

To select part of a published drawing, append a selector inside the embed.

| Example | Included content |
| --- | --- |
| `![[Flow.excalidraw#^a]]` | Element with ID a |
| `![[Flow.excalidraw#^group=a]]` | Outermost group containing a |
| `![[Flow.excalidraw#frame=First]]` | Direct members of the named frame |
| `![[Flow.excalidraw#^area=a]]` | Elements inside the axis-aligned bounds of a |

Glint selects elements before expanding their dependencies. A missing or ambiguous selector never falls back to the whole drawing. Use `#^clippedframe=First` to crop direct members to the frame. The SVG still contains the selected members’ complete content, including parts outside the visible crop.

## Offline operation and limitations

The executable includes the SVG generator and controls. A local drawing needs no external renderer, browser process or package manager during build. Without JavaScript the SVG remains visible. External links still require a network connection.

The SVG keeps shapes and labels sharp as you zoom. It uses saved arrow waypoints, pressure samples, image crop and flip settings, and frame membership. For unrotated arrows with modern fixed-point bindings, Glint projects endpoints onto visible targets. It places arrow labels at the middle waypoint or segment unless the drawing specifies a position along the path. Legacy bindings and missing targets retain their saved endpoints. A small arrow marks a resolved link. Website cards contact the destination only after a click.

On interactive pages and in fullscreen, choose **Auto**, **Light**, **Dark** or **Original**. Auto uses the Boolean `excalidraw-export-dark` setting, then the saved drawing theme, then the site theme. Original uses the drawing’s explicit choice and otherwise displays the saved colors. Set `excalidraw-export-transparent: true` for a transparent background. Dark mode adjusts vector colors and paper. It respects the drawing’s SVG and bitmap inversion flags. Ordinary photos keep their colors by default.

Glint bundles Excalifont, Virgil, Nunito, Lilita One, Comic Shanns and Assistant. Unmapped families use browser fallbacks. Glint warns when a requested family is unavailable in the bundle. A supplied font name cannot initiate a remote download. The viewer preserves saved line breaks and fits overflowing text to the saved width after fonts load. Rough strokes, fills, ink and arrowheads follow the paths of Obsidian Excalidraw 2.30.1. Very dense fills use a repeating pattern, and sticky note dates use UTC. Text can differ slightly where a fallback font is used. Unsupported elements show a dashed placeholder.

The source size includes frontmatter. The decoded size applies to UTF-8 JSON. Compressed input also has a fixed dictionary ceiling of one million entries. The element count includes deleted elements. These limits apply to drawing inputs. When a Markdown file exceeds the source limit, Glint checks a bounded prefix for drawing frontmatter before allowing a larger ordinary note.

Malformed scenes normally produce a warning and a placeholder. To show a static export on failure, set `build.exportFallback: true`. For a public `Map.excalidraw.md` or `Map.excalidraw`, Glint checks the same directory for `Map.excalidraw.svg` and then `Map.excalidraw.png`. It rebuilds a supported SVG or decodes and rebuilds the PNG. This option has no effect on failed partial selections. The export has no camera or drawing links. Review the export for outdated or private content before enabling this option.

Oversized sources and sources that cannot be safely classified are skipped before publication. Set `build.strict: true` to fail instead. Diagnostics identify the relative path and condition without printing scene contents. JSON locations refer to the extracted scene. Conflicting paths and invalid plugin settings fail regardless of strict mode.

## What reaches the viewer

Glint builds SVG from supported drawing fields. It omits deleted, hidden and zero-opacity elements before resolving their dependencies. Editor history, device details, custom HTML and the source scene are excluded. Element IDs used by deep links accept up to 64 ASCII letters, digits, underscores or hyphens. Text is escaped for display. Labels containing `<` are omitted from search snippets.

Inline PNG, JPEG, GIF and WebP data must decode as the declared format. Glint builds a still PNG from the decoded pixels, dropping container metadata and trailing bytes. Images are limited to 8,192 pixels per side and 8,388,608 pixels total. Decoded image bytes share the traversal budget. Invalid images get placeholders.

For GIF and WebP images, Glint also rebuilds supported animations as lossless animated PNGs. The same process applies to local GIF and WebP attachments. Glint falls back to the still frame if the animation exceeds 128 frames, the 32 MiB frame budget or the available traversal budget. Static embeds and pages without JavaScript use the still image. Interactive viewers show the still image while reduced motion is enabled or the drawing is offscreen. Playback restarts when the animation becomes visible again.

For local MP4 and WebM attachments, select **Play video** to load the player. Video playback requires a supported browser codec. Static previews link to the local file. Local MP3, Ogg and WAV files work the same way with **Play audio**.

Glint accepts a static subset of local SVG attachments and base64 SVG data. The preview rebuilds groups, paths, basic shapes and plain text. It drops metadata and rejects scripts, event handlers, stylesheets, external references, animation, embedded images and unsupported attributes. Complex SVG exports can therefore fall back to a PNG or a placeholder.

Ordinary published attachment files still use Glint’s separate asset pipeline. Review those files and their metadata before publishing.

External HTTP(S) links without embedded credentials are ordinary navigation links. The viewer skips remote drawing images and vault scripts. When external embeds are enabled, an interactive drawing contacts the providers as soon as it opens. Each website frame is sandboxed and receives no referrer, except that YouTube receives the site address because it requires one. The site’s own analytics and other plugins have separate network policies.

## Publication

Review generated output before deployment. Treat every visible part of a published drawing as public, including inline images. A selection leaves the full published page accessible. It cannot grant access to an unpublished source. The resolver excludes unlisted and password-protected notes. Inline images without a traceable source inherit the drawing’s visibility. Keep private drawings and attachments outside the published source tree until publication checks for all dependency types are complete. Links such as `obsidian://open?file=Note` and `obsidian://advanced-uri?filepath=Note.md` go to the published page. An address that carries a command or other action, or that has no published page, loses its link. The viewer never starts Obsidian.

Notes inside drawings follow the same rules. Glint removes addresses other than `http`, `https`, `mailto` and `tel`, along with scripts, event handlers and forms, and replaces frames with a link. The note's own page keeps your site's normal rules.

Disabling the plugin restores Glint's existing behavior, which can copy raw drawing assets and process drawing Markdown as ordinary notes. Remove such sources from published content before disabling the plugin.

## Site navigation and previews

Link to a drawing with `[[Plans/Map.excalidraw]]`. The default title is **Map**. Set `title`, `aliases` and `tags` in the Markdown frontmatter to control how readers find it. When a raw export and its Markdown drawing share a route, Glint compares their non-deleted elements. Matching elements keep the Markdown page. A conflict stops the build and names both files.

On multilingual sites, an ambiguous short link prefers a file in the drawing's language. Use a full vault path to choose a specific target. Drawing links contribute to the graph and to backlinks on linked notes. Standalone drawings leave the graph and backlinks panels out of the viewer.

Search can highlight text inside the drawing. The initial SVG remains visible without JavaScript. Interactive controls require JavaScript.

Set `socialImage` to choose a sharing image. With Open Graph generation enabled, Glint otherwise renders the drawing from its published SVG. Embedded HTML notes and formulas are omitted. Encrypted pages and drawings with an SVG larger than 2 MiB use the standard card. After changing visibility, deploy the rebuilt site with deleted files removed from the destination. An unlisted page remains accessible by direct URL.

## Large pages and offline viewing

Standalone controls start immediately. Inline controls start within 1,200 pixels of the viewport or on focus or pointer input. The SVG is already in the page, so repeated embeds still increase HTML size. For large galleries, link to the full drawing or embed a selection.

For latency-sensitive sites, try `limits.maxElements: 10000` under the plugin settings shown above. This caps accepted input. Split larger drawings before enabling it. The default remains 100,000.

Serve the generated directory locally to view published drawings and bundled fonts without internet access. Remote players, external sites and CDN-backed features such as the site graph may be unavailable offline.

## Troubleshooting

| Symptom | What to check |
| --- | --- |
| A drawing opens as an ordinary note | Enable the plugin and check the suffix or the `excalidraw-plugin` field. Rebuild the site. |
| A placeholder replaces the drawing | Read the build warning for the source path. Restore a valid Drawing section or export the scene again. Use strict mode in CI to catch a broken export. |
| A note or image is missing | Check the vault path, letter case, access settings and nesting depth. Use a full path when short names collide. Keep restricted sources private. |
| Controls are missing | Scroll the embed into view, enable JavaScript and check the site interaction policy and the embed's `static` modifier. Popovers show a static preview. |
| Text or images look different | Check the font mapping and the browser's local font requests. Compare a full drawing with its original at the same zoom and theme. Browser rasterization can differ. |
| A deployed page still shows removed content | Compare with a clean output directory, remove obsolete deployed files and invalidate cached copies at the host. |

## Versions and licenses

The compatibility reference is Obsidian Excalidraw **2.30.1** at commit `7c01bb52191e39651db34dbb170dd01a3f8c8b33`, with `@zsviczian/excalidraw` **0.18.155**. Glint builds its own SVG and read-only viewer. The source tree records the pins in `docs/plans/obsidian-plugin-excalidraw/upstream.lock.json` and the adoption details in `UPSTREAM.md` beside it.

Keep the notices published in `static/excalidraw/` with redistributed assets. They include `Excalidraw-MIT.txt`, `ComicShanns-MIT.txt`, `Excalifont-OFL.txt` and `DrawingFonts-OFL.txt`. The last two cover fonts under the SIL Open Font License. Review the license separately for each custom font and attachment you add.
