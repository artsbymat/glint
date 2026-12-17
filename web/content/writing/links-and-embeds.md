---
title: Links & Embeds
description: Connect notes with wikilinks, link to headings or blocks, embed notes and media, and check for broken links.
publish: true
tags:
  - writing
  - links
---

Connecting notes together is what powers Glint's hover previews, backlinks, and graph view. You can use standard Markdown links `[label](path)` or Obsidian-style `[[wikilinks]]`.

## Wikilinks

Link to another note by its name or path:

```markdown
[[frontmatter]]
[[frontmatter|Frontmatter & Page Settings]]
[[writing/frontmatter#Dates|Date fields]]
[[frontmatter#^example-block]]
```

Here is a live example linking to [[frontmatter|Frontmatter & Page Settings]] — hover over it (when popovers are enabled) to preview the target page without leaving this note.

### How links resolve

You can control how Glint matches short link names in `glint.config.yaml`:

```yaml
configuration:
  links:
    markdownLinkResolution: shortest
```

Supported modes:

- `shortest` _(default)_ — matches by unique filename anywhere in `content/`, falling back to folder paths when two files share a name (for example `[[start/index|Start Here]]` vs `[[writing/index|Writing Notes]]`).
- `relative` — resolves links relative to the current note's folder.
- `absolute` — resolves links from the root of `content/`.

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

## Checking for broken links

Before publishing, ask Glint to report or fail on missing internal wikilinks and embeds:

```sh
# Print warnings for missing targets
glint build --check-links

# Fail the build with a non-zero exit code if any target is missing
glint build --strict-links
```
