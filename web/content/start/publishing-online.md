---
title: Publishing Online
description: Set baseUrl, handle subpaths and custom domains, and deploy your static site.
publish: true
tags:
  - getting-started
  - deployment
---

`glint build` writes static files to `public/`. Deploy that directory to a static host such as GitHub Pages, Cloudflare Pages, Netlify, or Vercel.

## Set your `baseUrl`

Before deploying, set `baseUrl` in `glint.config.yaml` to the domain (and optional subpath) where your site will live, **without** `https://`:

```yaml
configuration:
  pageTitle: Glint
  baseUrl: artsbymat.github.io/glint
```

Glint uses `baseUrl` to build canonical URLs, `sitemap.xml`, RSS feeds (`index.xml`), Open Graph social tags, and `CNAME` records.

> [!tip] Testing a subpath locally
> If your site is hosted under a subpath like `username.github.io/glint`, you can mirror that locally when previewing:
>
> ```sh
> glint build --serve --baseDir /glint
> ```

## Custom domains and `CNAME`

When the `cname` plugin is enabled (it is on by default) and your `baseUrl` is a custom domain without a subpath (for example `notes.example.com`), Glint automatically writes a `CNAME` file into `public/` for hosts like GitHub Pages.

## Deploying to GitHub Pages

You can publish from a GitHub Actions workflow by uploading the generated `public/` directory:

1. Ensure `baseUrl` in `glint.config.yaml` matches your GitHub Pages URL (for example `artsbymat.github.io/glint`).
2. Run `glint build` in CI. Add `--strict-links` to fail the build on a broken internal link.
   ```sh
   glint build -d content -c glint.config.yaml -o public --strict-links
   ```
3. Upload `public/` with `actions/upload-pages-artifact` and deploy with `actions/deploy-pages`.

## Pre-flight checklist

Before pushing a new build live, it helps to run:

- `glint info`. Verify which config file and plugins are active.
- `glint build --check-links`. Scan all internal wikilinks and embeds for typos or missing files.
- `glint build --no-og`. Skip Open Graph image generation during a local build.
