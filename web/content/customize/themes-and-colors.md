---
title: Themes & Colors
description: Switch built-in color palettes, customize fonts, and inspect the Everforest theme used on this site.
publish: true
tags:
  - customize
  - theme
---

Glint ships with built-in color palettes and lets you define your own `theme.yaml` or override individual colors and fonts right in `glint.config.yaml`.

## Selecting a theme and fonts

In `glint.config.yaml`:

```yaml
configuration:
  theme:
    name: default
    fontOrigin: googleFonts
    cdnCaching: true
    typography:
      header: Plus Jakarta Sans
      body: Inter
      code: JetBrains Mono
```

Built-in theme names include:

- `default` (Everforest Medium)
- `quartz` (upstream Quartz colors, styles, and fonts)
- `catppuccin`
- `nord`
- `tokyo-night`

An empty or omitted `theme.name` also selects Quartz compatibility. All other named themes use Glint’s embedded styles, scripts, and social card template.

You can also set `fontOrigin: local` if you serve fonts locally instead of loading them from Google Fonts, and pass `theme.overrides` or inline `theme.colors` to tweak individual tokens without creating a separate file.

## Custom themes (`themes/<name>/theme.yaml`)

If a file exists at `themes/<name>/theme.yaml`, Glint loads it automatically when `theme.name` matches `<name>`.

The built-in `default` theme uses **Everforest Medium**. The documentation site mirrors the palette in `themes/default/theme.yaml`:

```yaml
name: default
colors:
  lightMode:
    light: "#fdf6e3"
    lightgray: "#e0dcc7"
    gray: "#829181"
    darkgray: "#5c6a72"
    dark: "#3d484d"
    secondary: "#3a94c5"
    tertiary: "#35a77c"
    highlight: rgba(58, 148, 197, 0.14)
    textHighlight: "#dfa00066"
  darkMode:
    light: "#2d353b"
    lightgray: "#475258"
    gray: "#859289"
    darkgray: "#d3c6aa"
    dark: "#d3c6aa"
    secondary: "#7fbbb3"
    tertiary: "#83c092"
    highlight: rgba(127, 187, 179, 0.16)
    textHighlight: "#dbbc7f66"
```

### What each color token controls

| Token           | Role                                                                 |
| :-------------- | :------------------------------------------------------------------- |
| `light`         | Page background                                                      |
| `lightgray`     | Borders, subtle surfaces, code block frames, search input background |
| `gray`          | Graph edges, secondary borders, muted metadata                       |
| `darkgray`      | Body text                                                            |
| `dark`          | Headings, active icons, emphasized text                              |
| `secondary`     | Primary accent (links, active items, graph highlights)               |
| `tertiary`      | Secondary accent (hover states, visited nodes)                       |
| `highlight`     | Background tint for tags, inline links, and active pills             |
| `textHighlight` | Background tint for `==highlighted text==`                           |

## Adding custom CSS and scripts

Need extra styles or small browser tweaks without ejecting components?

- Place custom styles or static files in an overrides directory (auto-detected if `overrides/` or `quartz/` has `styles/` or `static/`, or pass `--overrides <DIR>` to `glint build`).
- Or eject individual component stylesheets cleanly with `glint component eject <name> --style`.
