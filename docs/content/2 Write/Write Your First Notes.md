---
description: Connect notes with links, reuse text with embeds and mark the parts readers should not miss.
aliases:
  - writing/index
  - writing/markdown
  - writing/links-and-embeds
  - writing/frontmatter
  - writing/callouts
  - writing/code-blocks
  - writing/math-and-diagrams
tags:
  - writing
---

You start with two loose notes: one about Kyoto, one about food. On paper they would stay separate. On the site, a reader should get from one to the other in a click.

## Name the note

The file name is the title. `Packing List.md` becomes a page called **Packing List**, so you do not have to repeat it inside the note.

Add a short description at the top. Search engines and link previews use it.

```markdown title="content/Notes/Packing List.md"
---
description: One bag, carried on.
tags:
  - travel/planning
---

One bag, carried on.
```

The tag gets its own page with every note that uses it. The slash puts `planning` under `travel`.

## Link two notes

Type the name of the other note between double brackets. This line is in [[Kyoto]]:

```markdown
Start with the notes in [[Street Food#Kyoto]].
```

`#Kyoto` jumps to that heading. Hold the pointer over [[Street Food#Kyoto]] to see the preview that readers get.

The link also works backwards. Open [[Street Food]] and look at **Backlinks**: Kyoto is there, although you never wrote that link in the food note.

To show other words, add them after a bar: `[[Packing List|what to bring]]`.

## Reuse a note

You want the packing list on this page without a second copy to maintain. Put `!` in front of the link:

```markdown
![[Packing List]]
```

This is the result. Change the original and every copy changes with it.

![[Packing List]]

Images work the same way. `![[kyoto.png|400]]` shows a picture 400 pixels wide.

To let readers click a picture and see it larger, turn on the lightbox:

```yaml title="glint.config.yaml"
configuration:
  assets:
    lightbox: true
```

Pictures that are links still open their link.

## Mark what matters

The tip in the packing list is a callout. It starts with a type in square brackets:

```markdown
> [!tip] Keep the adapter on top
> It is the first thing you need when you arrive.
```

Use `warning` for things that can go wrong. Add `-` after the bracket, as in `[!tip]-`, to keep it closed until a reader opens it.

## Leave a note to yourself

Text between `%%` marks stays out of the website:

```markdown
Book the inn by May. %%ask Dina for the phone number%%
```

It stays in the Markdown file, so in a public repository people can still find it there.

Next: [[Plan a Trip with Canvas and Bases]].
