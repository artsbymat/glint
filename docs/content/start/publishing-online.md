---
title: Publishing Online
description: Deploy Glint to GitHub Pages, Vercel, Cloudflare Pages, or Docker.
publish: true
tags:
  - getting-started
  - deployment
---

Run the build from the directory containing `glint.config.yaml` and `content/`. By default, Glint writes the site to `public/`.

## Set the public URL

Set `configuration.baseUrl` to the final address, including the path if the site lives under one.

```yaml
configuration:
  baseUrl: https://example.com/docs
```

Glint uses this address for metadata, navigation, and the 404 page. Your host must also serve the files at that path. For example, `public/index.html` must be reachable at `https://example.com/docs/`. For a deployment at the domain root, use `https://example.com`.

For a build-specific URL, set `GLINT_BASE_URL` or pass `--base-url`. Glint checks the flag first, then the environment variable, then the config file. Build again if the public URL changes. To preview a subpath locally, run `glint build --serve --baseDir /docs`.

## Build on a hosted runner

For GitHub Pages, Vercel, or Cloudflare Pages, save this as `scripts/build-site.sh` in your Glint project. It downloads the latest Glint release for Linux x86-64, checks the archive against the release checksum, and builds the site. For a local build, use [[start/installation|your installed Glint binary]].

```bash
#!/usr/bin/env bash
set -euo pipefail

releases=https://github.com/artsbymat/glint/releases
latest=$(curl -fsSL -o /dev/null -w '%{url_effective}' "$releases/latest")
version=${latest##*/}
archive="glint-${version}-x86_64-unknown-linux-musl.tar.gz"
release="$releases/download/$version"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

(
  cd "$work"
  curl -fsSLO "$release/$archive"
  curl -fsSLO "$release/SHA256SUMS"
  sha256sum --check --ignore-missing SHA256SUMS
  tar -xzf "$archive" glint
)

"$work/glint" build "$@"
```

## GitHub Pages

In **Settings > Pages**, select **GitHub Actions** as the source. Save the following as `.github/workflows/pages.yml`. The example assumes your Glint project is at the repository root. For a project in `docs/`, set `working-directory: docs` on the build step and upload `docs/public`.

```yaml
name: Publish Glint
on:
  push:
    branches: [main]
  workflow_dispatch:

permissions:
  contents: read
  pages: write
  id-token: write

concurrency:
  group: github-pages
  cancel-in-progress: false

jobs:
  pages:
    runs-on: ubuntu-24.04
    environment:
      name: github-pages
      url: ${{ steps.deploy.outputs.page_url }}
    steps:
      - uses: actions/checkout@v7
        with:
          persist-credentials: false
      - uses: actions/configure-pages@v6
        id: pages
      - run: bash scripts/build-site.sh
        env:
          GLINT_BASE_URL: ${{ steps.pages.outputs.base_url }}
      - uses: actions/upload-pages-artifact@v5
        with:
          path: public
      - uses: actions/deploy-pages@v5
        id: deploy
```

GitHub supplies the repository subpath for project sites. Upload `public/` directly. For a custom domain, configure it in **Settings > Pages** and redeploy. See [GitHub Pages workflows](https://docs.github.com/en/pages/getting-started-with-github-pages/using-custom-workflows-with-github-pages).

## Vercel

Import the repository. Set **Root Directory** to the Glint project directory and **Framework Preset** to **Other**. Set `GLINT_BASE_URL` for the **Production** environment to your `*.vercel.app` address or custom domain.

Add `vercel.json` in the Glint project directory. `cleanUrls` lets generated files such as `about.html` open at `/about`. See the [Vercel project configuration](https://vercel.com/docs/project-configuration/vercel-json).

```json
{
  "buildCommand": "bash scripts/build-site.sh",
  "outputDirectory": "public",
  "cleanUrls": true
}
```

For a site at `/docs/`, use the [subpath build](#vercel-and-cloudflare-pages-under-a-subpath) below.

## Cloudflare Pages

In **Workers & Pages**, create a **Pages** project from your Git repository. Use these build settings.

| Setting                         | Value                                           |
| ------------------------------- | ----------------------------------------------- |
| Framework preset                | None                                            |
| Root directory                  | Directory containing `glint.config.yaml`        |
| Build command                   | `bash scripts/build-site.sh`                    |
| Build output directory          | `public`                                        |
| Production environment variable | `GLINT_BASE_URL=https://your-project.pages.dev` |

Use the custom domain in `GLINT_BASE_URL` if you have one. Pages serves extensionless HTML routes and uses Glint's `404.html` for missing pages. See [Cloudflare build configuration](https://developers.cloudflare.com/pages/configuration/build-configuration/) and [Serving Pages](https://developers.cloudflare.com/pages/configuration/serving-pages/).

## Vercel and Cloudflare Pages under a subpath

For `https://example.com/docs/`, set `GLINT_BASE_URL=https://example.com/docs`. Set the output directory to `dist` and replace the build command with the one below. On Vercel, keep `cleanUrls: true`.

```bash
bash scripts/build-site.sh -o dist/docs && cp dist/docs/404.html dist/404.html
```

Publish `dist/` so `dist/docs/index.html` is served at `/docs/`. This recipe gives the deployment a top-level 404 page. If an existing site already owns the domain, configure its router or reverse proxy to forward `/docs/` to the Glint deployment and preserve the `/docs` prefix.

## Docker with Nginx

Build the site on the host. For a local deployment at the root, run `glint build --base-url http://localhost:8080`. Use your public HTTPS address instead when deploying behind a TLS proxy.

Save this as `nginx.conf` next to `public/`. Nginx serves extensionless note URLs and returns HTTP 404 with Glint's 404 page. See [Nginx file routing](https://nginx.org/en/docs/http/ngx_http_core_module.html#try_files).

```nginx
server {
    listen 80;
    root /srv/site;
    index index.html;
    error_page 404 /404.html;

    location / {
        try_files $uri $uri.html $uri/ =404;
    }
}
```

```sh
docker run --rm -p 127.0.0.1:8080:80 \
  --mount "type=bind,src=$PWD/public,dst=/srv/site,readonly" \
  --mount "type=bind,src=$PWD/nginx.conf,dst=/etc/nginx/conf.d/default.conf,readonly" \
  nginx:alpine
```

For `http://localhost:8080/docs/`, build with `--base-url http://localhost:8080/docs`, mount `public/` at `/srv/site/docs`, and change the Nginx directive to `error_page 404 /docs/404.html;`. Point the production proxy at the container and preserve the `/docs` prefix.

## Verify the deployment

Open the homepage, reload a nested note at its extensionless URL, and visit a missing page under the same prefix. The missing page should return HTTP 404 and its home link should return to the site. Check `sitemap.xml` under the same prefix for the expected domain and path.
