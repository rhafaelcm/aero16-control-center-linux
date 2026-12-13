use crate::hardware::Hardware;
use anyhow::{ensure, Context};
use fs2::FileExt;
use std::fs;
use std::io;
use std::io::{Read, Seek, Write};
use std::os::unix::fs::DirBuilderExt;
use std::process::Command;

macro_rules! ec_error {
    ($($tok:tt)*) => {
        {
            let msg = format!($($tok)*);
            let stderr = ::std::io::stderr();
            let mut locked = stderr.lock();
            let _ = write!(&mut locked, "[warn] {}", msg);
            Err(EcError {})
        }
    };
}
/// An error which occurred at the level of the embedded controller. This is
/// opaque, which is fine, since there's nothing you can really *do* about an
/// EC error (at least from userspace)
#[derive(Debug)]
pub struct EcError;
impl std::fmt::Display for EcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("error communicating with embedded controller")
    }
}
impl std::error::Error for EcError {}
impl From<EcError> for dbus::MethodErr {
    fn from(err: EcError) -> Self {
        dbus::MethodErr::failed(&err)
    }
}

/// The maximum integer speed of the fan. [Source.][source]
///
/// [source]: https://github.com/tangalbert919/p37-ec-aero-15/blob/master/Aero%2015%20Fan%20Control%20Registers.md#custom-fan-mode-auto-maximum
pub const HW_MAX_FAN_SPEED: u8 = 229;

/// The minimum allowable fixed fan speed
pub const FAN_FIXED_SPEED_MIN: f64 = 0.3;

/// The maximum allowable fixed fan speed
pub const FAN_FIXED_SPEED_MAX: f64 = 1.0;

/// Offsets (and possibly bit indices) of EC registers.
mod offs {
    /// Byte. The CPU temperature, in degrees celcius.
    pub const TEMP_CPU: u64 = 0x60;
    /// Byte. The dGPU temperature, in degrees celcius.
    /// This will report as 0 if the dGPU is turned off.
    pub const TEMP_GPU: u64 = 0x61;

    /// Bit. Set iff the fans are in quiet mode.
    pub const FAN_QUIET: (u64, u8) = (0x08, 6);
    /// Bit. Set iff the fans are in gaming ("aggressive") mode.
    pub const FAN_GAMING: (u64, u8) = (0x0C, 4);
    /// Aero 16 custom-mode enable, separate from the fixed subtype ADJF.
    pub const FAN_CUSTOM: (u64, u8) = (0x0D, 0);
    /// Aero 16 step/curve mode, which must be off for fixed commands.
    pub const FAN_STEP: (u64, u8) = (0x0D, 7);
    /// Aero 16 firmware fan override.
    pub const FAN_TURBO: (u64, u8) = (0x0A, 0);

    /// Big-endian 16-bit value. Fan 1 RPM.
    pub const FAN_RPM_0: u64 = 0xFC;
    /// Big-endian 16-bit value. Fan 2 RPM.
    pub const FAN_RPM_1: u64 = 0xFE;
}

/// Convienence type.
type EcResult<T> = Result<T, EcError>;

/// A wrapper around the embedded controller.
pub struct Ec {
    /// The embedded controller's memory, represented as a file.
    inner: fs::File,
    hardware: Hardware,
    writable: bool,
    // Held for the entire handle lifetime; all our processes use this lock.
    _lock: Option<fs::File>,
    original: Option<Snapshot>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Snapshot {
    modes: (bool, bool, bool),
    speeds: (u8, u8),
    turbo: bool,
    adjf: bool,
    custom: bool,
    step: bool,
}

impl Ec {
    /// Open only recognized hardware. Aero 16 writes require an explicit opt-in.
    /// Read-only diagnostics never enable module writes or register D-Bus methods.
    pub(crate) fn open(writable: bool, experimental_aero16: bool) -> anyhow::Result<Self> {
        let hardware = Hardware::detect()?;
        ensure!(!writable || hardware != Hardware::Aero16Ke5 || experimental_aero16,
            "AERO 16 KE5 control is experimental; use --diagnose first, then --experimental-aero16-ke5");
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create("/run/aero16-control-center-linux")?;
        let lock = fs::File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open("/run/aero16-control-center-linux/controller.lock")
            .context("couldn't open controller lock (run as root)")?;
        if writable {
            FileExt::try_lock_exclusive(&lock)
        } else {
            FileExt::try_lock_shared(&lock)
        }
        .context("another aero16-control-centerd process is using the controller")?;
        if !std::path::Path::new("/sys/module/ec_sys").exists() {
            let status = Command::new("modprobe")
                .arg("ec_sys")
                .arg(if writable {
                    "write_support=1"
                } else {
                    "write_support=0"
                })
                .status()
                .context("couldn't load ec_sys kernel module")?;
            ensure!(status.success(), "couldn't load ec_sys kernel module");
        }
        if writable {
            let enabled = fs::read_to_string("/sys/module/ec_sys/parameters/write_support")?;
            ensure!(enabled.trim() == "Y",
                "ec_sys is read-only; with other EC tools stopped, reload it using modprobe -r ec_sys && modprobe ec_sys write_support=1");
        }
        let inner = fs::File::options()
            .read(true)
            .write(writable)
            .open("/sys/kernel/debug/ec/ec0/io")
            .context("couldn't access embedded controller")?;
        let mut ec = Self {
            inner,
            hardware,
            writable,
            _lock: Some(lock),
            original: None,
        };
        if writable && hardware == Hardware::Aero16Ke5 {
            ec.original = Some(ec.snapshot()?);
        }
        Ok(ec)
    }

    pub(crate) fn snapshot(&mut self) -> EcResult<Snapshot> {
        Ok(Snapshot {
            modes: self.fan_modes()?,
            speeds: self.fan_fixed_hw_speeds()?,
            adjf: unsafe { self.read_bit(self.hardware.fixed_bit())? },
            custom: if self.hardware == Hardware::Aero16Ke5 {
                unsafe { self.read_bit(offs::FAN_CUSTOM)? }
            } else {
                false
            },
            step: if self.hardware == Hardware::Aero16Ke5 {
                unsafe { self.read_bit(offs::FAN_STEP)? }
            } else {
                false
            },
            turbo: if self.hardware == Hardware::Aero16Ke5 {
                unsafe { self.read_bit(offs::FAN_TURBO)? }
            } else {
                false
            },
        })
    }

    pub(crate) fn restore(&mut self) -> anyhow::Result<()> {
        if let Some(saved) = self.original {
            // Attempt every restore step even if a preceding write fails.
            let mut failed = false;
            let (speed0, speed1) = self.hardware.speed_offsets();
            unsafe {
                failed |= self.write_bit(offs::FAN_CUSTOM, false).is_err();
                failed |= self.write_bit(self.hardware.fixed_bit(), false).is_err();
                failed |= self.write_byte(speed0, saved.speeds.0).is_err();
                failed |= self.write_byte(speed1, saved.speeds.1).is_err();
                failed |= self.write_bit(offs::FAN_QUIET, saved.modes.0).is_err();
                failed |= self.write_bit(offs::FAN_GAMING, saved.modes.1).is_err();
                failed |= self.write_bit(offs::FAN_TURBO, saved.turbo).is_err();
                failed |= self.write_bit(offs::FAN_STEP, saved.step).is_err();
                failed |= self
                    .write_bit(self.hardware.fixed_bit(), saved.adjf)
                    .is_err();
                failed |= self.write_bit(offs::FAN_CUSTOM, saved.custom).is_err();
            }
            ensure!(
                !failed,
                "failed to restore EC settings; restart the laptop and check the fans"
            );
            ensure!(
                self.snapshot()? == saved,
                "restored EC settings failed verification"
            );
            self.original = None;
        }
        Ok(())
    }

    /// Thermal fallback must not restore a previously fixed mode on exit.
    pub(crate) fn emergency_auto(&mut self) -> EcResult<()> {
        self.set_fan_modes((false, true, false))?;
        self.original = None;
        Ok(())
    }

    /// Sets the file cursor to `offset` bytes from the start of the embedded
    /// controller data.
    ///
    /// # Safety
    /// This is *probably* safe, even on invalid hardware. Still, treat it as
    /// if it could brick your computer.
    unsafe fn set_offset(&mut self, offset: u64) -> EcResult<()> {
        match self.inner.seek(io::SeekFrom::Start(offset)) {
            Ok(pos) if pos == offset => Ok(()),
            Ok(_) => ec_error!("failed to access EC: seek error"),
            Err(err) => ec_error!("failed to access EC: {}", err),
        }
    }
    /// Fill up `buffer` by reading bytes from the given offset in the
    /// embedded controller.
    ///
    /// # Safety
    /// This is *probably* safe, even on invalid hardware. Still, treat it as
    /// if it could brick your computer.
    unsafe fn read_bytes(&mut self, offset: u64, buffer: &mut [u8]) -> EcResult<()> {
        self.set_offset(offset)?;
        match self.inner.read(buffer) {
            Ok(num_read) if num_read == buffer.len() => Ok(()),
            Ok(_) => ec_error!("failed to read EC: not enough read"),
            Err(err) => ec_error!("failed to read EC: {}", err),
        }
    }

    /// Read the byte at the given offset of the embedded controller.
    ///
    /// # Safety
    /// Same as [`read_bytes`].
    unsafe fn read_byte(&mut self, offset: u64) -> EcResult<u8> {
        let mut byte = 0u8;
        self.read_bytes(offset, std::slice::from_mut(&mut byte))?;
        Ok(byte)
    }

    /// Read the selected bit from the byte at the given offset of the embedded controller.
    ///
    /// # Panics
    /// Panics if the bit index is out of range (i.e. not in 0..=7)
    ///
    /// # Safety
    /// Same as [`read_bytes`].
    unsafe fn read_bit(&mut self, (offset, bit): (u64, u8)) -> EcResult<bool> {
        let byte = self.read_byte(offset)?;
        let shifted = byte.checked_shr(bit.into()).expect("invalid bit index");
        let extracted = shifted & 1;
        Ok(extracted != 0)
    }

    /// Returns the CPU temperature in degrees Celcius.
    pub fn temp_cpu(&mut self) -> EcResult<u8> {
        unsafe { self.read_byte(offs::TEMP_CPU) }
    }

    /// Returns the GPU temperature in degrees Celcius. This will return `0` if the GPU is powered off.
    pub fn temp_gpu(&mut self) -> EcResult<u8> {
        unsafe { self.read_byte(offs::TEMP_GPU) }
    }

    /// Returns the RPMs of the fan 1 and fan 2, respectively.
    pub fn fan_rpm(&mut self) -> EcResult<(u16, u16)> {
        let (mut rpm0, mut rpm1) = ([0u8, 0u8], [0u8, 0u8]);
        unsafe {
            self.read_bytes(offs::FAN_RPM_0, &mut rpm0)?;
            self.read_bytes(offs::FAN_RPM_1, &mut rpm1)?;
        }
        Ok((u16::from_be_bytes(rpm0), u16::from_be_bytes(rpm1)))
    }

    /// Returns `(quiet, gaming, fixed)` where each bool represents whether
    /// that fan mode is set.
    ///
    /// Only one of the fan modes *should* be set, but it's possible that some
    /// other software (or firmware!) snuck behind our back and threw the
    /// fans into an invalid state.
    pub fn fan_modes(&mut self) -> EcResult<(bool, bool, bool)> {
        let quiet = unsafe { self.read_bit(offs::FAN_QUIET)? };
        let gaming = unsafe { self.read_bit(offs::FAN_GAMING)? };
        let mut fixed = unsafe { self.read_bit(self.hardware.fixed_bit())? };
        if self.hardware == Hardware::Aero16Ke5 {
            fixed &= unsafe { self.read_bit(offs::FAN_CUSTOM)? };
        }
        Ok((quiet, gaming, fixed))
    }

    /// Returns the fixed hardware speed of the fan 1 and fan 2,
    /// respectively. This works even when the fan isn't in fixed-speed
    /// mode.
    pub fn fan_fixed_hw_speeds(&mut self) -> EcResult<(u8, u8)> {
        let (speed0, speed1) = self.hardware.speed_offsets();
        let fan0 = unsafe { self.read_byte(speed0)? };
        let fan1 = unsafe { self.read_byte(speed1)? };
        Ok((fan0, fan1))
    }

    /// Write the contents of `buffer` to the given offset in the embedded
    /// controller.
    ///
    /// # Safety
    /// This could brick your computer.
    unsafe fn write_bytes(&mut self, offset: u64, buffer: &[u8]) -> EcResult<()> {
        if !self.writable {
            return ec_error!("controller was opened read-only");
        }
        self.set_offset(offset)?;
        match self.inner.write(buffer) {
            Ok(num_read) if num_read == buffer.len() => Ok(()),
            Ok(_) => ec_error!("failed to write EC: not enough written"),
            Err(err) => ec_error!("failed to write EC: {}", err),
        }
    }

    /// Write the contents of `buffer` to the given offset in the embedded
    /// controller.
    ///
    /// # Safety
    /// Same as [`write_bytes`].
    unsafe fn write_byte(&mut self, offset: u64, byte: u8) -> EcResult<()> {
        self.write_bytes(offset, std::slice::from_ref(&byte))
    }

    /// Write to the selected bit of the byte at the given offset of the
    /// embedded controller.
    ///
    /// # Panics
    /// Panics if the bit index is out of range (i.e. not in 0..=7)
    ///
    /// # Safety
    /// Same as [`write_bytes`].
    unsafe fn write_bit(&mut self, (offset, bit): (u64, u8), val: bool) -> EcResult<()> {
        let byte = self.read_byte(offset)?;
        let shifted = 1u8.checked_shl(bit.into()).expect("invalid bit index");
        let changed = if val { byte | shifted } else { byte & !shifted };
        self.write_byte(offset, changed)
    }

    /// Sets the computer's fan modes.
    ///
    /// # Panics
    /// Panics if `quiet && gaming`, since I haven't tested that combo yet and
    /// I'm afraid to do so. AFAIK there's no reason to want to set that
    /// anyways.
    pub fn set_fan_modes(&mut self, (quiet, gaming, fixed): (bool, bool, bool)) -> EcResult<()> {
        assert!(!(quiet && gaming));
        if self.hardware == Hardware::Aero16Ke5 && fixed {
            // Never enter manual mode with stale or below-minimum setpoints.
            let (a, b) = self.fan_fixed_hw_speeds()?;
            let min = (FAN_FIXED_SPEED_MIN * f64::from(HW_MAX_FAN_SPEED)).ceil() as u8;
            self.set_fan_fixed_hw_speeds((
                a.clamp(min, HW_MAX_FAN_SPEED),
                b.clamp(min, HW_MAX_FAN_SPEED),
            ))?;
            // Match this firmware's WMBD case 0x70: disable turbo override.
            unsafe {
                self.write_bit(offs::FAN_TURBO, false)?;
                self.write_bit(offs::FAN_STEP, false)?;
            }
        }
        unsafe {
            self.write_bit(offs::FAN_QUIET, quiet)?;
            self.write_bit(offs::FAN_GAMING, gaming)?;
            self.write_bit(self.hardware.fixed_bit(), fixed)?;
            if self.hardware == Hardware::Aero16Ke5 {
                self.write_bit(offs::FAN_CUSTOM, fixed)?;
            }
            Ok(())
        }
    }

    /// Sets the fixed fan hardware speeds.
    ///
    /// # Panics
    /// Panics if either speed is greater than [`HW_MAX_FAN_SPEED`].
    pub fn set_fan_fixed_hw_speeds(&mut self, (fan0, fan1): (u8, u8)) -> EcResult<()> {
        assert!(fan0 <= HW_MAX_FAN_SPEED);
        assert!(fan1 <= HW_MAX_FAN_SPEED);
        let (speed0, speed1) = self.hardware.speed_offsets();
        unsafe {
            self.write_byte(speed0, fan0)?;
            self.write_byte(speed1, fan1)
        }
    }
}

impl Drop for Ec {
    fn drop(&mut self) {
        if let Err(err) = self.restore() {
            eprintln!("[error] {err:#}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);

    fn fixture(writable: bool) -> (Ec, std::path::PathBuf, Vec<u8>) {
        let path = std::env::temp_dir().join(format!(
            "aero16-control-centerd-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let mut bytes = vec![0x40; 256];
        bytes[0x06] = 0x50; // ADJF subtype set; other bits must be preserved.
        bytes[0x0C] = 0x90; // Gaming plus unrelated firmware bit.
        bytes[0x0D] = 0xA0; // Automatic mode, unrelated bits set.
        bytes[0xB0] = 57;
        bytes[0xB1] = 57;
        fs::write(&path, &bytes).unwrap();
        let inner = fs::File::options()
            .read(true)
            .write(writable)
            .open(&path)
            .unwrap();
        (
            Ec {
                inner,
                hardware: Hardware::Aero16Ke5,
                writable,
                _lock: None,
                original: None,
            },
            path,
            bytes,
        )
    }

    #[test]
    fn aero16_manual_mode_preserves_unrelated_bits_and_restores_both_fans() {
        let (mut ec, path, original) = fixture(true);
        ec.original = Some(ec.snapshot().unwrap());
        ec.set_fan_fixed_hw_speeds((180, 115)).unwrap();
        ec.set_fan_modes((false, false, true)).unwrap();
        assert_eq!(ec.fan_fixed_hw_speeds().unwrap(), (180, 115));
        assert_eq!(ec.fan_modes().unwrap(), (false, false, true));
        let changed = fs::read(&path).unwrap();
        assert_eq!(changed[0xB1], 180); // Fan 1 must match RPM1, not field FAN1.
        assert_eq!(changed[0xB0], 115);
        assert_eq!(changed[0x06] & !(1 << 4), original[0x06] & !(1 << 4));
        assert_ne!(changed[0x06] & (1 << 4), 0);
        assert_eq!(changed[0x0D], (original[0x0D] & !(1 << 7)) | 1);
        assert_eq!(changed[0x0C], original[0x0C] & !(1 << 4));
        ec.restore().unwrap();
        assert_eq!(fs::read(&path).unwrap(), original);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn read_only_handle_rejects_writes_and_drop_restores_after_early_exit() {
        let (mut ec, path, original) = fixture(false);
        assert!(ec.set_fan_fixed_hw_speeds((180, 115)).is_err());
        assert_eq!(fs::read(&path).unwrap(), original);
        drop(ec);
        fs::remove_file(path).unwrap();
        let (mut ec, path, original) = fixture(true);
        ec.original = Some(ec.snapshot().unwrap());
        ec.set_fan_fixed_hw_speeds((115, 180)).unwrap();
        ec.set_fan_modes((false, false, true)).unwrap();
        drop(ec);
        assert_eq!(fs::read(&path).unwrap(), original);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn stale_low_setpoints_are_raised_before_entering_manual_mode() {
        let (mut ec, path, _) = fixture(true);
        ec.set_fan_modes((false, false, true)).unwrap();
        assert_eq!(ec.fan_fixed_hw_speeds().unwrap(), (69, 69));
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn thermal_fallback_does_not_restore_a_previous_manual_mode() {
        let (mut ec, path, _) = fixture(true);
        ec.set_fan_fixed_hw_speeds((180, 115)).unwrap();
        ec.set_fan_modes((false, false, true)).unwrap();
        ec.original = Some(ec.snapshot().unwrap());
        ec.emergency_auto().unwrap();
        assert_eq!(ec.fan_modes().unwrap(), (false, true, false));
        assert!(ec.original.is_none());
        let automatic = fs::read(&path).unwrap();
        drop(ec);
        assert_eq!(fs::read(&path).unwrap(), automatic);
        fs::remove_file(path).unwrap();
    }
}
