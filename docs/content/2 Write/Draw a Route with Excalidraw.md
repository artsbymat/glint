---
description: Publish an Excalidraw drawing, link to one part of it and present it as slides.
aliases:
  - features/excalidraw
  - features/drawings/index
tags:
  - writing
  - obsidian
---

A friend asks how you plan to spend two days in Kyoto. You sketch it in Obsidian with the Excalidraw plugin and want to share the drawing itself, without exporting a picture each time you change it.

## 1. Turn drawings on

Drawings are off in a new project. Add this line under `plugins`:

```yaml title="glint.config.yaml"
plugins:
  obsidian-plugin-excalidraw: true
```

If you use Glint Publish, open **Settings → Glint Publish → Site features** and turn on **Excalidraw**.

## 2. Embed the drawing

```markdown
![[Kyoto Route.excalidraw]]
```

![[Kyoto Route.excalidraw]]

Click or tap the drawing to activate it. Drag or scroll to pan. Hold **Ctrl** (or **Cmd** on Mac) while scrolling to zoom at the pointer. On a phone, pinch to zoom or double-tap empty space. Press **Esc** or tap outside to scroll the article again.

Click **Nishiki Market** to open the food note. In Excalidraw that is a normal link on a shape: `[[Street Food]]`.

If you want a still picture without controls, add `|static`.

## 3. Show one day at a time

The route has two frames, named `Day 1` and `Day 2`. To embed only the first, name it:

```markdown
![[Kyoto Route.excalidraw#^frame=Day 1|static]]
```

![[Kyoto Route.excalidraw#^frame=Day 1|static]]

## 4. Present it

Open [[Kyoto Route.excalidraw|the full drawing]] and choose **Present**. Each frame becomes a slide. Move with the arrow keys and press `Escape` to leave.

The step-by-step pictures in this guide are made the same way. [[Publish from Obsidian Steps.excalidraw|The Obsidian steps]] are one drawing with seven frames, and its screenshots are ordinary images from the vault.

> [!warning] Check the whole drawing first
> Embedding one frame does not hide the others. Readers can open the full drawing.
