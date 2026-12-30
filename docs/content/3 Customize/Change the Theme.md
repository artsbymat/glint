---
description: Switch to a built-in palette, make your own and add a few lines of CSS.
aliases:
  - customize/themes-and-colors
tags:
  - customize
  - theme
---

The default colors are fine, but the trip notes should feel like evenings and old maps. You can get there in three steps, and you can stop after any of them.

## 1. Try a built-in theme

Change one word:

```yaml title="glint.config.yaml"
configuration:
  theme:
    name: nord
```

![[theme-nord.webp]]

The choices are `default`, `catppuccin`, `nord` and `tokyo-night`. Each has a light and a dark version, and readers switch with the button next to search.

## 2. Make your own palette

First see which color does what. This is the default theme:

![[Theme Colors.excalidraw|static]]

Create `themes/evening/theme.yaml`:

```yaml title="themes/evening/theme.yaml"
name: evening
colors:
  lightMode:
    light: "#fbf7f2"
    lightgray: "#e6dcd0"
    gray: "#9a8c7d"
    darkgray: "#4d4238"
    dark: "#2b231c"
    secondary: "#b4532a"
    tertiary: "#d98a4b"
    highlight: rgba(180, 83, 42, 0.12)
    textHighlight: "#f2c14e66"
  darkMode:
    light: "#1f1a17"
    lightgray: "#3a312b"
    gray: "#8f8175"
    darkgray: "#ddd0c3"
    dark: "#f5ebe0"
    secondary: "#f0935f"
    tertiary: "#f5b98a"
    highlight: rgba(240, 147, 95, 0.16)
    textHighlight: "#f2c14e55"
```

In dark mode the names keep their jobs: `light` is still the background, so it is the darkest color there. `tertiary` is the color of links under the pointer, `highlight` is the tint behind selected items, and `textHighlight` marks `==text==`.

Use the folder name as the theme name, and pick a heading font from Google Fonts:

```yaml title="glint.config.yaml"
configuration:
  theme:
    name: evening
    typography:
      header: Lora
      body: Inter
      code: JetBrains Mono
```

## 3. Add a line under the title

A palette changes colors only. For anything else, put a CSS file in `assets/styles/`. Glint adds every file in that folder.

```css title="assets/styles/travel.css"
.article-title {
  border-bottom: 3px solid var(--color-accent);
  padding-bottom: 0.4rem;
}
```

`var(--color-accent)` is the color from your theme, so the line changes with it. Here are both versions:

![[theme-evening.webp]]

![[theme-evening-dark.webp]]

## From Obsidian

With Glint Publish, open **Settings → Glint Publish → Appearance** and choose **Create** for CSS. The new `glint.css` in your vault lists every color between comment marks. Remove the marks around the ones you want to change:

```css title="glint.css"
--color-accent: #b4532a; /* Links */
```

Run **Preview site** to look at it. Then run **Publish changes** and tick `glint.css` under **Site customization**. It is never ticked for you.

## Migrate CSS colors

Glint embeds the default palette. A new project can use it without a
`themes/default/` directory. To create a named theme, add
`themes/evening/theme.yaml` as above. Add optional rules in
`themes/evening/style.css`. Palette keys in YAML retain their spelling.
Replace the old CSS properties in your styles and scripts. Glint does not
define aliases.

| Previous CSS property | Native CSS property |
| --- | --- |
| `--light` | `--color-background` |
| `--lightgray` | `--color-border` for lines and `--color-surface` for fills |
| `--gray` | `--color-text-muted` |
| `--darkgray` | `--color-text` |
| `--dark` | `--color-heading` |
| `--secondary` | `--color-link` for links and `--color-accent` for controls |
| `--tertiary` | `--color-accent-hover` |
| `--highlight` | `--color-highlight` |
| `--textHighlight` | `--color-mark` |

The link and accent colors start with the same value. Set either one
independently. Use `:root` for a shared value and
`:root[saved-theme="dark"]` for a dark-mode change.

```css
:root { --color-link: #805420; }
:root[saved-theme="dark"] { --color-link: #efc58b; }
```

Normal declarations follow the layer order
`reset, base, components, plugins, theme, overrides`. Local component rules
precede project styles in the last layer. Specificity still matters within
a layer. Normal unlayered rules take precedence over the named layers.
Important declarations reverse layer precedence.
