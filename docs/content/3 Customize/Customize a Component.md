---
description: Take the HTML of the footer, change it and go back if you do not like it.
aliases:
  - customize/markup-and-widgets
tags:
  - customize
  - components
---

The footer settings change words and links. You want a different footer: one sentence, and a link back to the first page. For that you need its HTML.

![[Component Override.excalidraw|static]]

## 1. Find the component

```sh
glint component list
```

The list shows every part you can change and whether you already have your own copy.

## 2. Take a copy

```sh
glint component eject footer --html
```

Glint writes `components/footer/template.html`:

```html
{{{open}}}{{{content}}}{{{close}}}
```

These three slots are the original footer: the opening tag, what is inside, and the closing tag. If you only want to add something around it, keep them and write next to them.

## 3. Write your own

Replace the line with this:

```html title="components/footer/template.html"
<footer class="travel-footer">
  <p>{{siteTitle}} is written on trains.</p>
  <p><a href="{{homeHref}}">Back to the first page</a></p>
</footer>
```

`{{siteTitle}}` is the title from your settings. `{{homeHref}}` is the way home from the current page. Run `glint build --serve` to see it:

![[component-custom-footer.webp]]

## Change the style or the script

The same command copies the other files of a component:

```sh
glint component eject explorer --style
glint component eject graph --script
```

You get `components/explorer/style.scss` and `components/graph/script.js`. Your copy stays as it is when you update Glint. After an update, compare it with a fresh copy if something looks wrong.

> [!warning] Keep the class names in interactive parts
> Search, Explorer and the graph find their buttons and lists by class name. In those templates, keep `{{{open}}}`, `{{{content}}}` and `{{{close}}}` and add your HTML around them.

## Go back

```sh
glint component reset footer
```

Glint moves your version to `.glint/backups/` and uses the original again.

Next: [[Build a Widget]].
