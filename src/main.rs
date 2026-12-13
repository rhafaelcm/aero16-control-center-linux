#![cfg(target_os = "linux")]
use anyhow::{bail, Error};

/// Runs the server.
/// See `--help` for diagnostics, bounded tests and model-specific opt-in.
pub fn main() -> Result<(), Error> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["--help"] || args == ["-h"] {
        println!(
            "a15kb [--replace] [--experimental-aero16-ke5]\n\
                  a15kb --diagnose\n\
                  a15kb --test-fans --experimental-aero16-ke5\n\n\
                  Diagnose is read-only. Test runs each fan separately and restores settings.\n\
                  Aero 16 support is limited to KE5 / P86VE / BIOS FB12."
        );
        return Ok(());
    }
    if args == ["--diagnose"] {
        return a15kb::diagnose();
    }
    if args == ["--test-fans", "--experimental-aero16-ke5"] {
        return a15kb::test_fans();
    }
    let mut cfg = a15kb::ServerCfg::default();
    for arg in args {
        match arg.as_str() {
            "--replace" => cfg.replace = true,
            "--experimental-aero16-ke5" => cfg.experimental_aero16 = true,
            _ => bail!("unknown argument: {arg}; see --help"),
        }
    }
    a15kb::run_server(&cfg)
}
