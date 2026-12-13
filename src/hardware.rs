use anyhow::{bail, ensure, Context, Result};
use std::fs;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hardware {
    Aero15Kb,
    Aero16Ke5,
}

impl Hardware {
    pub(crate) fn detect() -> Result<Self> {
        let read = |field| -> Result<String> {
            Ok(fs::read_to_string(format!("/sys/class/dmi/id/{field}"))
                .with_context(|| format!("couldn't read DMI {field}"))?
                .trim()
                .to_owned())
        };
        Self::identify(
            &read("sys_vendor")?,
            &read("product_name")?,
            &read("product_version")?,
            &read("bios_version")?,
        )
    }

    fn identify(vendor: &str, product: &str, version: &str, bios: &str) -> Result<Self> {
        ensure!(vendor == "GIGABYTE", "unsupported vendor: {vendor}");
        match (product, version, bios) {
            ("AERO 15 KB", _, _) => Ok(Self::Aero15Kb),
            ("AERO 16 KE5", "P86VE", "FB12") => Ok(Self::Aero16Ke5),
            _ => bail!("unsupported hardware: {product}, {version}, BIOS {bios}"),
        }
    }

    pub(crate) fn fixed_bit(self) -> (u64, u8) {
        // ADJF selects the fixed subtype. Aero 16 also needs GFAN enabled.
        (0x06, 4)
    }

    /// Commands ordered to match the RPM1/RPM2 telemetry channels.
    pub(crate) fn speed_offsets(self) -> (u64, u64) {
        match self {
            Self::Aero15Kb => (0xB0, 0xB1),
            // Confirmed by asymmetric physical tests on KE5 / FB12:
            // B1 changes RPM1; B0 changes RPM2.
            Self::Aero16Ke5 => (0xB1, 0xB0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_aero16_identity_is_required() {
        assert_eq!(
            Hardware::identify("GIGABYTE", "AERO 16 KE5", "P86VE", "FB12").unwrap(),
            Hardware::Aero16Ke5
        );
        for identity in [
            ("GIGABYTE", "AERO 16 XE5", "P86VE", "FB12"),
            ("GIGABYTE", "AERO 16 KE5", "P86VE", "FB13"),
            ("GIGABYTE", "AERO 16 KE5", "other", "FB12"),
            ("other", "AERO 16 KE5", "P86VE", "FB12"),
        ] {
            assert!(Hardware::identify(identity.0, identity.1, identity.2, identity.3).is_err());
        }
        assert_eq!(Hardware::Aero16Ke5.fixed_bit(), (0x06, 4));
        assert_eq!(Hardware::Aero15Kb.fixed_bit(), (0x06, 4));
        assert_eq!(Hardware::Aero16Ke5.speed_offsets(), (0xB1, 0xB0));
        assert_eq!(Hardware::Aero15Kb.speed_offsets(), (0xB0, 0xB1));
    }
}
