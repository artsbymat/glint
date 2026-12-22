# Incremental builds

Run the same Glint binary on each build and give it a dedicated cache directory:

```sh
glint build --cache-dir .glint-cache --output public
```

Ignore `.glint-cache/` in Git. Save and restore the whole directory between
builds and deploy only `public/`. Glint discovers the current inputs, hashes
their contents, and checks the previous snapshot. It reuses valid Markdown
state and output files, updates affected pages, and regenerates global indexes.
It writes a complete deploy directory and removes outputs for deleted inputs.
An empty cache works on the first build.

The log reports the cache decision and the counts of Markdown parses, transforms,
and page renders performed by the build. Configuration, asset inputs, effective
dates, and the Glint binary can affect reuse. Restoring a snapshot to a different
checkout path is supported. Use the same binary, OS, and timezone across runs.
Fetch the Git history needed for the dates you want published. If files use
checkout timestamps as dates, a fresh checkout can change their rendered output.

Glint reparses and re-encrypts password-protected notes on each build. It
omits their source metadata and page summaries from the snapshot. Other pages
can still use the cache.

Multilingual builds, link-checking builds, and builds with overlapping output paths
use the clean pipeline. A missing, incompatible, or damaged snapshot
also triggers a clean build. Keep caches within the project's trust boundary.
They can include parsed metadata from source notes and copies of generated
pages. Scope storage by project and target, and allow only trusted jobs to
update the production cache. Skip shared caching when untrusted builds can
read sensitive snapshots.

## GitHub Actions

Use the following steps after checkout and installation of a pinned Glint binary.
Set `fetch-depth: 0` on checkout if you use Git dates. This production example
restores and saves only for pushes to the repository's default branch. Use a
distinct prefix for each site or target in a monorepo.

```yaml
- name: Restore Glint snapshot
  id: glint-cache
  if: github.event_name == 'push' && github.ref_name == github.event.repository.default_branch
  uses: actions/cache/restore@v6
  with:
    path: .glint-cache
    key: glint-production-${{ runner.os }}-${{ runner.arch }}-${{ github.run_id }}-${{ github.run_attempt }}
    restore-keys: glint-production-${{ runner.os }}-${{ runner.arch }}-

- run: glint build --cache-dir .glint-cache --output public

- name: Save Glint snapshot
  if: github.event_name == 'push' && github.ref_name == github.event.repository.default_branch && hashFiles('.glint-cache/current.json') != ''
  uses: actions/cache/save@v6
  with:
    path: .glint-cache
    key: ${{ steps.glint-cache.outputs.cache-primary-key }}
```

GitHub can expose the default branch's caches to pull request jobs. For
sensitive content, use storage with access controls that enforce the intended
scope. See [GitHub dependency caching reference](https://docs.github.com/en/actions/reference/workflows-and-actions/dependency-caching) and [actions/cache](https://github.com/actions/cache).

## Vercel

Set the Build Command to `glint build --cache-dir .vercel/cache/glint --output public`
and the Output Directory to `public`. With Glint available on `PATH`, Vercel
restores `.vercel/cache` before the build and saves it after a successful build.
Use separate projects for targets that require cache isolation. Vercel can seed
a new preview branch from the production cache. See [Vercel build cache paths and scope](https://vercel.com/docs/deployments/troubleshoot-a-build#understanding-build-cache).

## Netlify

Add a local Build Plugin to restore before the build and save after a successful
build. This example enables cache persistence in Netlify's production context.

`netlify.toml`

```toml
[build]
  command = "glint build --cache-dir .glint-cache --output public"
  publish = "public"

[[plugins]]
  package = "./netlify/glint-cache"
```

`netlify/glint-cache/manifest.yml`

```yaml
name: glint-cache
```

`netlify/glint-cache/index.js`

```js
module.exports = {
  async onPreBuild({ utils }) {
    if (process.env.CONTEXT === "production") {
      await utils.cache.restore(".glint-cache");
    }
  },
  async onPostBuild({ utils }) {
    if (process.env.CONTEXT === "production") {
      await utils.cache.save(".glint-cache");
    }
  },
};
```

See the [Netlify Build Plugin development guide](https://docs.netlify.com/extend/develop-and-share/develop-build-plugins/) and the [Netlify cache API examples](https://www.npmjs.com/package/@netlify/cache-utils).

## Cloudflare Pages

Cloudflare Pages' managed build cache has a list of supported framework and
package manager paths. To use a Glint cache, run the GitHub Actions example
above and upload its `public/` directory to a Direct Upload project. With
Wrangler available on `PATH`, append this step. Configure the Cloudflare
credentials and project name in the GitHub environment.

```yaml
- name: Deploy to Cloudflare Pages
  if: github.event_name == 'push' && github.ref_name == github.event.repository.default_branch
  env:
    CLOUDFLARE_API_TOKEN: ${{ secrets.CLOUDFLARE_API_TOKEN }}
    CLOUDFLARE_ACCOUNT_ID: ${{ secrets.CLOUDFLARE_ACCOUNT_ID }}
    PAGES_PROJECT: ${{ vars.PAGES_PROJECT }}
  run: wrangler pages deploy public --project-name "$PAGES_PROJECT" --branch "$GITHUB_REF_NAME"
```

See [Pages build caching](https://developers.cloudflare.com/pages/configuration/build-caching/) and the [Pages Direct Upload guide](https://developers.cloudflare.com/pages/get-started/direct-upload/).

Pages Free allows 20,000 files per site. Count generated pages, OG images,
redirects, and static assets together when checking whether a 10,000-note site
fits. [Cloudflare Pages limits](https://developers.cloudflare.com/pages/platform/limits/#files)

## Other CI providers

Restore `.glint-cache/` into the runner's workspace, run `glint build` with
`--cache-dir .glint-cache`, then save that directory after success. A provider
without a configurable cache directory can use a private artifact or object
store. A cache transfer failure can be treated as a cache miss.

## Verify the cache

The PR workflow checks cached and clean output byte for byte across separate
workspace paths and CLI invocations. To measure the one-note edit on a
10,000-note synthetic site:

```sh
cargo build --release --locked --manifest-path rust/app/Cargo.toml --bin glint
python3 tests/incremental-cache.py rust/app/target/release/glint \
  --notes 10000 --edit-only
```

The measurement includes local cache verification and materialization. The
script also reports the size and time of a local snapshot copy. Remote transfer
time depends on the CI provider. The provider examples follow the linked
documentation and have not been exercised against hosted deployments.
