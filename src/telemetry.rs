//! Passive Linux telemetry. No EC access, ACPI execution or device writes.
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default)]
pub struct Dashboard {
    pub temperatures: Vec<Temperature>,
    pub batteries: Vec<Battery>,
    pub display_brightness: Option<f64>,
    pub radios: Vec<Radio>,
}

#[derive(Debug, Clone)]
pub struct Temperature {
    pub id: String,
    pub label: String,
    pub source: String,
    pub celsius: f64,
    pub high: Option<f64>,
    pub critical: Option<f64>,
    pub alarm: Option<bool>,
}

#[derive(Debug, Clone)]
pub struct Battery {
    pub id: String,
    pub status: String,
    pub percent: Option<f64>,
    pub voltage: Option<f64>,
    pub current: Option<f64>,
    pub charge_mah: Option<f64>,
    pub full_mah: Option<f64>,
    pub design_mah: Option<f64>,
    pub energy_wh: Option<f64>,
    pub full_wh: Option<f64>,
    pub design_wh: Option<f64>,
}

#[derive(Debug, Clone)]
pub struct Radio {
    pub label: String,
    pub blocked: bool,
}

fn text(path: impl AsRef<Path>) -> Option<String> {
    let value = fs::read_to_string(path).ok()?.trim().to_owned();
    (!value.is_empty()).then_some(value)
}

fn number(path: impl AsRef<Path>) -> Option<f64> {
    text(path)?.parse::<f64>().ok().filter(|n| n.is_finite())
}

fn positive(path: impl AsRef<Path>) -> Option<f64> {
    number(path).filter(|n| *n > 0.0)
}

fn entries(path: impl AsRef<Path>) -> Vec<PathBuf> {
    let mut result: Vec<_> = fs::read_dir(path)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect();
    result.sort();
    result
}

fn temperature(path: impl AsRef<Path>) -> Option<f64> {
    number(path)
        .map(|n| n / 1000.0)
        .filter(|n| (-100.0..=200.0).contains(n))
}

fn flag(path: impl AsRef<Path>) -> Option<bool> {
    match text(path)?.as_str() {
        "0" => Some(false),
        "1" => Some(true),
        _ => None,
    }
}

impl Dashboard {
    /// A new snapshot each time: missing or failed reads never reuse old values.
    pub fn collect() -> Self {
        Self::from_sysfs(Path::new("/sys"))
    }

    fn from_sysfs(root: &Path) -> Self {
        let mut dashboard = Self::default();
        for device in entries(root.join("class/hwmon")) {
            let Some(driver) = text(device.join("name")) else {
                continue;
            };
            // Do not promote ACPI fallback constants to physical sensors.
            if driver != "coretemp" && driver != "nvme" && !driver.starts_with("iwlwifi") {
                continue;
            }
            let identity = fs::canonicalize(device.join("device"))
                .or_else(|_| fs::canonicalize(&device))
                .unwrap_or_else(|_| device.clone());
            let device_id = identity.to_string_lossy();
            for input in entries(&device) {
                let Some(name) = input.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                let Some(channel) = name
                    .strip_prefix("temp")
                    .and_then(|s| s.strip_suffix("_input"))
                else {
                    continue;
                };
                if channel.is_empty() || !channel.bytes().all(|b| b.is_ascii_digit()) {
                    continue;
                }
                let Some(celsius) = temperature(&input) else {
                    continue;
                };
                let prefix = device.join(format!("temp{channel}"));
                let attr = |suffix: &str| PathBuf::from(format!("{}{suffix}", prefix.display()));
                let raw_label = text(attr("_label"));
                let label = match driver.as_str() {
                    "coretemp" => match raw_label {
                        Some(label) if label.starts_with("Package") => "Pacote da CPU".into(),
                        Some(label) => label,
                        None => format!("CPU · sensor {channel}"),
                    },
                    "nvme" => {
                        raw_label.map_or_else(|| "SSD NVMe".into(), |s| format!("SSD NVMe · {s}"))
                    }
                    _ => "Adaptador Wi-Fi".into(),
                };
                let alarm = match (flag(attr("_alarm")), flag(attr("_crit_alarm"))) {
                    (None, None) => None,
                    (a, b) => Some(a.unwrap_or(false) || b.unwrap_or(false)),
                };
                dashboard.temperatures.push(Temperature {
                    id: format!("{device_id}/{driver}/temp{channel}"),
                    label,
                    source: driver.clone(),
                    celsius,
                    high: temperature(attr("_max")),
                    critical: temperature(attr("_crit")),
                    alarm,
                });
            }
        }
        dashboard
            .temperatures
            .sort_by(|a, b| a.source.cmp(&b.source).then_with(|| a.id.cmp(&b.id)));
        for device in entries(root.join("class/power_supply")) {
            if text(device.join("type")).as_deref() != Some("Battery")
                || flag(device.join("present")) == Some(false)
            {
                continue;
            }
            let read = |name: &str| number(device.join(name));
            let nominal = positive(device.join("voltage_min_design"));
            let energy = |energy_attr: &str, charge_attr: &str| {
                read(energy_attr)
                    .filter(|v| *v >= 0.0)
                    .map(|v| v / 1_000_000.0)
                    .or_else(|| {
                        Some(
                            read(charge_attr).filter(|v| *v >= 0.0)? * nominal?
                                / 1_000_000_000_000.0,
                        )
                    })
            };
            dashboard.batteries.push(Battery {
                id: device
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                status: text(device.join("status")).unwrap_or_else(|| "Unknown".into()),
                percent: read("capacity").filter(|v| (0.0..=100.0).contains(v)),
                voltage: positive(device.join("voltage_now")).map(|v| v / 1_000_000.0),
                current: read("current_now").map(|v| v / 1_000_000.0),
                charge_mah: read("charge_now").filter(|v| *v >= 0.0).map(|v| v / 1000.0),
                full_mah: positive(device.join("charge_full")).map(|v| v / 1000.0),
                design_mah: positive(device.join("charge_full_design")).map(|v| v / 1000.0),
                energy_wh: energy("energy_now", "charge_now"),
                full_wh: energy("energy_full", "charge_full"),
                design_wh: energy("energy_full_design", "charge_full_design"),
            });
        }
        for device in entries(root.join("class/backlight")) {
            let Some(max) = positive(device.join("max_brightness")) else {
                continue;
            };
            let actual = number(device.join("actual_brightness"))
                .or_else(|| number(device.join("brightness")));
            if let Some(value) = actual.filter(|v| (0.0..=max).contains(v)) {
                dashboard.display_brightness = Some(value / max * 100.0);
                break;
            }
        }
        for device in entries(root.join("class/rfkill")) {
            let label = match text(device.join("type")).as_deref() {
                Some("wlan") => "Wi-Fi",
                Some("bluetooth") => "Bluetooth",
                _ => continue,
            };
            if let (Some(soft), Some(hard)) = (flag(device.join("soft")), flag(device.join("hard")))
            {
                dashboard.radios.push(Radio {
                    label: label.into(),
                    blocked: soft || hard,
                });
            }
        }
        dashboard
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(root: &Path, path: &str, value: &str) {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, value).unwrap();
    }

    #[test]
    fn only_physical_hwmon_sources_and_current_channels_are_collected() {
        let root = tempfile::tempdir().unwrap();
        for (name, driver) in [
            ("hwmon9", "coretemp"),
            ("hwmon2", "acpitz"),
            ("hwmon4", "nvme"),
        ] {
            put(root.path(), &format!("class/hwmon/{name}/name"), driver);
        }
        for (path, value) in [
            ("hwmon9/temp33_input", "37000"),
            ("hwmon9/temp33_label", "Core 31"),
            ("hwmon9/temp33_crit", "100000"),
            ("hwmon9/temp33_crit_alarm", "0"),
            ("hwmon9/temp1_input", "NaN"),
            ("hwmon2/temp1_input", "27800"),
            ("hwmon4/temp1_input", "27850"),
            ("hwmon4/temp1_min", "-20150"),
        ] {
            put(root.path(), &format!("class/hwmon/{path}"), value);
        }
        let data = Dashboard::from_sysfs(root.path());
        assert_eq!(data.temperatures.len(), 2);
        let core = data
            .temperatures
            .iter()
            .find(|t| t.label == "Core 31")
            .unwrap();
        assert_eq!(core.celsius, 37.0);
        assert_eq!(core.critical, Some(100.0));
        assert_eq!(core.alarm, Some(false));
        fs::remove_file(root.path().join("class/hwmon/hwmon9/temp33_input")).unwrap();
        assert_eq!(Dashboard::from_sysfs(root.path()).temperatures.len(), 1);
    }

    #[test]
    fn battery_units_use_nominal_voltage_and_do_not_invent_missing_values() {
        let root = tempfile::tempdir().unwrap();
        for (name, value) in [
            ("type", "Battery"),
            ("present", "1"),
            ("capacity", "100"),
            ("charge_full", "6514000"),
            ("voltage_min_design", "15200000"),
            ("voltage_now", "16961000"),
            ("current_now", "152000"),
        ] {
            put(
                root.path(),
                &format!("class/power_supply/BAT1/{name}"),
                value,
            );
        }
        let data = Dashboard::from_sysfs(root.path());
        let battery = &data.batteries[0];
        assert_eq!(battery.full_mah, Some(6514.0));
        assert!((battery.full_wh.unwrap() - 99.0128).abs() < 1e-8);
        assert_eq!(battery.voltage, Some(16.961));
        assert_eq!(battery.current, Some(0.152));
        assert!(battery.energy_wh.is_none());
        assert!(battery.design_wh.is_none());
        put(
            root.path(),
            "class/power_supply/BAT1/energy_full",
            "88000000",
        );
        assert_eq!(
            Dashboard::from_sysfs(root.path()).batteries[0].full_wh,
            Some(88.0)
        );
    }

    #[test]
    fn empty_missing_or_invalid_sources_are_not_zero_measurements() {
        let root = tempfile::tempdir().unwrap();
        assert!(Dashboard::from_sysfs(root.path()).batteries.is_empty());
        put(
            root.path(),
            "class/backlight/intel_backlight/max_brightness",
            "400",
        );
        put(
            root.path(),
            "class/backlight/intel_backlight/actual_brightness",
            "236",
        );
        put(root.path(), "class/rfkill/rfkill7/type", "wlan");
        put(root.path(), "class/rfkill/rfkill7/soft", "0");
        put(root.path(), "class/rfkill/rfkill7/hard", "1");
        let data = Dashboard::from_sysfs(root.path());
        assert_eq!(data.display_brightness, Some(59.0));
        assert!(data.radios[0].blocked);
        put(
            root.path(),
            "class/backlight/intel_backlight/actual_brightness",
            "NaN",
        );
        assert!(Dashboard::from_sysfs(root.path())
            .display_brightness
            .is_none());
    }
}
