# glint

Glint is a Rust static site generator for Markdown notes and digital gardens.
It publishes complete static sites with navigation, search, and social previews.

## Install Glint

Download the archive for your OS and processor from [GitHub Releases](https://github.com/artsbymat/glint/releases).
Extract it and run `./glint --version` on macOS or Linux, or `.\glint.exe --version` in PowerShell.
See the [terminal guide](docs/content/1%20Get%20Online/Set%20Up%20from%20the%20Terminal.md) for archive names.

## Build from source

Install the stable Rust toolchain and a C toolchain for native dependencies.
On a fresh checkout, run:

```sh
cargo build --locked --manifest-path rust/app/Cargo.toml --bin glint
cargo test --locked --manifest-path rust/app/Cargo.toml
```

The source tree includes the assets embedded in the binary. Cargo can build and
test Glint directly.

Create and preview a site from a new directory:

```sh
mkdir my-site
cd my-site
/path/to/glint/rust/app/target/debug/glint create
/path/to/glint/rust/app/target/debug/glint build --serve
```

The setup wizard can start with a new note, copy an existing folder, or link a
folder in place. Use `glint create --no-interactive` to skip the prompts.
By default the generated configuration inherits plugin and layout settings
and records the publishing choice. Use `glint create --full` to list plugin
switches and layout settings. New projects start with analytics off.

Run `glint config validate` to check the project without building it.
Use `glint config validate -c path/to/glint.config.yaml` for a specific file.
`glint config defaults` prints the full starter template and
`glint config schema` prints JSON Schema for editor completion. The schema
covers starter settings, plugin switches and built-in option hints. See the
[plugin settings index](docs/content/3%20Customize/Plugin%20Settings.md).
Build the site to check content-dependent settings and local plugins.

Use `glint config show` to inspect resolved settings and publication rules.
For a project using a plugin list, run `glint config migrate --dry-run`
to see how a mapping would affect plugin order, options and layout.
Both commands accept `-c FILE` and print redacted YAML without writing
project files. See [the migration guide](docs/content/3%20Customize/Configure%20Your%20Site.md#preview-a-plugin-migration)
before changing an existing project.

The [baseline inventory](rust/app/baseline/README.md) records asset provenance and
third-party notices.
See the [architecture decisions](ARCHITECTURE.md) and [open work](ROADMAP.md).

## Color palettes

Set `configuration.theme.name` in `glint.config.yaml` to `default`, `catppuccin`,
`nord` or `tokyo-night`. All four share the same layout, fonts and controls.
The [theme guide](docs/content/3%20Customize/Change%20the%20Theme.md) covers
light and dark colors and local overrides.

## Incremental builds

Run `glint build --cache-dir .glint-cache` to reuse a prior build across CLI
invocations. The output is a complete deploy directory. See the
[deploy guide](docs/content/1%20Get%20Online/Deploy%20Your%20Site.md) for GitHub Pages,
[GitLab Pages](docs/content/1%20Get%20Online/Deploy%20Your%20Site.md#gitlab-pages), and other hosts.

## Publish translations

Enable multilingual publishing in `glint.config.yaml` under `configuration`:

```yaml
configuration:
  multilingual:
    defaultLanguage: id
    languages:
      - { code: id, locale: id-ID, label: Bahasa Indonesia }
      - { code: en, locale: en-US, label: English }
```

Keep default-language notes at their existing paths. Put additional languages
in top-level folders named by their codes, such as `content/en/`. Use
`content/index.md` for the default home and `content/en/index.md` for the
English home.

Give translations the same `translationKey` in Markdown frontmatter. For
example, `content/guide/install.md` and `content/en/manual/setup.md` can both
use `translationKey: installation`. A translation key can appear once per
language. Notes without a key still publish.

Glint shows a language switcher when the current note has published
translations. Search, Explorer, and tag pages follow the current language.
Set `configuration.baseUrl` to the site's public URL so the canonical and
alternate links point to the deployed site. See the
[multilingual fixture](fixtures/multilingual/) for a complete example.

## License and history

The project uses the [MIT License](LICENSE). Third-party notices are kept with
the relevant code and assets. Initial commit dates reflect a reconstructed
development history.

## Link prefetch

By default Glint fetches local HTML on keyboard focus or after 65 ms of
hover. Set `configuration.prefetch` to `false` or `"off"` to disable it,
or `viewport` to also fetch visible links. The default mode is `hover`.
Data saving and slow 2G connections suppress speculative requests.

## Upgrading an existing garden

Run `glint config migrate --dry-run` from the project directory before
building a project that uses plugin lists or prefixed names. Review the
preview, especially publication filters and omitted plugins. Apply the
mapping manually, then run `glint config validate` and `glint config show`.
Use `glint config schema` for editor settings and `glint create --full`
for a new project with an annotated configuration.

Convert Sass expressions, imports and mixins to native CSS. Put project
rules in `assets/styles/custom.css` and additive component rules in
`components/<name>/style.css`. The default theme ships in the binary.
See the [migration table and semantic colors](ARCHITECTURE.md#styles-and-themes)
before updating custom themes. Check both color modes and review the
generated site before publishing.
