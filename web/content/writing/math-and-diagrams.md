---
title: Math & Diagrams
description: Write LaTeX equations with KaTeX and draw flowcharts, sequence diagrams, and graphs with Mermaid.
publish: true
tags:
  - writing
---

Glint supports both mathematical notation (rendered at build time in pure Rust) and diagrams written directly inside Markdown code blocks.

## LaTeX math

Wrap inline math in single dollar signs `$...$`:

```markdown
Euler's identity is $e^{i\pi} + 1 = 0$.
```

Euler's identity is $e^{i\pi} + 1 = 0$.

Wrap display equations in double dollar signs `$$...$$`:

```markdown
$$
\int_{0}^{\infty} e^{-x^2}\,dx = \frac{\sqrt{\pi}}{2}
$$
```

$$
\int_{0}^{\infty} e^{-x^2}\,dx = \frac{\sqrt{\pi}}{2}
$$

### Math options in `glint.config.yaml`

You can add custom LaTeX macros or adjust KaTeX output in `glint.config.yaml`:

```yaml
plugins:
  latex:
    renderEngine: katex
    customMacros:
      "\\RR": "\\mathbb{R}"
```

Disable math rendering with `latex: false`.

## Mermaid diagrams

Create flowcharts, sequence diagrams, state machines, and entity diagrams using a `mermaid` fenced code block:

````markdown
```mermaid
flowchart LR
  Notes["Markdown Notes"] --> Build["glint build"]
  Config["glint.config.yaml"] --> Build
  Build --> Site["Static public/ Site"]
```
````

```mermaid
flowchart LR
  Notes["Markdown Notes"] --> Build["glint build"]
  Config["glint.config.yaml"] --> Build
  Build --> Site["Static public/ Site"]
```

Mermaid diagrams automatically adapt to light and dark mode on the page.
