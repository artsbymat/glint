---
title: Layout & Components
description: Move components between sidebars, group toolbar buttons, and tailor layouts for content, folder, tag, canvas, and bases pages.
publish: true
tags:
  - customize
  - layout
---

Every UI piece in Glint — from `search` and `explorer` to `table-of-contents`, `backlinks`, and `footer` — can be positioned, ordered, grouped, or hidden for specific page types.

## Component positions

Each UI plugin's `layout` block places it in one of five regions on the page:

- `left` — left sidebar
- `right` — right sidebar
- `beforeBody` — above the main article content (e.g. `breadcrumbs`, `article-title`, `content-meta`, `note-properties`)
- `afterBody` — below the main article content (e.g. `recent-notes`, `comments`)
- `footer` — bottom of the page

Inside any region, components sort by `priority` (lower numbers appear first), and you can restrict visibility with `display`:

- `all` _(default)_
- `desktop-only`
- `mobile-only`

```yaml
plugins:
  explorer:
    layout:
      position: left
      priority: 30
      display: all
  spacer:
    layout:
      position: left
      priority: 25
      display: desktop-only
```

## Layout groups (`layout.groups`)

Use `layout.groups` to combine multiple small controls (like `search`, `darkmode`, and `reader-mode`) into a shared flex row or toolbar:

```yaml
layout:
  groups:
    toolbar:
      priority: 20
      direction: row
      gap: 0.5rem
```

Then assign plugins to that group in their `layout` config (`group: toolbar`).

## Per-page-type overrides (`layout.byPageType`)

Different pages sometimes need different sidebars. Under `layout.byPageType`, you can customize layouts independently for:

- `content` (regular Markdown notes)
- `folder` (folder listing pages)
- `tag` (tag listing pages)
- `canvas` (`.canvas` boards)
- `bases` (`.base` database pages)
- `"404"` (not-found page)

Each entry supports `exclude` (hide specific components) and `positions` (`left`, `right`, `beforeBody`, `afterBody`, `footer`):

```yaml
layout:
  byPageType:
    canvas:
      exclude:
        - table-of-contents
        - backlinks
```

## Footer customization (`footer`)

Glint shows “Created with Glint” and a GitHub link by default. To replace either, set `message` or `links` under `plugins.footer` in `glint.config.yaml`.

```yaml
plugins:
  footer:
    message: Built with Glint
    links:
      GitHub: https://github.com/artsbymat/glint
```
