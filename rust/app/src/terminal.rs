//! Human-readable output is opt-in by destination. Keep redirected streams stable.
use std::{
    env,
    fmt::Display,
    io::{self, IsTerminal},
};

pub fn plain() -> bool {
    env::var_os("CI").is_some() || env::var_os("TERM").is_some_and(|v| v == "dumb")
}
pub fn out() -> bool {
    io::stdout().is_terminal() && !plain()
}
pub fn err() -> bool {
    io::stderr().is_terminal() && !plain()
}

pub fn paint(code: &str, value: impl Display) -> String {
    if env::var_os("NO_COLOR").is_some() {
        value.to_string()
    } else {
        format!("\x1b[{code}m{value}\x1b[0m")
    }
}
pub fn heading() -> String {
    format!(
        "  {} v{}",
        paint("1;36", "glint"),
        env!("CARGO_PKG_VERSION")
    )
}
pub fn row(label: &str, value: impl Display) {
    println!("    {}  {value}", paint("2", format_args!("{label:<16}")));
}
pub fn success(message: impl Display) {
    if out() {
        println!("  {} {message}", paint("32", "✓"));
    } else {
        println!("{message}");
    }
}
pub fn warning(message: impl Display) {
    if err() {
        eprintln!("  {} {message}", paint("33", "Warning:"));
    } else {
        eprintln!("Warning: {message}");
    }
}
