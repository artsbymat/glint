---
title: Installation
description: Download Glint for Windows, macOS, or Linux, or build it from source.
publish: true
tags:
  - getting-started
---

## Option 1: Download Glint

Open [GitHub Releases](https://github.com/artsbymat/quartz-rs/releases) and choose the archive for your machine under the release's **Assets**. Replace `<version>` with the release version, such as `0.1.0`.

| System  | Processor          | Archive                                              |
| :------ | :----------------- | :--------------------------------------------------- |
| Windows | x64 (Intel or AMD) | `glint-v<version>-x86_64-pc-windows-msvc.zip`        |
| Windows | ARM64              | `glint-v<version>-aarch64-pc-windows-msvc.zip`       |
| macOS   | Intel              | `glint-v<version>-x86_64-apple-darwin.tar.gz`        |
| macOS   | Apple Silicon      | `glint-v<version>-aarch64-apple-darwin.tar.gz`       |
| Linux   | x64 (Intel or AMD) | `glint-v<version>-x86_64-unknown-linux-musl.tar.gz`  |
| Linux   | ARM64              | `glint-v<version>-aarch64-unknown-linux-musl.tar.gz` |

Check **Settings → System → About** on Windows, **About This Mac** on macOS, or run `uname -m` on Linux to identify your processor. Linux reports `x86_64` for x64 or `aarch64` for ARM64.

Extract the archive, open a terminal in that folder, and check the executable:

- **Windows (PowerShell)**. `.\glint.exe --version`.
- **macOS and Linux**. `./glint --version`.

Glint runs without Rust or Node.js installed. To use `glint` from any folder, place the executable in a directory on your `PATH`. The release includes a `SHA256SUMS` file for verifying the downloaded archive.

The release workflow tests Windows Server 2025 x64, Windows 11 ARM64, macOS 15 on Intel and Apple Silicon, and Ubuntu 24.04 and Alpine 3.23 on both Linux architectures. See the release workflow logs for the exact runner versions used to test a given release.

## Option 2: Build from source

### Prerequisites

To compile Glint from source on a fresh checkout, make sure you have:

- **Rust** (stable toolchain with `cargo`)
- **Git** and **Bash**
- **Node.js 22.22+** and **npm 10.9.2+** (used by the setup script)

### Setup and compile

Clone the repository, prepare the embedded asset pack, and build the binary:

```sh
bash parity/quartz/setup-quartz.sh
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
> `setup-quartz.sh` prepares the browser scripts, styles, and locale files embedded in the binary. The compiled binary runs on a compatible OS and architecture without Node.js.

### Verify the build

Run the built-in test suite or check CLI help:

```sh
cargo test --locked --manifest-path rust/app/Cargo.toml
./rust/app/target/release/glint --help
```

## Next step

Head over to [[quick-start|Quick Start]] to initialize your first site.
