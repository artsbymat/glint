---
title: Callouts
description: Highlight tips, warnings, definitions, and collapsible notes using Obsidian-style callouts.
publish: true
topic: Presentation
cover: "#b0baa1"
tags:
  - writing
---

Use callouts to mark tips, warnings, definitions, and side notes. A callout starts with a blockquote.

## Basic syntax

Start a blockquote with `[!type]` on the first line, followed by an optional custom title:

```markdown
> [!tip] Quick tip
> You can give any callout its own title, or leave it blank to use the default label.
```

> [!tip] Quick tip
> You can give any callout its own title, or leave it blank to use the default label.

## Common callout types

Glint includes built-in icons and colors for standard Obsidian callout types:

> [!note] Note
> General information or helpful context.

> [!info] Info
> Neutral reference details (`info`, `todo`).

> [!success] Success
> Completed steps or positive outcomes (`success`, `check`, `done`).

> [!warning] Warning
> Something to watch out for (`warning`, `caution`, `attention`).

> [!danger] Danger
> Critical alerts or destructive actions (`danger`, `error`, `bug`, `failure`).

> [!example] Example
> Walkthroughs, samples, or demonstrations.

> [!quote] Quote
> Excerpts or citations (`quote`, `cite`).

> [!question] Question
> Open questions or FAQs (`question`, `help`, `faq`).

## Collapsible and nested callouts

Add `+` after `[!type]` to make a callout collapsible and **open by default**, or `-` to make it **collapsed by default**:

```markdown
> [!question]- Click to reveal the answer
> Collapsible callouts hide extra details until a reader clicks the header.
```

> [!question]- Click to reveal the answer
> Collapsible callouts hide extra details until a reader clicks the header.

You can also nest callouts inside one another by adding an extra `>`:

> [!note] Outer callout
> Main explanation goes here.
>
> > [!tip]+ Nested detail
> > Additional detail inside the nested callout.
