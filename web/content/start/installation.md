---
title: Installation
description: Build the glint CLI from source and verify your environment.
publish: true
tags:
  - getting-started
---

Once compiled, **Glint** runs as a single standalone binary with **no Node.js dependency at runtime**. You only need build tools if you are compiling `glint` from source.

## Option 1: Use an existing `glint` binary

If you already have a compiled `glint` executable on your machine, place it somewhere in your `PATH` (or call it directly by path) and check that it runs:

```sh
glint --version
```

You can also inspect your environment and active configuration anytime with:

```sh
glint info
```

## Option 2: Build from source

### Prerequisites

To compile Glint from source on a fresh checkout, make sure you have:

- **Rust** (stable toolchain with `cargo`)
- **Git** and **Bash**
- **Node.js 22.22+** and **npm 10.9.2+** _(used only once during setup to bundle embedded front-end assets)_

### Setup and compile

Clone the repository, prepare the embedded asset pack, and build the binary:

```sh
bash rust/setup-quartz.sh
cargo build --locked --manifest-path rust/app/Cargo.toml --bin glint
```

For an optimized release binary, add `--release`:

```sh
cargo build --release --locked --manifest-path rust/app/Cargo.toml --bin glint
```

The compiled executable will be at:

- Debug build: `rust/app/target/debug/glint`
- Release build: `rust/app/target/release/glint`

> [!note] Why does setup need Node.js if Glint doesn't?
> `setup-quartz.sh` prepares and bundles the browser scripts, styles, and locale assets that get compiled directly inside the `glint` binary. After that build finishes, you can copy and run `glint` on any machine without Node.js installed.

### Verify the build

Run the built-in test suite or check CLI help:

```sh
cargo test --locked --manifest-path rust/app/Cargo.toml
./rust/app/target/release/glint --help
```

## Next step

Head over to [[quick-start|Quick Start]] to initialize your first site.
