# Working on glint

The primary target is the original Quartz public documentation site built with
the default configuration. The `docs` preset is the secondary baseline. Use the
revision in `parity/quartz/quartz.env` and follow the
[parity workflow](parity/quartz/README.md).

## Rust changes

- Put CLI and site generation changes in `rust/app`. Keep ported unit logic in
  `rust/<unit>-rs/src/port.rs` and keep generated bindings in sync with
  `rust-anything`.
- Keep changes small and preserve CLI behavior, output paths, ordering, and
  error handling. Validate input at the boundary and return contextual errors.
  Avoid panics on user input and avoid unsafe code.
- Prefer the standard library and existing project types. Use comments for
  invariants or compatibility decisions the code cannot express. Write all
  documentation, comments, messages, and new fixtures in English.
- Check formatting and run the Rust tests. For parity work, add or update a
  focused synthetic input, compare against upstream, and report the relevant
  output or browser differences. Keep intentionally accepted differences
  explicit and obtain approval before changing a parity threshold.

## Repository boundaries

- Keep fetched upstream sources, official docs, generated assets, browser
  output, recordings, and build caches in the ignored paths used by setup.
- Use synthetic fixtures. Review staged filenames, file contents, commit
  messages, and configuration for personal identifiers, credentials, and
  machine-specific paths before committing.
