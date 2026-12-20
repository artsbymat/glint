use std::process::ExitCode;

fn main() -> ExitCode {
    glint::standalone_cli::execute(std::env::args_os())
}
