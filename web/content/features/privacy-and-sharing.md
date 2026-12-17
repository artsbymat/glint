---
title: Privacy & Sharing
description: Control what gets published with drafts, explicit publishing, unlisted pages, password encryption, redirects, and short links.
publish: true
tags:
  - features
  - privacy
---

Whether you publish an entire Obsidian vault or selectively share certain notes, Glint gives you layered control over what becomes public and how links are shared.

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

Want an opt-in workflow where **nothing** goes public unless you approve it? Enable `explicit-publish: true` in `glint.config.yaml`. Only notes with `publish: true` in their frontmatter (plus assets/boards they embed) will be included.

## Unlisted pages (`unlisted-pages`)

Add `unlisted: true` to a note's frontmatter when you want a page to exist at its URL (so you can share the link directly), while keeping it hidden from:

- Folder Explorer and Graph view
- Search results (`contentIndex.json`)
- Folder pages, tag pages, and recent notes
- `sitemap.xml` and RSS `index.xml`

## Password-protected pages (`encrypted-pages`)

Glint can encrypt individual notes at build time using **PBKDF2 + AES-GCM** so visitors must enter a password in their browser to decrypt and read the content. No server is needed — decryption runs locally in the visitor's browser.

Add a password to any note's frontmatter:

```yaml
---
title: Private Journal
password: my-secret-passphrase
stealth: false
---
```

Key options for `encrypted-pages` in `glint.config.yaml`:

| Option                | Default                               | What it does                                             |
| :-------------------- | :------------------------------------ | :------------------------------------------------------- |
| `passwordField`       | `"password"`                          | Frontmatter key to read the password from.               |
| `iterations`          | `600000`                              | PBKDF2 key-derivation iterations (`1` to `600000`).      |
| `unlistWhenEncrypted` | `false`                               | Automatically hide encrypted pages from listings/search. |
| `outputPath`          | `"static/encryptedContentIndex.json"` | Output path for the encrypted payload index.             |

Set `stealth: true` on an encrypted page to also keep it out of public navigation and search, and note that `.canvas` or `.base` files linked solely from an encrypted note inherit its password.

## Redirects and short links

### Alias redirects (`alias-redirects`)

When you rename a note or change its `permalink`, list old paths under `aliases:` in frontmatter. With `alias-redirects` enabled, Glint creates lightweight HTML redirect pages at the old URLs so existing bookmarks never break.

### Short permalinks (`short-permalinks`)

Generate compact, shareable short URLs (like `/s/a1b2c3d4`) that redirect to the full note and optionally display a copyable short-link pill on the page:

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
