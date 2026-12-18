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

## License and history

The project uses the [MIT License](LICENSE). Third-party notices are kept with
the relevant code and assets. Initial commit dates reflect a reconstructed
development history.
