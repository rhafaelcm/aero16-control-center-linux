use super::*;
use anyhow::Context;
use dbus::blocking::Connection;
use dbus::channel::MatchingReceiver;
use dbus::message::MatchRule;
use dbus_crossroads::Crossroads;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

#[allow(clippy::type_complexity)]
mod server_generated {
    include! { concat!(env!("OUT_DIR"), "/server_generated.rs") }
}

/// The configuration for the aero16-control-centerd server.
#[derive(Debug, Default)]
pub struct ServerCfg {
    /// Whether to replace the existing service, if one exists.
    pub replace: bool,
    /// Opt in to the exactly matched Aero 16 KE5 / P86VE / FB12 profile.
    pub experimental_aero16: bool,
}

/// Runs the aero16-control-centerd server with the configuration given by `cfg`.
pub fn run_server(cfg: &ServerCfg) -> Result<(), anyhow::Error> {
    // Set up our controller
    let stop = diagnostics::stop_flag()?;
    let controller = Controller::new(cfg.experimental_aero16)?;
    let monitor = Arc::clone(&controller.ec);

    // Connect to the system bus & grab the name
    // If we can't grab it, just error out, don't stall in the queue
    let cxn = Connection::new_system().context("couldn't connect to system bus")?;
    cxn.request_name(BUS_NAME, true, cfg.replace, true)
        .context("couldn't obtain bus name")?;

    // Set up our D-Bus object
    let mut cr = Crossroads::new();
    let token =
        server_generated::register_io_github_rhafaelcm_aero16_control_center_linux_controller1(
            &mut cr,
        );
    cr.insert(
        "/io/github/rhafaelcm/Aero16ControlCenterLinux/Controller1",
        &[token],
        controller,
    );

    // Let's go!
    eprintln!("[info] server started");
    cxn.start_receive(
        MatchRule::new_method_call(),
        Box::new(move |msg, conn| {
            if let Err(()) = cr.handle_message(msg, conn) {
                eprintln!("[warn] couldn't handle D-Bus message");
            }
            true
        }),
    );
    let mut last_check = std::time::Instant::now();
    while !stop.load(Ordering::Relaxed) {
        cxn.process(Duration::from_millis(500))?;
        if cfg.experimental_aero16 && last_check.elapsed() >= Duration::from_secs(1) {
            let mut ec = monitor.lock().unwrap();
            let healthy = (|| -> Result<bool, ec::EcError> {
                if !ec.fan_modes()?.2 {
                    return Ok(true);
                }
                Ok((1..90).contains(&ec.temp_cpu()?) && ec.temp_gpu()? < 90)
            })();
            if !matches!(healthy, Ok(true)) {
                eprintln!(
                    "[error] manual-mode thermal check failed; returning control to firmware"
                );
                ec.emergency_auto()?;
            }
            last_check = std::time::Instant::now();
        }
    }
    // Drop the callback and controller now, restoring Aero 16 settings.
    drop(cxn);
    monitor.lock().unwrap().restore()?;
    eprintln!("[info] server stopped");
    Ok(())
}

/// A D-Bus compatible, high-level wrapper around the raw embedded controller
struct Controller {
    ec: Arc<Mutex<ec::Ec>>,
}
impl Controller {
    /// Creates a new D-Bus controller if possible.
    pub fn new(experimental_aero16: bool) -> Result<Self, anyhow::Error> {
        let ec = ec::Ec::open(true, experimental_aero16)
            .context("error setting up embedded controller")?;
        Ok(Self {
            ec: Arc::new(Mutex::new(ec)),
        })
    }
}
impl server_generated::IoGithubRhafaelcmAero16ControlCenterLinuxController1 for Controller {
    fn get_thermal_info(&mut self) -> Result<(u8, u8, (u16, u16)), dbus::MethodErr> {
        let mut ec = self.ec.lock().unwrap();
        Ok((ec.temp_cpu()?, ec.temp_gpu()?, ec.fan_rpm()?))
    }
    fn fan_mode(&self) -> Result<u8, dbus::MethodErr> {
        let fan_mode = match self.ec.lock().unwrap().fan_modes()? {
            // (quiet, gaming, fixed)
            (false, false, false) => FanMode::Normal.to_discriminant(),
            (true, false, false) => FanMode::Quiet.to_discriminant(),
            (false, true, false) => FanMode::Gaming.to_discriminant(),
            (true, true, false) => u8::MAX, // quiet AND gaming?
            (_, _, true) => FanMode::Fixed.to_discriminant(),
        };
        Ok(fan_mode)
    }
    fn set_fan_mode(&self, fan_mode: u8) -> Result<(), dbus::MethodErr> {
        let settings = match FanMode::from_discriminant(fan_mode) {
            Some(FanMode::Quiet) => (true, false, false),
            Some(FanMode::Normal) => (false, false, false),
            Some(FanMode::Gaming) => (false, true, false),
            Some(FanMode::Fixed) => (false, false, true),
            None => return Err(dbus::MethodErr::invalid_arg(&fan_mode)),
        };
        self.ec.lock().unwrap().set_fan_modes(settings)?;
        Ok(())
    }
    fn fixed_fan_speed(&self) -> Result<f64, dbus::MethodErr> {
        let fixed_fan_speed = {
            // TODO: Maybe expose each fan's speed individually?
            let (hw0, hw1) = self.ec.lock().unwrap().fan_fixed_hw_speeds()?;
            let fl0 = (hw0 as f64) / (ec::HW_MAX_FAN_SPEED as f64);
            let fl1 = (hw1 as f64) / (ec::HW_MAX_FAN_SPEED as f64);
            0.5 * (fl0 + fl1)
        };
        Ok(fixed_fan_speed)
    }
    fn set_fixed_fan_speed(&self, fixed_fan_speed: f64) -> Result<(), dbus::MethodErr> {
        self.set_fixed_fan_speeds((fixed_fan_speed, fixed_fan_speed))
    }
    fn fixed_fan_speeds(&self) -> Result<(f64, f64), dbus::MethodErr> {
        let (a, b) = self.ec.lock().unwrap().fan_fixed_hw_speeds()?;
        Ok((
            f64::from(a) / f64::from(ec::HW_MAX_FAN_SPEED),
            f64::from(b) / f64::from(ec::HW_MAX_FAN_SPEED),
        ))
    }
    fn set_fixed_fan_speeds(&self, speeds: (f64, f64)) -> Result<(), dbus::MethodErr> {
        let hw0 = to_hw_speed(speeds.0)?;
        let hw1 = to_hw_speed(speeds.1)?;
        self.ec
            .lock()
            .unwrap()
            .set_fan_fixed_hw_speeds((hw0, hw1))?;
        Ok(())
    }
    fn allowed_fixed_fan_speeds(&self) -> Result<(f64, f64), dbus::MethodErr> {
        Ok((ec::FAN_FIXED_SPEED_MIN, ec::FAN_FIXED_SPEED_MAX))
    }
}

fn to_hw_speed(speed: f64) -> Result<u8, dbus::MethodErr> {
    if !(ec::FAN_FIXED_SPEED_MIN..=ec::FAN_FIXED_SPEED_MAX).contains(&speed) {
        return Err(dbus::MethodErr::invalid_arg(&speed));
    }
    // Round up so the lower bound never produces a below-minimum setpoint.
    Ok((speed * f64::from(ec::HW_MAX_FAN_SPEED)).ceil() as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_invalid_speeds_and_round_minimum_up() {
        for speed in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -0.1,
            0.0,
            0.299,
            1.001,
        ] {
            assert!(to_hw_speed(speed).is_err());
        }
        assert_eq!(to_hw_speed(0.3).unwrap(), 69);
        assert_eq!(to_hw_speed(1.0).unwrap(), 229);
    }
}
