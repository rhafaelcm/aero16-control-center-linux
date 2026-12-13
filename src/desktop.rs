//! Desktop state and a deliberately linked control surface. No per-fan setters.
use crate::{Client, FanMode, Percent};
use anyhow::{ensure, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    Quiet,
    Normal,
    Gaming,
    Manual,
}

impl Profile {
    pub const ALL: [Self; 4] = [Self::Quiet, Self::Normal, Self::Gaming, Self::Manual];

    pub fn title(self) -> &'static str {
        match self {
            Self::Quiet => "Quiet",
            Self::Normal => "Normal",
            Self::Gaming => "Gaming",
            Self::Manual => "Manual",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Quiet => "Silencioso",
            Self::Normal => "Equilibrado",
            Self::Gaming => "Desempenho",
            Self::Manual => "Personalizado",
        }
    }

    pub fn mode(self) -> FanMode {
        match self {
            Self::Quiet => FanMode::Quiet,
            Self::Normal => FanMode::Normal,
            Self::Gaming => FanMode::Gaming,
            Self::Manual => FanMode::Fixed,
        }
    }

    pub fn from_mode(mode: FanMode) -> Self {
        match mode {
            FanMode::Quiet => Self::Quiet,
            FanMode::Normal => Self::Normal,
            FanMode::Gaming => Self::Gaming,
            FanMode::Fixed => Self::Manual,
        }
    }
}

/// The desktop's 0–100 scale. The hardware floor is intentionally internal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Speed(u8);

impl Speed {
    pub fn new(value: u8) -> Result<Self> {
        ensure!(value <= 100, "invalid desktop speed");
        Ok(Self(value))
    }

    pub fn display(self) -> u8 {
        self.0
    }

    pub fn hardware(self) -> f64 {
        0.30 + 0.70 * f64::from(self.0) / 100.0
    }

    pub fn from_hardware(value: f64) -> Self {
        let value = if value.is_finite() { value } else { 0.30 };
        Self(
            (((value - 0.5 / 229.0 - 0.30) / 0.70 * 100.0)
                .round()
                .clamp(0.0, 100.0)) as u8,
        )
    }
}

#[derive(Debug, Clone)]
pub struct Snapshot {
    pub cpu: u8,
    pub gpu: u8,
    pub rpm: (u16, u16),
    pub profile: Option<Profile>,
    pub speed: Speed,
}

pub fn check_hardware() -> Result<()> {
    ensure!(
        crate::hardware::Hardware::detect()? == crate::hardware::Hardware::Aero16Ke5,
        "This desktop application requires AERO 16 KE5 / P86VE / BIOS FB12"
    );
    Ok(())
}

pub trait Backend {
    fn read(&self) -> Result<Snapshot>;
    fn set_mode(&self, mode: FanMode) -> Result<()>;
    fn set_linked_speed(&self, speed: f64) -> Result<()>;
}

impl Backend for Client {
    fn read(&self) -> Result<Snapshot> {
        let info = self.thermal_info()?;
        Ok(Snapshot {
            cpu: info.temp_cpu,
            gpu: info.temp_gpu,
            rpm: info.fan_rpm,
            profile: self.fan_mode()?.map(Profile::from_mode),
            speed: Speed::from_hardware(self.fixed_fan_speed()?.as_f64()),
        })
    }
    fn set_mode(&self, mode: FanMode) -> Result<()> {
        Ok(self.set_fan_mode(mode)?)
    }
    fn set_linked_speed(&self, speed: f64) -> Result<()> {
        // The scalar property writes the exact same command to both fans.
        Ok(self.set_fixed_fan_speed(Percent::new(speed).expect("validated speed"))?)
    }
}

pub fn apply(backend: &impl Backend, profile: Profile, speed: Speed) -> Result<Snapshot> {
    if profile == Profile::Manual {
        backend.set_linked_speed(speed.hardware())?;
    }
    backend.set_mode(profile.mode())?;
    backend.read()
}

pub struct Model {
    pub selected: Profile,
    pub speed: Speed,
    pub latest: Option<Snapshot>,
    pub dirty: bool,
    pub busy: bool,
    pub error: Option<String>,
}

impl Default for Model {
    fn default() -> Self {
        Self {
            selected: Profile::Normal,
            speed: Speed(50),
            latest: None,
            dirty: false,
            busy: false,
            error: None,
        }
    }
}

impl Model {
    pub fn select(&mut self, profile: Profile) {
        self.selected = profile;
        self.dirty = true;
    }

    pub fn edit_speed(&mut self, speed: Speed) {
        self.speed = speed;
        self.dirty = true;
    }

    pub fn receive(&mut self, result: Result<Snapshot, String>, applied: bool) {
        if applied {
            self.busy = false;
        }
        match result {
            Ok(snapshot) => {
                if applied {
                    self.dirty = false;
                }
                if !self.dirty {
                    if let Some(profile) = snapshot.profile {
                        self.selected = profile;
                    }
                    self.speed = snapshot.speed;
                }
                self.latest = Some(snapshot);
                self.error = None;
            }
            Err(error) => {
                self.latest = None;
                self.error = Some(error);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn snapshot() -> Snapshot {
        Snapshot {
            cpu: 47,
            gpu: 44,
            rpm: (2200, 2100),
            profile: Some(Profile::Gaming),
            speed: Speed(50),
        }
    }

    #[test]
    fn displayed_scale_covers_safe_hardware_range_monotonically() {
        assert_eq!(Speed::new(0).unwrap().hardware(), 0.30);
        assert!((Speed::new(50).unwrap().hardware() - 0.65).abs() < 1e-12);
        assert_eq!(Speed::new(100).unwrap().hardware(), 1.0);
        assert!(Speed::new(101).is_err());
        let mut previous = 0.0;
        for display in 0..=100 {
            let speed = Speed::new(display).unwrap();
            assert!((0.30..=1.0).contains(&speed.hardware()));
            assert!(speed.hardware() > previous);
            // Account for the daemon's upward rounding to an integer EC command.
            let quantized = (speed.hardware() * 229.0).ceil() / 229.0;
            assert_eq!(Speed::from_hardware(quantized), speed);
            previous = speed.hardware();
        }
    }

    #[derive(Debug, PartialEq)]
    enum Call {
        Speed(f64),
        Mode(FanMode),
    }
    struct Fake(RefCell<Vec<Call>>);
    impl Backend for Fake {
        fn read(&self) -> Result<Snapshot> {
            Ok(snapshot())
        }
        fn set_mode(&self, mode: FanMode) -> Result<()> {
            self.0.borrow_mut().push(Call::Mode(mode));
            Ok(())
        }
        fn set_linked_speed(&self, speed: f64) -> Result<()> {
            self.0.borrow_mut().push(Call::Speed(speed));
            Ok(())
        }
    }

    #[test]
    fn manual_sets_one_linked_speed_before_enabling_fixed_mode() {
        let backend = Fake(RefCell::new(vec![]));
        apply(&backend, Profile::Manual, Speed::new(0).unwrap()).unwrap();
        assert_eq!(
            *backend.0.borrow(),
            vec![Call::Speed(0.30), Call::Mode(FanMode::Fixed)]
        );
        backend.0.borrow_mut().clear();
        apply(&backend, Profile::Quiet, Speed::new(100).unwrap()).unwrap();
        assert_eq!(*backend.0.borrow(), vec![Call::Mode(FanMode::Quiet)]);
    }

    #[test]
    fn polling_preserves_pending_edits_and_errors_clear_stale_telemetry() {
        let mut model = Model::default();
        model.receive(Ok(snapshot()), false);
        model.select(Profile::Quiet);
        model.edit_speed(Speed::new(80).unwrap());
        model.receive(Ok(snapshot()), false);
        assert_eq!(model.selected, Profile::Quiet);
        assert_eq!(model.speed.display(), 80);
        assert!(model.dirty);
        model.busy = true;
        model.receive(Err("unavailable".into()), true);
        assert!(model.latest.is_none());
        assert!(!model.busy);
        assert!(model.dirty);
        model.receive(Ok(snapshot()), true);
        assert!(!model.dirty);
        assert_eq!(model.selected, Profile::Gaming);
    }
}

#[cfg(test)]
mod hardware_tests {
    use super::*;
    use std::time::Duration;

    #[test]
    #[ignore = "writes fan controls on an exactly matched Aero 16 with the service running"]
    fn quiet_and_linked_manual_hardware() -> Result<()> {
        check_hardware()?;
        let client = Client::new()?;
        let original = client
            .fan_mode()?
            .ok_or_else(|| anyhow::anyhow!("unknown initial mode"))?;
        ensure!(
            original != FanMode::Fixed,
            "start in a firmware-controlled mode"
        );
        let baseline = client.thermal_info()?;
        ensure!(
            baseline.temp_cpu < 65 && baseline.temp_gpu < 65,
            "allow hardware to cool"
        );
        struct Restore<'a>(&'a Client, FanMode);
        impl Drop for Restore<'_> {
            fn drop(&mut self) {
                if let Err(error) = self.0.set_fan_mode(self.1) {
                    eprintln!("Restoration failed: {error}");
                }
            }
        }
        let _restore = Restore(&client, original);
        for (profile, display) in [
            (Profile::Quiet, 0),
            (Profile::Manual, 0),
            (Profile::Manual, 50),
        ] {
            apply(&client, profile, Speed::new(display)?)?;
            for sample in 0..5 {
                std::thread::sleep(Duration::from_secs(1));
                let info = client.thermal_info()?;
                ensure!(
                    (1..85).contains(&info.temp_cpu) && info.temp_gpu < 85,
                    "temperature abort"
                );
                ensure!(
                    client.fan_mode()? == Some(profile.mode()),
                    "mode readback failed"
                );
                if profile == Profile::Manual {
                    let (a, b) = client.fixed_fan_speeds()?;
                    let expected = (Speed::new(display)?.hardware() * 229.0).ceil() as u8;
                    ensure!(
                        (a.as_f64() * 229.0).round() as u8 == expected
                            && (b.as_f64() * 229.0).round() as u8 == expected,
                        "both fans must have the same hardware setpoint"
                    );
                    if sample >= 3 {
                        ensure!(
                            info.fan_rpm.0 > 500 && info.fan_rpm.1 > 500,
                            "fan RPM abort"
                        );
                    }
                }
                println!(
                    "profile={profile:?} display={display} cpu={} gpu={} rpm={:?}",
                    info.temp_cpu, info.temp_gpu, info.fan_rpm
                );
            }
        }
        client.set_fan_mode(original)?;
        ensure!(
            client.fan_mode()? == Some(original),
            "original firmware profile was not restored"
        );
        Ok(())
    }
}
