---
title: Canvas & Bases
description: Publish interactive JSON Canvas boards (.canvas) and Obsidian Bases database views (.base).
publish: true
topic: Connections
cover: "#d2b2a7"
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

In Glint themes, click or tap a card to select it, then drag the selected
card. Drag a group's title to move the group and the nodes fully inside it.
Connections follow as you move nodes. Drag empty space to pan.

Use Tab to focus a card or group title, then use the arrow keys to move it.
Hold Shift for larger keyboard steps. To select text in a card with a mouse,
hold Shift while dragging across the text. Press Escape to cancel a drag.

Reset restores the original layout and viewport. Each board or embed keeps
its own temporary arrangement in the browser until the page is reloaded.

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

The Writing Guides Base uses notes tagged `#writing`. Pick Table, List,
Cards, Gallery, or Board in the embed below, or
[[writing/writing-guides.base|open Writing Guides as a standalone Base]].
Guide Cards and Guide Gallery both use the Obsidian Cards layout with
different cover proportions. Guide Board uses the Kanban layout, available
in Obsidian 1.14 and later, to group the guides into Basics, Presentation,
and Connections. The Base uses `properties.<property>.displayName` to
set labels such as **Page** for `file.name`. In Obsidian, renaming a
property in a Base changes its display label while keeping the note's
frontmatter key.

![[writing-guides.base]]

On Glint themes, use the view picker to open a published view. Select a
table column to sort ascending, descending, or restore the author's order.
Other views have a sorting menu. Sorting is temporary and applies to the
published results within each group.

Use `![[writing-guides.base#Guide List]]` to embed the Guide List directly.

![[writing-guides.base#Guide List]]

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
