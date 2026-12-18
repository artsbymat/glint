---
title: Frontmatter & Page Settings
description: Use YAML frontmatter at the top of a note to set titles, dates, tags, URLs, social previews, and per-page UI options.
publish: true
topic: Basics
cover: "#a9bccc"
tags:
  - writing
  - metadata
---

Frontmatter is an optional YAML block at the start of a Markdown file, enclosed by `---` lines. Use it to set a page’s title, dates, tags, URL, and visibility.

```yaml
---
title: My Note Title
description: A short summary shown in previews and social cards.
tags:
  - notes
  - guide
created: 2026-01-15
modified: 2026-02-01
aliases:
  - old-note-name
permalink: custom-url-slug
---
```

## Identity and routing

| Field          | Purpose                                                                                                  |
| :------------- | :------------------------------------------------------------------------------------------------------- |
| `title`        | Overrides the page heading, browser tab title, and explorer label (defaults to the filename).            |
| `description`  | Summary text used in search, RSS, metadata, and social cards (auto-generated from note text if omitted). |
| `tags` / `tag` | List of tags (supports nested tags like `guides/rust`).                                                  |
| `aliases`      | Extra URL slugs that automatically redirect to this page when `alias-redirects` is enabled.              |
| `permalink`    | Sets a fixed custom URL path for the page (old slug redirects when `alias-redirects` is enabled).        |
| `shortlink`    | Overrides the generated short URL (`true`, `false`, or a custom ID) when `short-permalinks` is enabled.  |

## Dates

When `created-modified-date` is enabled, Glint reads dates in priority order (`frontmatter`, `git`, `filesystem` by default) using these fields:

- **Created:** `created` or `date`
- **Modified:** `modified`, `lastmod`, `updated`, or `last-modified`
- **Published:** `published`, `publishDate`, or `date`

## Publishing and access

| Field      | Purpose                                                                                                                                      |
| :--------- | :------------------------------------------------------------------------------------------------------------------------------------------- |
| `publish`  | Set `publish: true` when using `explicit-publish` mode to include the note.                                                                  |
| `draft`    | Set `draft: true` to exclude the note from the built site.                                                                                   |
| `unlisted` | Set `unlisted: true` to build the page at its URL while hiding it from explorer, search, graph, folder/tag lists, RSS, and sitemap.          |
| `password` | Protects the page with a password when `encrypted-pages` is enabled (field name can be customized via `passwordField`).                      |
| `stealth`  | Set `stealth: true` on an encrypted page to keep it out of public listings and search while keeping it accessible via direct URL + password. |

See [[privacy-and-sharing|Privacy & Sharing]] for full details on each option.

## Social previews and UI overrides

| Field                                                     | Purpose                                                                              |
| :-------------------------------------------------------- | :----------------------------------------------------------------------------------- |
| `socialImage` / `image` / `cover`                         | Custom image URL or path for Open Graph / social link previews.                      |
| `socialDescription`                                       | Custom summary text specifically for social preview cards.                           |
| `cssclasses`                                              | Space- or list-separated CSS classes added to the page container for custom styling. |
| `enableToc`                                               | Set `false` to hide the Table of Contents on a specific page.                        |
| `collapseToc`                                             | Set `true` or `false` to start the Table of Contents collapsed or expanded.          |
| `comments`                                                | Set `true` or `false` to enable or disable comments on this page.                    |
| `quartz-properties` / `quartzProperties`                  | Set `false` to hide the [[navigation-and-reading                                     | Note Properties]] panel on this page. |
| `quartz-properties-collapse` / `quartzPropertiesCollapse` | Set `true` to collapse the Note Properties panel by default on this page.            |
