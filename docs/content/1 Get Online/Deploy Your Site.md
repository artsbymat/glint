---
description: Put a Glint project online with GitHub Pages, GitLab Pages, Cloudflare Workers or Pages, Netlify, Vercel or your own server.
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

Create an empty repository on GitHub. Open **Settings**, select **Pages** and set the source to **GitHub Actions**. Then push the project:

```sh
git init -b main
git add .
git commit -m "Start travel notes"
git remote add origin https://github.com/<your-name>/travel-notes.git
git push -u origin main
```

Open the **Actions** tab and wait for the green check. The site is at `https://<your-name>.github.io/travel-notes/`. The workflow passes that address to Glint, so you do not need to set it yourself.

From now on, publishing is a commit and a push.

## GitLab Pages

Save this as `.gitlab-ci.yml` next to `glint.config.yaml`. The job uses the x86-64 Linux release from the [build script](#1-add-the-build-script) and publishes `public/` on pushes to the default branch. This configuration uses GitLab 17.10 or later.

```yaml title=".gitlab-ci.yml"
publish-glint:
  stage: deploy
  image: debian:bookworm-slim
  before_script:
    - apt-get update && apt-get install -y --no-install-recommends ca-certificates curl
  script:
    - 'export GLINT_BASE_URL="${GLINT_BASE_URL:-${CI_PAGES_URL:?Enable GitLab Pages or set GLINT_BASE_URL}}"'
    - bash scripts/build-site.sh -o public
    - test -s public/index.html
  pages:
    publish: public
  rules:
    - if: '$CI_PIPELINE_SOURCE == "push" && $CI_COMMIT_BRANCH == $CI_DEFAULT_BRANCH'
```

Commit the CI configuration and build script, then push to your GitLab project's default branch. Once the pipeline succeeds, open **Deploy > Pages** to find the site URL.

Glint uses GitLab's `CI_PAGES_URL`, including any project subpath. To use a custom domain, set `GLINT_BASE_URL` to the public site address under **Settings > CI/CD > Variables**, then push again to rebuild. See the [GitLab Pages documentation](https://docs.gitlab.com/user/project/pages/).

## Cloudflare Workers

If **Set up your application** shows **Deploy command** and **Preview command**, you are creating a Worker. Wrangler reads the output directory from a file in your repository. If you see **Build output directory**, skip to [Cloudflare Pages](#cloudflare-pages).

Save `wrangler.jsonc` next to `glint.config.yaml`. Replace `travel-notes` with the **Project name** you plan to use in Cloudflare.

```json title="wrangler.jsonc"
{
  "name": "travel-notes",
  "compatibility_date": "2026-12-01",
  "assets": {
    "directory": "./public",
    "not_found_handling": "404-page"
  }
}
```

Commit and push both `wrangler.jsonc` and [the build script](#1-add-the-build-script). In **Workers & Pages**, connect your Git repository and fill in **Set up your application**.

| Setting | Value |
| :--- | :--- |
| Project name | `travel-notes` (use the same name as in `wrangler.jsonc`) |
| Build command | `bash scripts/build-site.sh` |
| Deploy command | `npx wrangler deploy` |
| Preview command | `npx wrangler preview` |
| Enable Preview builds | Turn on to preview changes on other branches |

Click **Deploy**. Glint builds the site in `public/`, then Wrangler uploads that folder. Open the address Cloudflare shows for your Worker.

Open **Settings**, select **Build** and set the build variable `GLINT_BASE_URL` to the production address, such as `https://travel-notes.<your-subdomain>.workers.dev` or your custom domain. Rebuild the site so Glint uses that address for absolute links.

See the Cloudflare [build settings](https://developers.cloudflare.com/workers/ci-cd/builds/configuration/) and [static site routing](https://developers.cloudflare.com/workers/static-assets/routing/static-site-generation/).

## Cloudflare Pages

Create a Pages project from your repository in **Workers & Pages** and enter:

| Setting | Value |
| :--- | :--- |
| Framework preset | None |
| Build command | `bash scripts/build-site.sh` |
| Build output directory | `public` |
| Environment variable | `GLINT_BASE_URL=https://<project>.pages.dev` |

## Netlify

Save `netlify.toml` next to `glint.config.yaml` in the root of your repository.

```toml title="netlify.toml"
[build]
  command = 'bash scripts/build-site.sh --base-url "$URL"'
  publish = "public"
```

Netlify sets `URL` to your main site address, such as `https://travel-notes.netlify.app`. If you connect a custom domain later, rebuild the site so Glint uses the new address for absolute links.

1. Commit and push `netlify.toml` and [the build script](#1-add-the-build-script).
2. In the Netlify team dashboard, select **Add new project** and import your repository from GitHub.
3. Choose your production branch, usually `main`. Check that the build command matches the one above and the publish directory is `public`.
4. Deploy the project. When the build finishes, open the site address shown in Netlify.

Each push to your production branch now rebuilds the site. You can change the [build settings](https://docs.netlify.com/build/configure-builds/file-based-configuration/) in `netlify.toml`.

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
