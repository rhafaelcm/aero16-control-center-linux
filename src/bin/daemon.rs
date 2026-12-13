#![cfg(target_os = "linux")]
use anyhow::{bail, Error};

/// Runs the server.
/// See `--help` for diagnostics, bounded tests and model-specific opt-in.
pub fn main() -> Result<(), Error> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["--version"] {
        println!(
            "aero16-control-centerd {}",
            aero16_control_center_linux::VERSION
        );
        return Ok(());
    }
    if args == ["--check-hardware"] {
        if let Err(error) = aero16_control_center_linux::check_hardware() {
            eprintln!("{error:#}");
            std::process::exit(1);
        }
        return Ok(());
    }
    if args == ["--help"] || args == ["-h"] {
        println!(
            "aero16-control-centerd [--replace] [--experimental-aero16-ke5]\n\
                  aero16-control-centerd --diagnose\n\
                  aero16-control-centerd --test-fans --experimental-aero16-ke5\n\n\
                  Diagnose is read-only. Test runs each fan separately and restores settings.\n\
                  Aero 16 support is limited to KE5 / P86VE / BIOS FB12."
        );
        return Ok(());
    }
    if args == ["--diagnose"] {
        return aero16_control_center_linux::diagnose();
    }
    if args == ["--test-fans", "--experimental-aero16-ke5"] {
        return aero16_control_center_linux::test_fans();
    }
    let mut cfg = aero16_control_center_linux::ServerCfg::default();
    for arg in args {
        match arg.as_str() {
            "--replace" => cfg.replace = true,
            "--experimental-aero16-ke5" => cfg.experimental_aero16 = true,
            _ => bail!("unknown argument: {arg}; see --help"),
        }
    }
    aero16_control_center_linux::run_server(&cfg)
}
