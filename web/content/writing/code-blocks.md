---
title: Code Blocks & Highlighting
description: Render syntax-highlighted code blocks with titles, line numbers, line/word highlights, and inline code.
publish: true
tags:
  - writing
  - code
---

Glint highlights code blocks at build time in pure Rust using TextMate grammars and dual light/dark color palettes. Visitors get crisp colors immediately with no client-side highlighting delay, plus a built-in copy button.

## Fenced code blocks

Add the language name right after the opening triple backticks:

````markdown
```rust
fn greet(name: &str) {
    println!("Hello, {name}!");
}
```
````

```rust
fn greet(name: &str) {
    println!("Hello, {name}!");
}
```

## Titles, line numbers, and highlights

You can add optional metadata right after the language name:

- `title="path/to/file.rs"` — shows a filename header above the code block.
- `showLineNumbers` — displays line numbers starting at `1`, or `showLineNumbers{20}` to start at line `20`.
- `{1,3-5}` — highlights specific lines.
- `/word/` — highlights matching words inside the code block.

````markdown
```rust title="src/main.rs" showLineNumbers{10} {2} /greet/
fn main() {
    greet("Glint");
}
```
````

```rust title="src/main.rs" showLineNumbers{10} {2} /greet/
fn main() {
    greet("Glint");
}
```

## Inline highlighted code

To syntax-highlight a short inline snippet, append `{:lang}` inside backticks:

```markdown
Use `let site = "glint";{:rust}` in your snippet.
```

Rendered: Use `let site = "glint";{:rust}` in your snippet.

## Theme options

In `glint.config.yaml`, `syntax-highlighting` supports configuring light and dark palettes and background behavior:

```yaml
plugins:
  syntax-highlighting:
    theme:
      light: github-light
      dark: github-dark
    keepBackground: false
```

Disable build-time syntax highlighting entirely with `syntax-highlighting: false`.
