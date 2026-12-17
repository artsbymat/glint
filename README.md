# glint

glint is a Rust port of [Quartz](https://github.com/jackyzha0/quartz) built
with [rust-anything](https://crates.io/crates/rust-anything). Its primary goal
is parity with the [original Quartz documentation site](https://quartz.jzhao.xyz/)
under Quartz's default configuration. The upstream `docs` preset is a secondary
baseline. Full parity is in progress.

## Install Glint

Download the archive for your OS and processor from [GitHub Releases](https://github.com/artsbymat/quartz-rs/releases).
Extract it and run `./glint --version` on macOS or Linux, or `.\glint.exe --version` in PowerShell.
See the [installation guide](web/content/start/installation.md) for archive names.

## Build from source

Install Rust, Git, Bash, Node.js 22.22 or later, and npm 10.9.2 or later. On a
fresh checkout, run:

```sh
bash rust/setup-quartz.sh
cargo build --locked --manifest-path rust/app/Cargo.toml --bin glint
cargo test --locked --manifest-path rust/app/Cargo.toml
```

Setup fetches the pinned Quartz revision and generates the assets the Rust
build embeds. The compiled CLI runs without Node.js. To start a site:

```sh
mkdir my-site
cd my-site
/path/to/glint/rust/app/target/debug/glint create
/path/to/glint/rust/app/target/debug/glint build --serve
```

Run `glint create` to start with a new note, copy an
existing folder, or link a folder in place. The wizard shows the destination
and asks for the source path when you choose copy or symlink. Use
`glint create --no-interactive` for unattended setup.

See [the parity guide](rust/DOCS-PARITY.md) for comparison commands, browser
checks, and how to update the upstream pin.

## License and history

The project uses the [MIT License](LICENSE). Third-party notices are kept with
the relevant code and assets. Initial commit dates reflect a reconstructed
development history.
