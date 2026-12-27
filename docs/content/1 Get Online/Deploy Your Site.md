---
description: Put a Glint project online with GitHub Pages, Cloudflare Pages, Vercel or your own server.
aliases:
  - start/publishing-online
  - customize/incremental-builds
tags:
  - terminal
  - deploy
---

The preview works on your computer. Now you want an address that works on every computer, and you want it to update when you push a change.

If you used [[Publish from Obsidian]], this is already done for you.

![[Deploy Flow.excalidraw|static]]

## 1. Add the build script

The host needs Glint too. Save this as `scripts/build-site.sh` in your project. It downloads the latest release, compares it with the published checksum and builds the site.

```bash title="scripts/build-site.sh"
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

Then choose one host below.

## 2. GitHub Pages

Save this as `.github/workflows/pages.yml`:

```yaml title=".github/workflows/pages.yml"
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

Create an empty repository on GitHub. In **Settings → Pages**, set the source to **GitHub Actions**. Then push the project:

```sh
git init -b main
git add .
git commit -m "Start travel notes"
git remote add origin https://github.com/<your-name>/travel-notes.git
git push -u origin main
```

Open the **Actions** tab and wait for the green check. The site is at `https://<your-name>.github.io/travel-notes/`. The workflow passes that address to Glint, so you do not need to set it yourself.

From now on, publishing is a commit and a push.

## Cloudflare Pages

Create a Pages project from your repository in **Workers & Pages** and enter:

| Setting | Value |
| :--- | :--- |
| Framework preset | None |
| Build command | `bash scripts/build-site.sh` |
| Build output directory | `public` |
| Environment variable | `GLINT_BASE_URL=https://<project>.pages.dev` |

## Vercel

Add this file, import the repository and choose **Other** as the framework preset. Set `GLINT_BASE_URL` to your `vercel.app` address for the Production environment.

```json title="vercel.json"
{
  "buildCommand": "bash scripts/build-site.sh",
  "outputDirectory": "public",
  "cleanUrls": true
}
```

`cleanUrls` lets `kyoto.html` open at `/kyoto`.

## Your own server

Build with the public address and copy `public/` to the server:

```sh
glint build --base-url https://travel.example.com
```

Page addresses have no `.html` at the end, so the server has to look for the file. This works in Nginx:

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

## 3. Check the live site

Open the homepage. Then open a note inside a folder and reload it. Last, open an address that does not exist. You should see the site's own "not found" page with a link home.

## When the vault grows

After a year you have thousands of notes, and each build starts from zero. Give Glint a folder to remember its work:

```sh
glint build --cache-dir .glint-cache
```

The next build reuses pages that did not change. Add `.glint-cache/` to `.gitignore`. On GitHub Actions, replace the `run: bash scripts/build-site.sh` step with these three:

```yaml
- uses: actions/cache/restore@v6
  id: glint-cache
  with:
    path: .glint-cache
    key: glint-${{ runner.os }}-${{ github.run_id }}
    restore-keys: glint-${{ runner.os }}-

- run: bash scripts/build-site.sh --cache-dir .glint-cache
  env:
    GLINT_BASE_URL: ${{ steps.pages.outputs.base_url }}

- uses: actions/cache/save@v6
  with:
    path: .glint-cache
    key: ${{ steps.glint-cache.outputs.cache-primary-key }}
```

The cache holds copies of your pages. Do not share it with builds you do not trust.

Next: [[Write Your First Notes]].
