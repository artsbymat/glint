---
title: Layout & Components
description: Move components between sidebars, group toolbar buttons, and tailor layouts for content, folder, tag, canvas, and bases pages.
publish: true
tags:
  - customize
  - layout
---

Set where a component appears, its order, and which page types display it.

## Component positions

A built-in component's `layout` block places it in a page region.

- `header`. Inside the main page header, above `beforeBody`.
- `left`. Left sidebar.
- `right`. Right sidebar.
- `beforeBody`. Above the main article content (e.g. `breadcrumbs`, `article-title`, `content-meta`, `note-properties`).
- `afterBody`. Below the main article content (e.g. `recent-notes`, `comments`).
- `footer`. Bottom of the page.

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

Use `condition: index` or `condition: not-index` to limit a component to the
site home page or other pages. `condition: all` removes that restriction.
Components still need their page data, such as headings for a table of contents.
Layout controls apply to the widgets around the page body. The page renderers
for notes, folder and tag listings, Canvas, and Bases own the body.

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

Assign components to the group with `group: toolbar`. A group is rendered
separately in each region that contains its members. Group `priority` sets its
position among the other components, and each member's `priority` orders it
inside the group. Use `group: null` to remove a component from a default group.
Member `groupOptions` supports `grow`, `shrink`, `basis`, `order`, `alignSelf`,
and `justifySelf`. Set group `wrap` to control flex wrapping.

## Per-page-type overrides (`layout.byPageType`)

Use `layout.byPageType` to customize the following page types.

- `content` (regular Markdown notes)
- `folder` (folder listing pages)
- `tag` (tag listing pages)
- `canvas` (`.canvas` boards)
- `bases` (`.base` database pages)
- `"404"` (not-found page)

Each entry supports `exclude` and `positions`. An exclusion takes precedence
over any placement. A nonempty region list moves the named components to that
region and orders them ahead of components using their regular positions.
An empty list clears the region.

Content, folder, tag, and regular Bases pages support all six regions.
Standalone Bases files with a map view use the fullscreen Canvas frame with
a toggleable sidebar and use the Bases layout overrides. Embedded maps keep
their inline layout. Canvas and fullscreen Bases pages support `left` for their sidebars, and the 404 page supports the footer and local widgets in
`footer`. A global component position applies wherever that region exists.
Use a page-type position to place a component in another available region.
Folder and tag pages omit reader mode, graph, and backlinks by default. To
enable them there, set a page-type exclusion list that leaves them out.

```yaml
layout:
  byPageType:
    content:
      exclude:
        - table-of-contents
        - backlinks
```

## Footer customization (`footer`)

Glint shows "Created with Glint" and a GitHub link by default. To replace either, set `message` or `links` under `plugins.footer` in `glint.config.yaml`.

```yaml
plugins:
  footer:
    message: Built with Glint
    links:
      GitHub: https://github.com/artsbymat/glint
```

A local widget uses its full plugin source, such as `./plugins/my-widget`, in
`positions` and `exclude`. See [[markup-and-widgets|HTML templates and local widgets]].
