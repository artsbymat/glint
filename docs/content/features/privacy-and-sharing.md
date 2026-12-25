---
title: Privacy & Sharing
description: Control what gets published with drafts, explicit publishing, unlisted pages, password encryption, redirects, and short links.
publish: true
tags:
  - features
  - privacy
---

## Filtering out private notes

### Ignore patterns (`ignorePatterns`)

Exclude entire folders or file patterns (such as `.obsidian`, `private`, or `templates`) in `glint.config.yaml`:

```yaml
configuration:
  ignorePatterns:
    - private
    - templates
    - .obsidian
```

### Drafts (`configuration.drafts` / `remove-draft`)

Mark any unfinished note with `draft: true` in its frontmatter to skip it during builds. You can configure draft behavior under `configuration.drafts` (or via the `remove-draft` plugin).

### Explicit publish (`explicit-publish`)

Enable `explicit-publish: true` in `glint.config.yaml` to publish only notes with `publish: true` and the assets or boards they embed.

## Unlisted pages (`unlisted-pages`)

Add `unlisted: true` to a note's frontmatter when you want a page to exist at its URL (so you can share the link directly), while keeping it hidden from:

- Folder Explorer and Graph view
- Search results (`contentIndex.json` and `pageIndex.json`)
- Folder pages, tag pages, and recent notes
- `sitemap.xml` and RSS `index.xml`

## Password-protected pages (`encrypted-pages`)

Glint encrypts notes at build time using PBKDF2 and AES-GCM. Visitors enter the password to decrypt the note in their browser.

Enable the plugin in `glint.config.yaml`:

```yaml
plugins:
  encrypted-pages: true
```

Add a password to the note's frontmatter, then rebuild the site:

```yaml
---
title: Protected Page Demo
publish: true
password: "glint-demo"
---
```

Key options for `encrypted-pages` in `glint.config.yaml`:

| Option                | Default                               | What it does                                             |
| :-------------------- | :------------------------------------ | :------------------------------------------------------- |
| `passwordField`       | `"password"`                          | Frontmatter key to read the password from.               |
| `iterations`          | `600000`                              | PBKDF2 key-derivation iterations (`1` to `600000`).      |
| `unlistWhenEncrypted` | `false`                               | Automatically hide encrypted pages from listings/search. |
| `outputPath`          | `"static/encryptedContentIndex.json"` | Output path for the encrypted payload index.             |

`publish: true` lets the note through when explicit publishing is enabled. Set `stealth: true` to keep the encrypted page out of public navigation and search while allowing visitors to unlock it at its direct URL. A `.canvas` or `.base` file linked solely from an encrypted note inherits its password.

### Try a protected page

Open the [[features/protected-page-demo|Protected Page Demo]] and enter **`glint-demo`** to reveal the sample note. This is a public demo password. For your own notes, use a unique passphrase and keep the Markdown source containing it private.

## Redirects and short links

### Alias redirects (`alias-redirects`)

When you rename a note or change its `permalink`, list old paths under `aliases:` in frontmatter. With `alias-redirects` enabled, Glint creates lightweight HTML redirect pages at the old URLs so existing bookmarks keep working.

### Short permalinks (`short-permalinks`)

Use `short-permalinks` to create redirect URLs such as `/s/a1b2c3d4`. Set `showUrl` to display a copyable short link on the page.

```yaml
plugins:
  short-permalinks:
    prefix: s
    idLength: 8
    optIn: false
    property: shortlink
    showUrl: true
```

In frontmatter, set `shortlink: custom-id` to pick your own slug, `shortlink: true` when `optIn: true`, or `shortlink: false` to skip generating a short link for a specific page.
