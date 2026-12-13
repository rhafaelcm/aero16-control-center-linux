fn main() -> anyhow::Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["--version"] {
        println!(
            "aero16-update-helper {}",
            aero16_control_center_linux::VERSION
        );
        return Ok(());
    }
    anyhow::ensure!(
        args.len() == 2 && args[0] == "--target-version",
        "Usage: aero16-update-helper --target-version VERSION"
    );
    aero16_control_center_linux::updates::install(&args[1])
}
