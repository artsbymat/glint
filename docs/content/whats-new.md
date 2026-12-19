---
title: What's New
description: Recent Glint changes and live examples from the documentation.
publish: true
---

## Optional WebP image optimization

Enable `configuration.assets.webp` to serve smaller WebP versions of JPEG and PNG images in Markdown and Obsidian embeds. Glint keeps the original files available at their published URLs. Encoding can substantially increase build time on sites with many or large images. See [[configuration#WebP image optimization|WebP image optimization]] for configuration and format details.

## Layout and Search at breakpoint widths

At 800 pixels, Glint uses the mobile layout. At 1200 pixels, the page and Search dialog still use the tablet layout. The desktop layout starts above 1200 pixels.

## SPA navigation preserves external head elements

Elements that a browser extension or script adds to the page head after the SPA router starts stay in place during navigation. Glint still updates page metadata such as the title and canonical link.

## Nested link previews

Hover over [[navigation-and-reading|Navigation & Reading]], then hover over the **frontmatter** link inside its preview. The second preview opens while the first stays visible. Move back to the first preview to close the second, or move away from both to close the entire chain.

The same `enablePopovers` setting controls both levels. Plugins can listen for the `popover` event on `document` and use `event.detail.element` to initialize content when a preview is added.

## Tables of contents on folder and tag pages

Glint now shows the headings from a folder or tag's introductory note in the right sidebar. Click a heading to jump to that section. The page still lists the notes in the folder or under the tag.

- Open the [Site Features folder](./features/index.md) to see an outline built from `features/index.md`.
- Open the [[tags/features|Features tag]] to see an outline built from `tags/features.md`.

### Set up an introductory note

For a folder, create an `index.md` inside the folder, such as `guides/index.md`. For a tag, create a note under `tags/` with the same name as the tag, such as `tags/guides.md` for notes tagged `guides`. Add headings such as `## Getting started` and `## Examples` to the introductory note.

Glint's default layout shows the outline when the table of contents plugin is enabled and the introductory note has eligible headings. A generated listing without an introductory note has no outline.

### Update an existing layout

If your configuration has `positions: { right: [] }` under `layout.byPageType.folder` or `layout.byPageType.tag`, remove the `right: []` override to show the outline. Keep `graph` and `backlinks` in the page type's `exclude` list if your configuration mirrors the default layout.
