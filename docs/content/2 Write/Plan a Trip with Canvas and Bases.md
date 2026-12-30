---
description: Put notes on a board, then list the same notes on a map and in a table.
aliases:
  - writing/canvas-and-bases
tags:
  - writing
  - obsidian
---

You have three cities and one bag. In a list, you cannot see that two cities are close and the third is a long flight away. A board shows it.

## Put the notes on a board

In Obsidian, create a canvas and drag your notes onto it. Group the two cities in Asia and draw arrows between the stops. Save it in the vault as `Trip Plan.canvas`.

Then embed it:

```markdown
![[Trip Plan.canvas]]
```

![[Trip Plan.canvas]]

Click or tap the board first. Drag the background or scroll to pan. Hold **Ctrl** or **Cmd** while scrolling to zoom, or pinch with two fingers. Click the percentage for 100% zoom. The fit button restores the original card positions and fits the board.

Canvas and Excalidraw share keyboard controls. Use **+** and **−** to zoom, the arrow keys to pan, **0** to fit, **F** for fullscreen and **Esc** to leave. Standalone pages remember the last view in the current tab.

Readers can drag cards too. Their changes disappear when they reload, so your board stays as you left it.

## Put the same notes on a map

Now you want an overview that updates by itself when you add a city. Give each city note a few properties. This is the top of [[Kyoto]]:

```yaml title="content/Places/Kyoto.md"
---
tags:
  - places
coordinates: [35.0116, 135.7681]
icon: landmark
color: "#e67e80"
days: 3
---
```

Latitude comes first, then longitude. `icon` is the name of a [Lucide](https://lucide.dev/icons/) icon.

Create `Places.base` next to your notes. It collects every note with the tag `places`:

```yaml title="content/Places.base"
filters:
  and:
    - file.hasTag("places")
views:
  - type: map
    name: Map
    coordinates: note.coordinates
    markerIcon: note.icon
    markerColor: note.color
  - type: table
    name: Table
    order: [file.name, days, description]
```

Embed it with `![[Places.base]]`:

![[Places.base]]

Click a pin to open its card. Use the menu above the map to switch to the table.

Next week you decide to add a city. Write one more note with the tag `places`, and it appears on the map and in the table after the next build. The Base file does not change.
