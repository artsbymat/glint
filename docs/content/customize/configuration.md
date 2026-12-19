---
title: Configuration Guide
description: Understand every top-level setting and plugin syntax in glint.config.yaml.
publish: true
tags:
  - customize
  - config
---

`glint.config.yaml` contains `configuration`, `plugins`, and an optional `layout` section. Glint looks for `glint.config.yaml` first, then `quartz.config.yaml` and `quartz.config.default.yaml`. Use `-c` to select another config file.

## General settings (`configuration`)

```yaml
configuration:
  pageTitle: Glint
  pageTitleSuffix: ""
  baseUrl: artsbymat.github.io/glint
  locale: en-US
  enableSPA: true
  enablePopovers: true
  prefetch: viewport
  ignorePatterns:
    - private
    - templates
    - .obsidian
  drafts: true
  fonts: true
  assets:
    webp: false
  links:
    markdownLinkResolution: shortest
  contentIndex:
    enableSiteMap: true
    enableRSS: true
  analytics:
    provider: plausible
```

### Reference table

| Key                            | Purpose                                                                                                       |
| :----------------------------- | :------------------------------------------------------------------------------------------------------------ |
| `pageTitle`                    | Site title shown in the sidebar/header and browser tabs (`glint create` defaults to `"Glint"`).               |
| `pageTitleSuffix`              | Text appended to page `<title>` tags (e.g. `" \| My Site"`).                                                  |
| `baseUrl`                      | Public HTTP(S) URL or domain with an optional subpath (e.g. `artsbymat.github.io/glint`).                     |
| `locale`                       | Language/region code (e.g. `en-US`, `id-ID`, `ar-SA`), setting UI strings, `<html lang>`, and text direction. |
| `enableSPA`                    | Enables smooth client-side page transitions (`true` by default).                                              |
| `enablePopovers`               | Shows floating link preview cards on hover (`true` by default).                                               |
| `prefetch`                     | Preloads internal links: `viewport` (default), `hover`, or `off`/`false`.                                     |
| `ignorePatterns`               | Folders or glob patterns to skip completely when scanning `content/`.                                         |
| `drafts`                       | Controls draft filtering (`true`/`false` or `{ enabled, publish }`).                                          |
| `fonts`                        | Enables typography font loading (`false` to disable).                                                         |
| `assets.webp`                  | Publishes smaller WebP versions of JPEG and static PNG content images (`false` by default).                  |
| `links.markdownLinkResolution` | How wikilinks match files: `shortest`, `relative`, or `absolute`.                                             |
| `contentIndex`                 | Toggles `enableSiteMap` (`sitemap.xml`) and `enableRSS` (`index.xml`).                                        |
| `analytics`                    | Configures `plausible` (`host` optional) or `google` (`tagId` required).                                      |

### WebP image optimization

Set `configuration.assets.webp: true` to optimize images during build. Glint encodes JPEG as WebP at quality 82 and uses lossless WebP for static PNG with up to 8 bits per channel, preserving transparency. Animated PNG and higher-bit-depth PNG use their original format.

Enabling WebP optimization can substantially increase build time, especially on sites with many or large images. Each fresh build encodes eligible images again, even when the WebP output turns out to be larger. Watch mode reuses results for unchanged images during the session.

Markdown images and Obsidian image embeds use the WebP version when it is smaller. Glint keeps the original published URL available for Canvas, custom HTML, and CSS. The source files stay in the vault, and `public/` can grow because it contains both versions.

Generated names include the source extension, such as `photo.jpg.webp`. Glint uses a numbered suffix if that name is taken. If conversion fails, the build reports a warning and uses the original. Watch mode reuses successful conversions of unchanged images and removes obsolete WebP files when the source is removed or the setting is turned off.

## Configuring `plugins`

Glint accepts plugin settings as a map or as a Quartz v5 list.

### Map syntax (recommended for readability)

Toggle plugins with `true`/`false`, or pass a map of options, `order`, and `layout`:

```yaml
plugins:
  search: true
  comments: false
  recent-notes:
    limit: 5
    showTags: true
  table-of-contents:
    maxDepth: 2
    mobile: true
    layout:
      priority: 7
  encrypted-pages:
    options:
      iterations: 600000
      unlistWhenEncrypted: true
```

Set `mobile: true` on `table-of-contents` to show a list icon in the mobile toolbar on pages with an outline. The icon opens the outline below the title, and selecting a heading closes it. The outline stays visible below the title on tablets without a toggle. In list syntax, put `mobile: true` under the plugin's `options`.

### List syntax (Quartz v5 compatible)

Glint also accepts Quartz v5 plugin lists with a `source` field.

```yaml
plugins:
  - source: "@quartz-community/search"
    enabled: true
    order: 50
```

Every plugin entry accepts:

- `enabled` (`true`/`false`)
- `order` (numeric priority; defaults to `50.0`)
- `layout` (position, priority, display visibility, group, and condition)
- `options` (or top-level plugin option keys in map syntax)

You can also point to a local browser plugin created with `glint plugin create` using `./plugins/<name>` as the plugin key or `source`.
