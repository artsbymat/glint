---
title: Links & Embeds
description: Connect notes with wikilinks, link to headings or blocks, embed notes and media, and check for broken links.
publish: true
topic: Connections
cover: "#d2b2a7"
tags:
  - writing
  - links
---

Link notes with standard Markdown links `[label](path)` or Obsidian-style `[[wikilinks]]`. Glint uses these links for hover previews, backlinks, and the graph.

## Wikilinks

Link to another note by its name or path:

```markdown
[[frontmatter]]
[[frontmatter|Frontmatter & Page Settings]]
[[writing/frontmatter#Dates|Date fields]]
[[frontmatter#^example-block]]
```

With popovers enabled, hover over [[frontmatter|Frontmatter & Page Settings]] to preview the page.

### How links resolve

You can control how Glint matches short link names in `glint.config.yaml`:

```yaml
configuration:
  links:
    markdownLinkResolution: shortest
```

Supported modes:

- `shortest` _(default)_. Match by unique filename anywhere in `content/`, falling back to folder paths when two files share a name (for example `[[start/index|Start Here]]` vs `[[writing/index|Writing Notes]]`).
- `relative`. Resolve links relative to the current note's folder.
- `absolute`. Resolve links from the root of `content/`.

## Embeds (Transclusion)

Prefix any wikilink with `!` to embed its content right inside the current note:

```markdown
![[my-note]]
![[my-note#Summary]]
![[diagram.png|500]]
![[diagram.png|500x300]]
![[recording.mp3]]
![[demo.mp4]]
![[handout.pdf]]
```

Glint supports embedding:

- **Other Markdown notes** (full note, specific `#Heading`, or specific `#^block-id`), with loop protection so recursive embeds don't hang builds.
- **Images** with optional width (`|500`) or dimensions (`|500x300`).
- **Audio, video, and PDFs** rendered with native browser players/viewers.
- **`.canvas` boards and `.base` views** (see [[canvas-and-bases|Canvas & Bases]]).

## Posts from X and Twitter

Use a post URL in Markdown image syntax.

```markdown
![](https://x.com/example/status/1234567890123456789)
```

Glint writes a link to the original post without contacting X during the build. The browser requests the X widget when a post approaches the viewport. If JavaScript is disabled or the widget is blocked, readers can still follow the link. Site search indexes the fallback label, such as `Tweet by @example`. The text inside the widget is unavailable to site search.

![](https://twitter.com/obsdmd/status/1580548874246443010)

## Checking for broken links

Before publishing, ask Glint to report or fail on missing internal wikilinks and embeds:

```sh
# Print warnings for missing targets
glint build --check-links

# Fail the build with a non-zero exit code if any target is missing
glint build --strict-links
```
