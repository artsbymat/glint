---
description: Move the outline to the left sidebar and hide the graph on notes.
aliases:
  - customize/layout-and-components
tags:
  - customize
---

Your notes are long, and you want the outline next to the folder list. The graph is pretty, but on a phone nobody asks for it. Both changes are in `glint.config.yaml`.

## Know the regions

Each part of a page is in one of six regions.

![[Page Regions.excalidraw|static]]

## Move the outline

Find `table-of-contents` and change its position:

```yaml title="glint.config.yaml"
plugins:
  table-of-contents:
    enabled: true
    layout:
      position: left
      priority: 60
```

Lower numbers come first. Explorer has priority 50, so the outline is below it.

## Hide the graph on notes

Add `byPageType` to the `layout` part at the end of the file:

```yaml title="glint.config.yaml"
layout:
  byPageType:
    content:
      exclude:
        - graph
```

`content` means your notes, and that includes the homepage. Use `folder` or `tag` to change those lists. To remove the graph from the whole site, set `graph: false` under `plugins`.

The outline is now on the left, and the graph is gone:

![[layout-outline-on-left.webp]]

## Show something on one kind of screen

To keep the graph on large screens only, leave out the `exclude` lines and use `display`:

```yaml title="glint.config.yaml"
plugins:
  graph:
    enabled: true
    layout:
      position: right
      priority: 25
      display: desktop-only
```

`mobile-only` does the opposite.

Next: [[Customize a Component]].
