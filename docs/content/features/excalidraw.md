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
    build:
      strict: false
```

Use a raw `.excalidraw` scene or a Markdown drawing with a JSON or compressed-json Drawing section. Glint recognizes the `.excalidraw.md` suffix and the `excalidraw-plugin` frontmatter key. Keep only one source per drawing path.

Embed the drawing in a note with `![[Flow.excalidraw]]`. Use `![[Flow.excalidraw|static]]` for a preview without controls. Open the dedicated page through the link below the embed. Focus an inline drawing before using the wheel. Drag the background to pan. Use the zoom buttons or the + and - keys. Press 0 to fit the drawing. Standalone camera state lasts for the browser session.

## Offline operation and limitations

The executable includes the SVG generator and controls. A local drawing needs no external renderer, browser process or package manager during build. Without JavaScript the SVG remains visible. External links still require a network connection.

This preview approximates common shapes, lines, strokes, text and raster images. It bundles Excalifont for default handwriting and as a substitute for Virgil. Other families use browser fallbacks. Linked website embeds appear as clickable cards without loading the remote page. Custom drawing fonts, exact rough strokes, theme conversion, presentations, partial selections, live embedded notes, nested drawings and interactive media are unfinished. Unsupported elements may appear as dashed boxes. Follow a direct page link or reload if controls are missing after client-side navigation.

Malformed scene data normally produces a warning and placeholder. Enable strict mode to fail on scene parsing or rendering errors. Conflicting paths and oversized drawing files can stop a build regardless of strict mode.

## Publication

Review generated output before deployment. Treat every visible part of a published drawing as public, including inline images. Partial references do not restrict access. Keep private drawings and attachments outside the published source tree until publication checks for all dependency types are complete. The viewer resolves supported Obsidian open links internally and does not invoke the app.

Disabling the plugin restores Glint's existing behavior, which can copy raw drawing assets and process drawing Markdown as ordinary notes. Remove such sources from published content before disabling the plugin.
