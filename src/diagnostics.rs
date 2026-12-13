use crate::{ec::Ec, hardware::Hardware};
use anyhow::{ensure, Result};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::Duration;

pub(crate) fn stop_flag() -> Result<Arc<AtomicBool>> {
    let stop = Arc::new(AtomicBool::new(false));
    for signal in [signal_hook::consts::SIGINT, signal_hook::consts::SIGTERM] {
        signal_hook::flag::register(signal, Arc::clone(&stop))?;
    }
    Ok(stop)
}

fn sample(ec: &mut Ec) -> Result<(u8, u8, (u16, u16))> {
    let cpu = ec.temp_cpu()?;
    let gpu = ec.temp_gpu()?;
    let rpm = ec.fan_rpm()?;
    println!(
        "CPU={cpu}C GPU={gpu}C fan1={}RPM fan2={}RPM modes={:?} setpoints={:?}",
        rpm.0,
        rpm.1,
        ec.fan_modes()?,
        ec.fan_fixed_hw_speeds()?
    );
    Ok((cpu, gpu, rpm))
}

/// Read-only diagnostics for an exactly recognized model; does not enable EC writes.
pub fn diagnose() -> Result<()> {
    println!("Hardware: {:?}; read-only", Hardware::detect()?);
    let mut ec = Ec::open(false, false)?;
    sample(&mut ec)?;
    Ok(())
}

/// A bounded test of independent setpoints, with cleanup on errors, SIGINT and SIGTERM.
/// SIGKILL, kernel failures and power loss cannot run userspace cleanup.
pub fn test_fans() -> Result<()> {
    ensure!(
        Hardware::detect()? == Hardware::Aero16Ke5,
        "test is only for AERO 16 KE5 / FB12"
    );
    let stop = stop_flag()?;
    let mut ec = Ec::open(true, true)?;
    let result = (|| -> Result<()> {
        let (cpu, gpu, rpm) = sample(&mut ec)?;
        ensure!(
            (10..85).contains(&cpu) && gpu < 85,
            "temperatures unsuitable for this test"
        );
        ensure!(
            (500..10000).contains(&rpm.0) && (500..10000).contains(&rpm.1),
            "unexpected baseline RPM"
        );
        ensure!(
            !ec.fan_modes()?.2,
            "return to automatic mode before testing"
        );
        // Hardware values, not calibrated percentages. Test both asymmetries.
        let mut stages = Vec::new();
        for speeds in [(180, 115), (115, 180)] {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            println!("Testing independent setpoints: {speeds:?}");
            ec.set_fan_fixed_hw_speeds(speeds)?;
            ec.set_fan_modes((false, false, true))?;
            ensure!(
                ec.fan_fixed_hw_speeds()? == speeds && ec.fan_modes()?.2,
                "setpoint/mode readback failed"
            );
            let mut samples = Vec::new();
            for _ in 0..10 {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                std::thread::sleep(Duration::from_secs(1));
                let (cpu, gpu, rpm) = sample(&mut ec)?;
                ensure!(
                    cpu < 85 && gpu < 85 && rpm.0 > 500 && rpm.1 > 500,
                    "test aborted by thermal/RPM check"
                );
                samples.push(rpm);
            }
            if samples.len() == 10 {
                let last = &samples[5..];
                stages.push((
                    last.iter().map(|r| f64::from(r.0)).sum::<f64>() / 5.0,
                    last.iter().map(|r| f64::from(r.1)).sum::<f64>() / 5.0,
                ));
            }
        }
        if !stop.load(Ordering::Relaxed) {
            ensure!(stages.len() == 2, "incomplete test");
            ensure!(
                stages[0].0 > stages[1].0 * 1.15 && stages[1].1 > stages[0].1 * 1.15,
                "independent physical response not confirmed: stage means {stages:?}"
            );
            println!("Independent physical response confirmed: stage means {stages:?}");
        }
        Ok(())
    })();
    // Always restore before reporting an error. Drop retries if restoration fails.
    ec.restore()?;
    println!("Original mode and setpoints restored and verified.");
    sample(&mut ec)?;
    result
}
