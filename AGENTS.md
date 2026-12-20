# Working on Glint

Glint builds from the Rust workspace and its checked-in baseline. Use
`glint.config.yaml` and synthetic fixtures under `fixtures/` to validate changes.

- Put CLI and site generation changes in `rust/app` and keep unit logic in
  `rust/<unit>-rs/src/port.rs`.
- Preserve existing CLI behavior and output paths unless the task changes them.
  Validate inputs at the boundary and return contextual errors.
- Use English in code, documentation, and fixtures. Run Cargo formatting and
  tests before completing Rust changes.
- Keep generated sites, browser captures, caches, and external checkouts
  outside tracked files. Preserve the notices for adopted baseline assets.
- Review staged files, content, and commit messages for credentials, personal
  identifiers, and machine-specific paths.
