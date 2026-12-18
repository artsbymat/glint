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

Before deploying, set `baseUrl` in `glint.config.yaml` to the public address where your site will live. You can use a domain and optional subpath, or a complete HTTP(S) URL.

```yaml
configuration:
  pageTitle: Glint
  baseUrl: artsbymat.github.io/glint
```

Glint uses the public address for canonical URLs, `sitemap.xml`, RSS feeds (`index.xml`), Open Graph social tags, and `CNAME` records. It also uses the subpath for the 404 page and browser navigation. If you set `baseUrl: example.com/team/docs`, configure your host or reverse proxy to serve the contents of `public/` at `/team/docs`.

For a different deployment address, pass `glint build --base-url https://example.com/team/docs` or set `GLINT_BASE_URL` in the build environment. The command-line flag takes precedence over the environment variable, which takes precedence over the project config. A hosted preview can supply its own URL if it uses a different mount path.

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

1. Set `baseUrl` to your GitHub Pages URL, or set `GLINT_BASE_URL` in the build step from the `base_url` output of `actions/configure-pages`.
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
