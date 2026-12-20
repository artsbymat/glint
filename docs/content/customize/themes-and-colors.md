---
title: Themes & Colors
description: Switch built-in color palettes, customize fonts, and inspect the Everforest theme used on this site.
publish: true
tags:
  - customize
  - theme
---

Select a built-in palette, define a theme in `theme.yaml`, or override colors and fonts in `glint.config.yaml`.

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
- `catppuccin`
- `nord`
- `tokyo-night`

The built-in palettes share Glint's styles, typography, and social card template. Existing projects with `theme.name: quartz` or an empty or omitted theme name continue to use the compatibility design.

Glint builds offline by default. With `fontOrigin: googleFonts` and `cdnCaching: true`, readers' browsers load the fonts from Google. Set `configuration.theme.cdnCaching: false` to self-host Google Fonts. Glint bundles the default web fonts as WOFF2 files for self-hosting without a download. The default set uses Plus Jakarta Sans for headings, Inter for body text, and JetBrains Mono for code. Other requested families can be downloaded with `curl` during an explicit self-hosted build. This is the only setting that allows a regular build to download fonts.

Set `fontOrigin: local` to serve fonts locally. Use `theme.overrides` or inline `theme.colors` to change individual color tokens.

## Custom themes (`themes/<name>/theme.yaml`)

If a file exists at `themes/<name>/theme.yaml`, Glint loads it automatically when `theme.name` matches `<name>`.

The built-in `default` theme uses **Everforest Medium**. This is the palette used by the documentation site:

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

Add custom styles or small browser tweaks without ejecting components:

- Place custom styles or static files in an overrides directory (auto-detected if `overrides/` or `quartz/` has `styles/` or `static/`, or pass `--overrides <DIR>` to `glint build`).
- To edit a built-in stylesheet, run `glint component eject <name> --style`.
