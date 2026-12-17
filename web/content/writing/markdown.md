---
title: Markdown & Formatting
description: Standard Markdown, GitHub Flavored Markdown, and Obsidian-style formatting supported by Glint.
publish: true
tags:
  - writing
  - markdown
---

Glint combines standard CommonMark with **GitHub Flavored Markdown (GFM)** and **Obsidian Flavored Markdown (OFM)**, so most existing notes work without any rewriting.

## Standard and GFM formatting

Everyday formatting works just as expected:

- **Bold** (`**text**`), _italic_ (`*text*`), _**bold italic**_ (`***text***`), and ~~strikethrough~~ (`~~text~~`).
- Inline `code` with backticks.
- Headings (`#` through `######`), which automatically receive anchor IDs for linking and the [[navigation-and-reading|Table of Contents]].
- Autolinks like https://github.com/sainnhe/everforest, footnotes[^1], and typographic smart quotes when GFM is enabled.

### Tables and task lists

| Feature       | Syntax          | Rendered           |
| :------------ | :-------------- | :----------------- |
| Bold          | `**important**` | **important**      |
| Strikethrough | `~~old~~`       | ~~old~~            |
| Highlight     | `==focus==`     | ==focus==          |
| Inline tag    | `#writing`      | clickable tag link |

Task lists render as interactive checkboxes (read-only in static HTML):

- [x] Write notes in plain Markdown
- [x] Add checklists and tables
- [ ] Publish with `glint build`

## Obsidian Flavored Markdown

With `obsidian-flavored-markdown: true` (on by default), Glint adds:

- **Highlights** — wrap text in `==double equals==` to highlight ==like this==.
- **Private comments** — wrap text in `%%hidden note%%` to omit it completely from the published HTML.
- **Inline tags** — write `#topic` or nested `#guides/markdown` anywhere in a note to link directly to its tag page.
- **Block IDs** — end any paragraph or list item with `^my-block-id` so other notes can link to or embed that exact block.
- **HTML embeds** — wikilinks and embeds work inside inline HTML blocks too when `enableInHtmlEmbed` is enabled.

> [!info] Line breaks
> By default, a single Enter in Markdown continues the same paragraph (standard Markdown behavior). If you prefer every single line break to become a `<br>`, enable the `hard-line-breaks` plugin in `glint.config.yaml`.

[^1]: Footnotes automatically jump back and forth between the reference and the bottom of the page.
