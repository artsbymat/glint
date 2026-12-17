---
title: Navigation & Reading
description: Enhance reading comfort with table of contents, breadcrumbs, note properties, reader mode, dark mode, popovers, and SPA routing.
publish: true
tags:
  - features
---

Glint includes built-in components focused on fast navigation and comfortable reading on both desktop and mobile screens.

## Page structure and context

- **`page-title`** — displays your site's `pageTitle` in the header and links back to the homepage.
- **`breadcrumbs`** — shows the current folder path above the article title so readers always know where they are.
- **`article-title`** — renders the main heading from the note's `title` frontmatter (or filename).
- **`content-meta`** — displays created/modified dates (via `created-modified-date`), estimated reading time, and optional word count.
- **`tag-list`** — displays the current page's tags below the metadata.
- **`table-of-contents`** — generates an interactive outline from the page's headings (`#`, `##`, `###`). Can be collapsed or toggled per note with `enableToc` / `collapseToc` in [[frontmatter|Frontmatter & Page Settings]].

## Note properties panel (`note-properties`)

When `note-properties` is enabled, Glint shows a clean Obsidian-style properties panel above the note body for custom frontmatter fields (supporting links, tags, dates, lists, booleans, and numbers).

Useful options in `glint.config.yaml`:

```yaml
plugins:
  note-properties:
    includeAll: true
    excludedProperties:
      - publish
      - draft
    hidePropertiesView: false
```

Readers or authors can also hide or collapse the panel on a single note via `quartz-properties: false` or `quartz-properties-collapse: true`.

## Recent notes (`recent-notes`)

Enable `recent-notes: true` (or configure `limit`, `title`, `showTags`, `hideTagPages`, `hideFolderPages`, and `linkToMore`) to display a list of your latest updated notes — ideal for blogs and digital gardens.

## Reading comfort and speed

- **`darkmode`** — one-click toggle between your theme's `lightMode` and `darkMode` palettes, remembering the visitor's preference.
- **`reader-mode`** — hides sidebars so readers can focus solely on the text.
- **Hover popovers (`enablePopovers`)** — hovering over an internal `[[wikilink]]` previews the target page in a floating card.
- **SPA navigation (`enableSPA`)** — transitions smoothly between pages without full browser reloads while keeping scroll and explorer state intact.
- **Link prefetching (`prefetch`)** — preloads linked pages automatically (`viewport`, `hover`, or `off`/`false` in `glint.config.yaml`) so clicks feel instant.
