---
title: Social Previews, Feeds & Comments
description: Generate Open Graph social cards, favicons, RSS feeds, XML sitemaps, analytics, localized UI strings, and Giscus comments.
publish: true
tags:
  - features
---

Glint handles the polish that makes a site feel complete when shared on social media, subscribed to in feed readers, or read across languages.

## Social previews and favicons

### Open Graph images (`og-image`)

Glint includes a built-in pure Rust Open Graph image generator that renders social preview cards (`og:image`) for your pages using your site's theme colors, page title, description, and `static/icon.png`.

- Set a custom preview image per note with `socialImage` (or `image` / `cover`) and `socialDescription` in frontmatter.
- Skip image generation during fast local iterations with `glint build --no-og`.
- Customize the card design by running `glint component eject og --html`, which writes `themes/<theme>/og.yaml` and `themes/<theme>/og/{template.html,style.css}` for full control.

### Favicon (`favicon`)

Place an `icon.png` inside `static/icon.png` and enable `favicon: true` to automatically emit the site icon metadata.

## Feeds, sitemap, and search index (`content-index`)

Under `configuration.contentIndex` in `glint.config.yaml`:

```yaml
configuration:
  contentIndex:
    enableSiteMap: true
    enableRSS: true
```

- `enableSiteMap: true` generates `sitemap.xml` for search engines.
- `enableRSS: true` generates `index.xml` so readers can subscribe to updates in any RSS reader.
- `contentIndex.json` powers client-side search, popovers, and graph data.

## Comments (`comments`)

Glint supports **Giscus** (GitHub Discussions-powered comments) via the `comments` plugin:

```yaml
plugins:
  comments:
    optIn: false
    options:
      provider: giscus
      repo: username/repo
      repoId: R_kgDO...
      category: Announcements
      categoryId: DIC_kwDO...
      mapping: pathname
```

When `optIn: true`, comments appear only on pages with `comments: true` in frontmatter. Even when `optIn: false`, any page can opt out with `comments: false`.

## Analytics and languages

### Analytics (`analytics`)

Track privacy-friendly page views with **Plausible** or **Google Analytics**:

```yaml
configuration:
  analytics:
    provider: plausible
    # host: https://plausible.io   # optional custom host
```

Or for Google Analytics:

```yaml
configuration:
  analytics:
    provider: google
    tagId: G-XXXXXXXXXX
```

### Locales and RTL (`locale`)

Set `configuration.locale` (for example `en-US`, `id-ID`, `fr-FR`, `ja-JP`, `ar-SA`) to translate built-in UI labels (like "Table of Contents", "Search", "Backlinks") and automatically set HTML `lang` and text direction (`ltr` / `rtl`).
