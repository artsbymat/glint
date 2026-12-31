---
description: Turn a Markdown note into a slide deck and customize its controls.
tags: [writing, obsidian]
---

Open [[Kyoto Slides]] and select **Start presentation**. Use the arrow keys to move between slides, Space to advance and Escape to return to the note.

## Enable Slides

Glint enables Slides by default. To set it explicitly, add this entry to the existing plugin list.

```yaml title="glint.config.yaml"
plugins:
  slides: true
```

Set `plugins.slides` to `false` to turn off presentations across the site. Glint then skips the presentation controls, styles and scripts.

## Write a deck

Use the same separator as [Obsidian Slides](https://obsidian.md/help/plugins/slides). Put `---` on a line by itself with a blank line on each side.

```markdown title="Kyoto.md"
---
slides: false
---

# Kyoto

A weekend by the river

---

## Saturday

- Walk the river path
- Stop for tea
```

The note property controls how the presentation starts.

| Note property | When a visitor opens the note |
| --- | --- |
| `slides: false` | Show the note with a **Start presentation** button. |
| `slides: true` | Start immediately. Closing returns to the note with the same button. |
| Omitted | Show the ordinary note without a presentation button. |

Use unquoted YAML booleans. A quoted value such as `"false"` triggers a build warning.

## Customize the presentation

From your project directory, export either file or both.

```sh
glint component eject slides --style
glint component eject slides --script
```

Add rules to the generated stylesheet. For example, this keeps headings in their original case and makes the progress bar thicker.

```css title="components/slides/style.css"
.glint-slides .markdown-preview-view :is(h1, h2, h3) {
  text-transform: none;
}
.glint-slides > .slide-progress {
  height: 6px;
}
```

Glint loads `components/slides/script.js` in place of its built-in player. Edit the exported copy to change behavior. For example, change `duration: 240` to `duration: 400` for a slower transition. Keep the navigation listeners so the player also works after following internal links.

Run `glint build --serve` to preview your changes. See [[Customize a Component]] for instructions on restoring the defaults.
