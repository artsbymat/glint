---
title: Navigation & Reading
description: Table of contents, breadcrumbs, note properties, reader mode, dark mode, popovers, and SPA routing.
publish: true
tags:
  - features
---

## Page structure and context

- `page-title` displays `pageTitle` and links to the homepage.
- `breadcrumbs` shows the current folder path above the article title.
- `article-title` uses the note's `title` field or filename as the main heading.
- `content-meta` shows dates from `created-modified-date`, estimated reading time, and an optional word count.
- `tag-list` shows the current page's tags below the metadata.
- `table-of-contents` builds an outline from the page's headings. Set `enableToc` or `collapseToc` in [[frontmatter|frontmatter]] to hide or collapse it on a note.

Folder and tag pages can also show an outline alongside their note listings. See the examples and setup in [[whats-new#Tables of contents on folder and tag pages|What's New]].

## Note properties panel (`note-properties`)

`note-properties` shows frontmatter fields above the note. By default it lists `description`, `tags`, and `aliases`.

To show every field, set `includeAll` in `glint.config.yaml`:

```yaml
plugins:
  note-properties:
    includeAll: true
    excludedProperties:
      - publish
      - permalink
```

| Option | Default | What it does |
| :----- | :------ | :----------- |
| `includeAll` | `false` | Shows every field in the note, after the ones in `includedProperties`. |
| `includedProperties` | `[description, tags, aliases]` | Fields to show, in this order. |
| `excludedProperties` | `[]` | Fields to hide. This wins over the other two options. |
| `hidePropertiesView` | `false` | Hides the panel on every note unless the note sets `quartz-properties: true`. |

Dates, numbers, checkboxes, lists, web addresses, and `[[wikilinks]]` are formatted by type. The panel never shows `password` or the `passwordField` set for `encrypted-pages`. A protected page lists only its tags and aliases.

Authors can also hide or collapse the panel on a single note via `quartz-properties: false` or `quartz-properties-collapse: true`.

## Recent notes (`recent-notes`)

Enable `recent-notes: true` to list recently updated notes. Options include `limit`, `title`, `showTags`, `hideTagPages`, `hideFolderPages`, and `linkToMore`.

## Reading comfort and speed

- **`darkmode`**. Switches between the theme's `lightMode` and `darkMode` palettes and saves the visitor's preference.
- **`reader-mode`**. Hides sidebars so readers can focus solely on the text.
- **Hover popovers (`enablePopovers`)**. Hovering over an internal `[[wikilink]]` previews the target page in a floating card. On Bases cards and galleries, hold Ctrl or Cmd while hovering. Hover over a link inside the preview to open another card while keeping the parent preview open. Moving the pointer away from the previews closes them.
- **SPA navigation (`enableSPA`)**. Navigates without a full page reload and preserves scroll and Explorer state.
- **Link prefetching (`prefetch`)**. Use `viewport` to preload visible links or `hover` to preload on hover. Use `off` or `false` to disable prefetching.
