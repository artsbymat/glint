# glint

Glint builds static sites from Markdown notes. It is a Rust port of
[Quartz](https://github.com/jackyzha0/quartz) built with
[rust-anything](https://crates.io/crates/rust-anything). The primary parity
baseline is the [Quartz documentation site](https://quartz.jzhao.xyz/) with
its default configuration. The upstream `docs` preset is the secondary
baseline. See the [parity results](parity/quartz/README.md#baseline-results) for
the remaining differences.

## Install Glint

Download the archive for your OS and processor from [GitHub Releases](https://github.com/artsbymat/quartz-rs/releases).
Extract it and run `./glint --version` on macOS or Linux, or `.\glint.exe --version` in PowerShell.
See the [installation guide](docs/content/start/installation.md) for archive names.

## Build from source

Install Rust, Git, Bash, Node.js 22.22 or later, and npm 10.9.2 or later. On a
fresh checkout, run:

```sh
bash parity/quartz/setup-quartz.sh
cargo build --locked --manifest-path rust/app/Cargo.toml --bin glint
cargo test --locked --manifest-path rust/app/Cargo.toml
```

Setup fetches the pinned Quartz revision and prepares the assets embedded in
the binary. The compiled CLI runs without Node.js.

Create and preview a site from a new directory:

```sh
mkdir my-site
cd my-site
/path/to/glint/rust/app/target/debug/glint create
/path/to/glint/rust/app/target/debug/glint build --serve
```

The setup wizard can start with a new note, copy an existing folder, or link a
folder in place. Use `glint create --no-interactive` to skip the prompts.

See [the parity guide](parity/quartz/README.md) for comparison commands, browser
checks, and how to update the upstream pin.

## Incremental builds

Run `glint build --cache-dir .glint-cache` to reuse a prior build across CLI
invocations. The output is a complete deploy directory. See the
[incremental builds guide](docs/incremental-builds.md) for GitHub Actions,
Vercel, Netlify, and Cloudflare Pages setup.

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
