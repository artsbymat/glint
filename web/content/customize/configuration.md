---
title: Configuration Guide
description: Understand every top-level setting and plugin syntax in glint.config.yaml.
publish: true
tags:
  - customize
  - config
---

Your `glint.config.yaml` file has three top-level sections: `configuration`, `plugins`, and an optional `layout`. Glint looks for `glint.config.yaml` first, then `quartz.config.yaml` and `quartz.config.default.yaml`. Use `-c` to select another config file.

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
| `baseUrl`                      | Canonical domain and optional subpath without `https://` (e.g. `artsbymat.github.io/glint`).                  |
| `locale`                       | Language/region code (e.g. `en-US`, `id-ID`, `ar-SA`), setting UI strings, `<html lang>`, and text direction. |
| `enableSPA`                    | Enables smooth client-side page transitions (`true` by default).                                              |
| `enablePopovers`               | Shows floating link preview cards on hover (`true` by default).                                               |
| `prefetch`                     | Preloads internal links: `viewport` (default), `hover`, or `off`/`false`.                                     |
| `ignorePatterns`               | Folders or glob patterns to skip completely when scanning `content/`.                                         |
| `drafts`                       | Controls draft filtering (`true`/`false` or `{ enabled, publish }`).                                          |
| `fonts`                        | Enables typography font loading (`false` to disable).                                                         |
| `links.markdownLinkResolution` | How wikilinks match files: `shortest`, `relative`, or `absolute`.                                             |
| `contentIndex`                 | Toggles `enableSiteMap` (`sitemap.xml`) and `enableRSS` (`index.xml`).                                        |
| `analytics`                    | Configures `plausible` (`host` optional) or `google` (`tagId` required).                                      |

## Configuring `plugins`

Glint supports **both** a clean shorthand map syntax and the Quartz v5 list syntax.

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
    layout:
      priority: 7
  encrypted-pages:
    options:
      iterations: 600000
      unlistWhenEncrypted: true
```

### List syntax (Quartz v5 compatible)

If you are migrating an existing Quartz v5 configuration, list entries using `source` work out of the box too:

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
