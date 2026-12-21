---
title: Excalidraw viewer preview
description: Publish local drawings with a read-only SVG preview.
publish: true
tags:
  - features
---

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
    embed:
      maxDepth: 8
    build:
      strict: false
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

## Drawing formats

Use a raw `.excalidraw` scene or a Markdown drawing with a JSON or compressed-json Drawing section. Glint recognizes the `.excalidraw.md` suffix and the `excalidraw-plugin` frontmatter key. Keep only one source per drawing path.

Both `# Drawing` and `## Drawing` headings are recognized. Older files can contain unfenced JSON, an unnamed code fence, or LZ-String base64 after a Drawing heading. A scene must have an elements array. Legacy scenes can omit the top-level type. Each element must have a string type. Glint does not run scripts from drawing files.

Embed the drawing in a note with `![[Flow.excalidraw]]`. Use `![[Flow.excalidraw|static]]` for a preview without controls. Open the dedicated page through the link below the embed. Focus an inline drawing before using the wheel. Drag the background to pan. Use the zoom buttons or the + and - keys. Press 0 to fit the drawing. Standalone camera state lasts for the browser session.

## Local references and selections

Glint looks for a local reference beside its source first. Use `../images/Badge.png` for a relative path or `/images/Badge.png` to start at the vault root. A short name must be unique when there is no local match. Paths that escape the vault and ambiguous matches are rejected. An invalid Embedded Files reference suppresses the cached image for that ID.

A drawing can include a note heading or block with `![[Note#Visible]]` or `![[Note#^focus]]`. The preview uses plain text. Nested drawings and Canvas file and text nodes use static previews. Repeating the same reference in separate elements is supported. Glint stops a branch when it revisits an ancestor or exceeds `embed.maxDepth` (default 8, range 1–32). Failed references normally produce a warning and a placeholder. Use `build.strict` to fail the build.

To select part of a published drawing, append a selector inside the embed.

| Example | Included content |
| --- | --- |
| `![[Flow.excalidraw#^a]]` | Element with ID a |
| `![[Flow.excalidraw#^group=a]]` | Outermost group containing a |
| `![[Flow.excalidraw#frame=First]]` | Direct members of the named frame |
| `![[Flow.excalidraw#^area=a]]` | Elements inside the axis-aligned bounds of a |

Glint selects elements before expanding their dependencies. A missing or ambiguous selector never falls back to the whole drawing. The clippedframe selector currently uses frame membership without pixel clipping.

## Offline operation and limitations

The executable includes the SVG generator and controls. A local drawing needs no external renderer, browser process or package manager during build. Without JavaScript the SVG remains visible. External links still require a network connection.

This preview approximates common shapes, lines, strokes, text and raster images. It bundles Excalifont for default handwriting and as a substitute for Virgil. Other families use browser fallbacks. Linked website embeds appear as clickable cards without loading the remote page. Custom drawing fonts, exact rough strokes, theme conversion, presentations, exact clipping, live embedded notes and interactive media are unfinished. Unsupported elements may appear as dashed boxes. Follow a direct page link or reload if controls are missing after client-side navigation.

The source size includes frontmatter. The decoded size applies to UTF-8 JSON. Compressed input also has a fixed dictionary ceiling of one million entries. The element count includes deleted elements. These limits apply to drawing inputs. When a Markdown file exceeds the source limit, Glint checks a bounded prefix for drawing frontmatter before allowing a larger ordinary note.

Malformed scenes normally produce a warning and a placeholder. Oversized sources and sources that cannot be safely classified are skipped before publication. Set `build.strict: true` to fail instead. Diagnostics identify the relative path and condition without printing scene contents. JSON locations refer to the extracted scene. Conflicting paths and invalid plugin settings fail regardless of strict mode.

## What reaches the viewer

Glint builds SVG from supported drawing fields. It omits deleted, hidden and zero-opacity elements before resolving their dependencies. Editor history, device details, custom HTML and the source scene are excluded. Element IDs used by deep links accept up to 64 ASCII letters, digits, underscores or hyphens. Text is escaped for display. Labels containing `<` are omitted from search snippets.

Inline PNG, JPEG, GIF and WebP data must decode as the declared format. Glint rebuilds a static PNG from the decoded pixels, dropping container metadata, trailing bytes and animation after the first frame. Images are limited to 8,192 pixels per side and 8,388,608 pixels total. Decoded image bytes share the traversal budget. Invalid images and inline SVG get placeholders. Ordinary published attachment files still use Glint’s separate asset pipeline. Review those files and their metadata before publishing.

External HTTP(S) links without embedded credentials are ordinary navigation links. The viewer does not fetch remote images, run vault scripts or create third-party frames. A website card requires following its link. The site’s own analytics and other plugins have separate network policies.

## Publication

Review generated output before deployment. Treat every visible part of a published drawing as public, including inline images. A selection leaves the full published page accessible. It cannot grant access to an unpublished source. The resolver excludes unlisted and password-protected notes. Inline images without a traceable source inherit the drawing’s visibility. Keep private drawings and attachments outside the published source tree until publication checks for all dependency types are complete. The viewer resolves supported Obsidian open links internally and does not invoke the app.

Disabling the plugin restores Glint's existing behavior, which can copy raw drawing assets and process drawing Markdown as ordinary notes. Remove such sources from published content before disabling the plugin.
