---
title: Canvas & Bases
description: Publish interactive JSON Canvas boards (.canvas) and Obsidian Bases database views (.base).
publish: true
tags:
  - writing
  - features
---

In addition to Markdown notes, Glint treats Obsidian **`.canvas`** boards and **`.base`** database files as first-class pages.

## Canvas boards (`.canvas`)

With `canvas-page` enabled (default), any [JSON Canvas](https://jsoncanvas.org) `.canvas` file inside `content/` becomes an interactive pan-and-zoom page with fit/reset controls.

Supported canvas elements:

- **Text cards** rendered with Markdown.
- **File nodes** linking to notes, images, and attachments in your site.
- **Link nodes** pointing to external web pages.
- **Group nodes** with labels and colors.
- **Edges** with arrows, labels, and connection styles.

You can embed a canvas inside any Markdown note using `![[json-canvas.canvas]]` or open it as its own full-screen board: [[json-canvas.canvas|Open the JSON Canvas demo]].

![[json-canvas.canvas]]

## Obsidian Bases (`.base` and ` ```base `)

With `bases-page` enabled (default), Glint renders Obsidian Bases queries both from standalone `.base` files (embedded via `![[Notes.base]]` or visited directly) and from inline `base` code blocks right inside Markdown.

Supported view types:

- **Table** — rows and columns of notes and properties.
- **List** — compact list view.
- **Cards** — card grid with selected fields.
- **Gallery** — larger visual cards.
- **Board** — columns grouped by a property.

Bases support **filters** (`and`, `or`, `not`), **sorting**, **computed formulas**, **column summaries**, and custom **display names**.

### Live example

Below is a live inline `base` block listing pages on this site tagged `#writing`:

````markdown
```base
filters:
  and:
    - file.hasTag("writing")
properties:
  file.name:
    displayName: Page
views:
  - type: table
    name: Writing guides
    order:
      - file.name
      - description
    sort:
      - property: file.name
        direction: ASC
```
````

```base
filters:
  and:
    - file.hasTag("writing")
properties:
  file.name:
    displayName: Page
views:
  - type: table
    name: Writing guides
    order:
      - file.name
      - description
    sort:
      - property: file.name
        direction: ASC
```

> [!info] Privacy and filtering rules
> Bases automatically respect `draft`, `explicit-publish`, and `unlisted` rules. Encrypted notes never expose their content or secrets in Bases views, and `.canvas` or `.base` files linked only from an encrypted note inherit its password protection.
