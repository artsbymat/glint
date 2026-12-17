use std::process::ExitCode;

fn main() -> ExitCode {
    quartz_fixture::standalone_cli::execute(std::env::args_os())
}
