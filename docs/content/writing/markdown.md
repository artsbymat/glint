---
title: Markdown & Formatting
description: Standard Markdown, GitHub Flavored Markdown, and Obsidian-style formatting supported by Glint.
publish: true
topic: Basics
cover: "#a9bccc"
tags:
  - writing
  - markdown
---

Glint supports CommonMark, GitHub Flavored Markdown (GFM), and Obsidian Flavored Markdown (OFM).

## Standard and GFM formatting

Glint supports the following Markdown formatting.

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

- **Highlights**. Wrap text in `==double equals==` to highlight ==like this==.
- **Private comments**. Wrap text in `%%hidden note%%` to omit it completely from the published HTML.
- **Inline tags**. Write `#topic` or nested `#guides/markdown` anywhere in a note to link directly to its tag page.
- **Block IDs**. End any paragraph or list item with `^my-block-id` so other notes can link to or embed that exact block.
- **HTML embeds**. Wikilinks and embeds work inside inline HTML blocks too when `enableInHtmlEmbed` is enabled.

> [!info] Line breaks
> By default, a single Enter in Markdown continues the same paragraph (standard Markdown behavior). Enable `hard-line-breaks` in `glint.config.yaml` to render a line break as `<br>`.

[^1]: Footnotes automatically jump back and forth between the reference and the bottom of the page.
