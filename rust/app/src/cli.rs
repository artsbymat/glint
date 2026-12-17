use std::ffi::OsString;

use clap::{Arg, Command, value_parser};

/// The command `units::dispatch` gets when argv names no subcommand.
pub const ROOT: &str = "quartz-fixture";

fn rest() -> Arg {
    Arg::new("args")
        .num_args(0..)
        .trailing_var_arg(true)
        .allow_hyphen_values(true)
        .value_parser(value_parser!(OsString))
}

/// Routes argv to a command. Anything this parser rejects runs the original, so it never
/// has to match every way the original accepts its arguments.
pub fn command() -> Command {
    Command::new(ROOT)
        .disable_help_flag(true)
        .disable_version_flag(true)
        .disable_help_subcommand(true)
        .args_conflicts_with_subcommands(true)
        .arg(rest())
        .subcommand(
            Command::new("build")
                .disable_help_flag(true)
                .arg(
                    Arg::new("serve")
                        .long("serve")
                        .action(clap::ArgAction::SetTrue),
                )
                .arg(
                    Arg::new("watch")
                        .long("watch")
                        .action(clap::ArgAction::SetTrue),
                )
                .arg(
                    Arg::new("port")
                        .long("port")
                        .value_parser(value_parser!(u16))
                        .default_value("8080"),
                )
                .arg(
                    Arg::new("wsPort")
                        .long("wsPort")
                        .value_parser(value_parser!(u16))
                        .default_value("3001"),
                )
                .arg(Arg::new("baseDir").long("baseDir").default_value(""))
                .arg(
                    Arg::new("remoteDevHost")
                        .long("remoteDevHost")
                        .default_value(""),
                )
                .arg(
                    Arg::new("output")
                        .long("output")
                        .short('o')
                        .value_parser(clap::builder::NonEmptyStringValueParser::new())
                        .default_value("public"),
                ),
        )
}

#[test]
fn build_flags() {
    let m = command()
        .try_get_matches_from([
            "quartz",
            "build",
            "--serve",
            "--port",
            "8000",
            "--wsPort",
            "3456",
            "--baseDir",
            "/blog",
            "-o",
            "site",
            "--watch",
            "--remoteDevHost",
            "dev.test",
        ])
        .unwrap();
    let b = m.subcommand_matches("build").unwrap();
    assert!(b.get_flag("serve") && b.get_flag("watch"));
    assert_eq!(b.get_one::<u16>("port"), Some(&8000));
    assert_eq!(b.get_one::<u16>("wsPort"), Some(&3456));
    for (k, v) in [
        ("baseDir", "/blog"),
        ("output", "site"),
        ("remoteDevHost", "dev.test"),
    ] {
        assert_eq!(b.get_one::<String>(k).unwrap(), v);
    }
    let m = command().try_get_matches_from(["quartz", "build"]).unwrap();
    let b = m.subcommand_matches("build").unwrap();
    assert!(!b.get_flag("serve") && !b.get_flag("watch"));
    assert_eq!(b.get_one::<u16>("port"), Some(&8080));
    assert_eq!(b.get_one::<u16>("wsPort"), Some(&3001));
    assert_eq!(b.get_one::<String>("output").unwrap(), "public");
}
