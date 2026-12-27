---
description: Add a new part to the homepage with a small local plugin.
tags:
  - customize
  - components
---

You want a line on the homepage that says where you go next. No built-in part does that, so you make one.

## 1. Create it

```sh
glint plugin create banner --widget
```

This makes the folder `plugins/banner/`. Three of its files matter here.

`widget.html` is what readers see. Replace its content:

```html title="plugins/banner/widget.html"
<aside class="travel-banner">{{options.message}}</aside>
```

`style.scss` is how it looks:

```scss title="plugins/banner/style.scss"
.travel-banner {
  margin-bottom: 1.5rem;
  padding: 0.75rem 1rem;
  border-left: 4px solid var(--secondary);
  background: var(--highlight);
}
```

`plugin.yaml` describes the plugin and has a default `message`. You can leave it as it is.

## 2. Turn it on

```yaml title="glint.config.yaml"
plugins:
  ./plugins/banner:
    message: Next stop is Yogyakarta in March.
    layout:
      position: beforeBody
      condition: index
```

`beforeBody` puts it above the text, and `condition: index` keeps it on the homepage. The regions are the ones from [[Arrange the Layout]].

## 3. Look at it

![[widget-banner-on-homepage.webp]]

This picture also has the theme from [[Change the Theme]] and the recent notes from [[Configure Your Site]].

When you get to Yogyakarta, change `message` in the settings. The HTML stays the same.

Next: [[Change Notes During the Build]].
