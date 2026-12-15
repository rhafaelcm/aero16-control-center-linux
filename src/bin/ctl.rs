use aero16_control_center_linux::{Client, FanMode, Percent, VERSION};
use anyhow::{bail, ensure, Result};
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["--version"] {
        println!("aero16ctl {VERSION}");
        return Ok(());
    }
    if args == ["--help"] {
        println!(
            "aero16ctl [status [--json]|quiet|normal|gaming|manual 0..100|check-updates|update]"
        );
        return Ok(());
    }
    if args == ["check-updates"] {
        println!(
            "{}",
            serde_json::to_string_pretty(&aero16_control_center_linux::updates::check_and_cache()?)?
        );
        return Ok(());
    }
    if args == ["update"] {
        match aero16_control_center_linux::updates::update()? {
            Some(version) => println!("Versão {version} instalada com sucesso."),
            None => println!("Você já está usando a versão mais recente."),
        }
        return Ok(());
    }
    let client = Client::new()?;
    match args.first().map(String::as_str).unwrap_or("status") {
        "status" if args.len() <= 2 => {
            ensure!(args.len() < 2 || args[1] == "--json", "Use status [--json]");
            let info = client.thermal_info()?;
            let mode = client.fan_mode()?;
            let name = match mode {
                Some(FanMode::Quiet) => "quiet",
                Some(FanMode::Normal) => "normal",
                Some(FanMode::Gaming) => "gaming",
                Some(FanMode::Fixed) => "manual",
                None => "unknown",
            };
            if args.get(1).is_some() {
                println!(
                    "{}",
                    serde_json::json!({"version": VERSION, "mode": name, "cpu": info.temp_cpu, "gpu": info.temp_gpu, "rpm1": info.fan_rpm.0, "rpm2": info.fan_rpm.1})
                );
            } else {
                println!(
                    "CPU: {} °C | GPU: {} °C\nFan 1: {} RPM | Fan 2: {} RPM\nMode: {name}",
                    info.temp_cpu, info.temp_gpu, info.fan_rpm.0, info.fan_rpm.1
                );
            }
        }
        "quiet" | "normal" | "gaming" if args.len() == 1 => {
            client.set_fan_mode(match args[0].as_str() {
                "quiet" => FanMode::Quiet,
                "normal" => FanMode::Normal,
                _ => FanMode::Gaming,
            })?
        }
        "manual" if args.len() == 2 => {
            let intensity: u8 = args[1].parse()?;
            ensure!(intensity <= 100, "Intensity must be between 0 and 100");
            let speed = 0.30 + 0.70 * f64::from(intensity) / 100.0;
            client.set_fixed_fan_speed(Percent::new(speed).expect("validated intensity"))?;
            client.set_fan_mode(FanMode::Fixed)?;
        }
        _ => bail!(
            "Usage: aero16ctl [status [--json]|quiet|normal|gaming|manual 0..100|check-updates|update]"
        ),
    }
    Ok(())
}
