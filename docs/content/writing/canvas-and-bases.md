---
title: Canvas & Bases
description: Publish interactive JSON Canvas boards (.canvas) and Obsidian Bases database views (.base).
publish: true
tags:
  - writing
  - features
---

## Canvas boards (`.canvas`)

With `canvas-page` enabled (default), any [JSON Canvas](https://jsoncanvas.org) `.canvas` file inside `content/` becomes an interactive pan-and-zoom page with fit/reset controls.

Supported canvas elements:

- **Text cards** rendered with Markdown.
- **File nodes** linking to notes, images, and attachments in your site.
- **Link nodes** pointing to external web pages.
- **Group nodes** with labels and colors.
- **Edges** with arrows, labels, and connection styles.

Embed a canvas with `![[json-canvas.canvas]]` or open the board directly. [[json-canvas.canvas|Open the JSON Canvas demo]].

![[json-canvas.canvas]]

## Obsidian Bases (`.base` and ` ```base `)

With `bases-page` enabled, open a `.base` file directly or embed it with `![[Notes.base]]`. Use a fenced `base` block to define a query in Markdown.

Supported view types:

- **Table**. Rows and columns of notes and properties.
- **List**. Compact list view.
- **Cards**. Card grid with selected fields.
- **Gallery**. Larger visual cards.
- **Board**. Columns grouped by a property.

Bases support **filters** (`and`, `or`, `not`), **sorting**, **computed formulas**, **column summaries**, and custom **display names**.

### Live example

[[writing/writing-guides.base|Open Writing Guides as a standalone Base]] to switch between a table and a list. Both views are built from notes tagged `#writing`.

This inline example lists notes tagged `#writing`.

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
