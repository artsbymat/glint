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
- **File nodes** showing notes, images, audio, video, and PDFs from your site.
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
- **Map**. Interactive MapLibre map plotting notes with geographic coordinates, custom Lucide icons, and marker colors (compatible with Obsidian Maps view options such as `coordinates`, `markerIcon`, `markerColor`, `center`, `defaultZoom`, `minZoom`, `maxZoom`, `mapHeight`, `mapTiles`, and `mapTilesDark`).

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

### Map views and coordinates

In Glint themes, a `map` view plots notes with valid latitude and longitude pairs (`latitude` between `-90` and `90`, `longitude` between `-180` and `180`). Hovering a pin opens the page preview popover (when `enablePopovers` is enabled). Clicking a pin opens a card with a link to the note and the properties listed in the view's `order`, or the note's `description` when the view has no `order`. Hold Ctrl or Cmd while clicking to open the note in a new tab.

The live example below combines four notes stored in `writing/places/` that each use a different coordinate format (`"lat, lng"` text, a YAML string list, a numeric array, and the fallback `location` property) into one Base, or [[writing/places.base|open Places as a standalone Base]]:

![[places.base]]

Notes can store coordinates in any of these frontmatter formats:

**1. Comma-separated text (`"lat, lng"`)**

```yaml
---
title: Eiffel Tower
coordinates: "48.85837, 2.294481"
icon: landmark
color: "#e11d48"
tags:
  - places
---
```

**2. YAML string list**

```yaml
---
title: National Monument
coordinates:
  - "-6.175392"
  - "106.827153"
icon: compass
color: red
tags:
  - places
---
```

**3. Numeric array (`[lat, lng]`)**

```yaml
---
title: Tokyo Station
coordinates: [35.681236, 139.767125]
icon: train-front
color: "rgb(37, 99, 235)"
tags:
  - places
---
```

**4. Fallback `location` key or separate `latitude` / `longitude` properties**

If `coordinates`, `markerIcon`, or `markerColor` are omitted from the view, Glint falls back to `note.coordinates` (then `note.location`), `note.icon`, and `note.color`. Obsidian's Maps plugin does not apply those implicit fallbacks: configure `coordinates` explicitly and use a formula when notes store coordinates in different fields. The [[places.base|Places Base]] uses:

```yaml
formulas:
  coords: "if(note.coordinates, note.coordinates, if(note.location, note.location, [note.latitude, note.longitude]))"
```

This works in both Obsidian and Glint, so a note can use the fallback `location` key:

```yaml
---
title: Central Park
location: "40.785091, -73.968285"
icon: trees
color: "#284b63"
tags:
  - places
---
```

or combine separate `latitude` / `longitude` properties into a coordinate pair:

```yaml
---
title: Sydney Opera House
latitude: -33.856784
longitude: 151.215297
icon: landmark
color: "#0ea5e9"
tags:
  - places
---
```

**Example `.base` or ` ```base ` configuration:**

```yaml
filters:
  and:
    - file.hasTag("places")
formulas:
  coords: "if(note.coordinates, note.coordinates, if(note.location, note.location, [note.latitude, note.longitude]))"
views:
  - type: map
    name: Places Map
    coordinates: formula.coords
    markerIcon: note.icon
    markerColor: note.color
    center: "[48.85837, 2.294481]"
    defaultZoom: 11
    minZoom: 2
    maxZoom: 18
    mapHeight: 480
  - type: map
    name: Formula Map
    coordinates: formula.coords
    mapTiles: https://tiles.openfreemap.org/styles/liberty
    mapTilesDark: https://tiles.openfreemap.org/styles/dark
```

### Images and attachments

Bases show images as in Obsidian. Set the `image` of a cards view to a property that holds an attachment link, a URL, or a hex color, or use `image()` in a formula:

```yaml
formulas:
  cover: image(file.embeds[0])
views:
  - type: cards
    name: Photos
    filters: 'file.ext == "jpg"'
    image: file.file
```

`file.embeds` lists the files that a note embeds. Audio, video, and PDF files appear as links, because Obsidian does not play them in Bases either.

Obsidian lists every attachment in a base. Glint adds attachments as rows only when a filter uses `file.ext`, so other bases keep listing pages. It leaves out files that a protected or unlisted note embeds.

> [!info] Privacy and filtering rules
> Bases automatically respect `draft`, `explicit-publish`, and `unlisted` rules. Encrypted notes never expose their content or secrets in Bases views, and `.canvas` or `.base` files linked only from an encrypted note inherit its password protection.
