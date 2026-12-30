---
description: Switch palettes without changing fonts or layout, or define your own light and dark colors.
aliases:
  - customize/themes-and-colors
tags:
  - customize
  - theme
---

Glint ships with four palettes. Switching between them changes the colors in light and dark mode. Your fonts, page layout, components and controls stay the same.

## Switch palettes

In `glint.config.yaml`, change only `configuration.theme.name`. Keep any other settings under `theme`.

```yaml title="glint.config.yaml"
configuration:
  theme:
    name: nord
```

| Choice in `glint create` | Value of `name` |
| --- | --- |
| 1 | `default` |
| 2 | `catppuccin` |
| 3 | `nord` |
| 4 | `tokyo-night` |

Run `glint build --serve` and use the button next to Search to check both modes. Here’s the site with `nord`.

![[theme-nord.webp]]

Set `name: default` to switch back.

All four palettes are built in. When you choose a palette other than `default` during setup, `glint create` also saves a copy in `themes/<name>/theme.yaml`. If a color looks different from the built-in version, check that file for local edits.

## Make your own palette

This diagram shows where Glint uses each color in the default palette.

![[Theme Colors.excalidraw|static]]

Save the following palette as `themes/evening/theme.yaml`. Set `configuration.theme.name` to `evening` to use it.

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

In both modes, `light` sets the background and `dark` sets the heading color. Use `tertiary` for hovered links, `highlight` for selections and `textHighlight` for `==marked text==`.

## Style the article title

To underline the title in every palette, save this rule in `assets/styles/travel.css`. To apply it only to `evening`, use `themes/evening/style.css` instead.

```css title="assets/styles/travel.css"
.article-title {
  border-bottom: 3px solid var(--color-accent);
  padding-bottom: 0.4rem;
}
```

`var(--color-accent)` is the color from your theme, so the line changes with it. The examples below use the evening palette with Lora headings.

![[theme-evening.webp]]

![[theme-evening-dark.webp]]

## From Obsidian

With Glint Publish, open **Settings → Glint Publish → Appearance** and choose **Create** for CSS. Open `glint.css` in your vault and uncomment the properties you want to change. For example, set the accent color here.

```css title="glint.css"
--color-accent: #b4532a;
```

Run **Preview site** to check the colors. To publish the stylesheet, run **Publish changes** and select `glint.css` under **Site customization**.

## Migrate CSS colors

If your stylesheet uses the old variable names, replace them using this table. Keep the keys in `theme.yaml` unchanged.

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
