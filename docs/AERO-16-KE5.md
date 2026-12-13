# AERO 16 KE5 — experimental Linux support

This branch targets the tested machine: GIGABYTE AERO 16 KE5, product version
P86VE, BIOS FB12. Other Aero 16 models and firmware versions are rejected.
This is a userspace adaptation of a15kb using the kernel's existing `ec_sys`
module. It does not install a replacement WMI driver.

## Register evidence

The local FB12 DSDT declares the following fields in
`\_SB.PC00.LPCB.ECDV.ECF2`, an EmbeddedControl region at 0 with length 256.
The DSDT SHA-256 is
`15fc723daea1aec690546650bd22e03f7d853450782dc2772ff937570b0e6fbe`.
Local dumps stay under ignored `diagnostics/local/`; do not publish full machine
or firmware dumps without reviewing them.

| Function | Field | Address / bit |
| --- | --- | --- |
| Fixed subtype | ADJF | 0x06 / 4 |
| Quiet profile | CRAF | 0x08 / 6 |
| Fan override | TFAN | 0x0A / 0 |
| Gaming profile | FANB | 0x0C / 4 |
| Custom mode | GFAN | 0x0D / 0 |
| Step / curve mode | TENF | 0x0D / 7 |
| CPU / GPU temperatures | TCPU / TGP1 | 0x60 / 0x61 |
| Fan 1 / fan 2 commands, matched to RPM channels | FAN2 / FAN1 | 0xB1 / 0xB0 |
| Separate fan RPM readings | RPM1 / RPM2 | 0xFC–0xFD / 0xFE–0xFF |

The DSDT maps WMBD 0x6A to ADJF, 0x70 to TFAN/GFAN/FAN1/FAN2,
0x71 to GFAN/FANB and 0x57 to GFAN/CRAF. It also exposes FDTY/GDTY
through 0x46/0x47; this adaptation does not write these additional duty fields.

Field names and ACPI assignments alone do not prove fan-control semantics.
The [register documentation referenced by a15kb](https://github.com/tangalbert919/p37-ec-aero-15/blob/master/Aero%2015%20Fan%20Control%20Registers.md)
describes ADJF as the fixed subtype and GFAN as the custom-mode enable.
Both are needed for the Aero 16 fixed-mode test. TENF is disabled when entering
fixed mode, and all touched mode flags are saved/restored separately.

Two independent RPM readings and physical control of both fans were observed.
The command channels are reversed relative to the telemetry channels on this
machine: writing B0 changes RPM2; writing B1 changes RPM1. The API remaps
setpoints to match the returned RPM order, while keeping the AERO 15 mapping.
Physical attribution as CPU/GPU fans and long-term thermal behavior need
separate validation; use fan 1 and fan 2 in clients.
Normalized commands use the upstream 0–229 scale, with a software minimum of
30% (69). This scale is not a calibration of measured RPM or cooling capacity.

## Build and diagnose

On Ubuntu/Kubuntu:

```sh
sudo apt install libdbus-1-dev pkg-config
cargo build --release --locked --bin a15kb
sudo ./target/release/a15kb --diagnose
```

`--diagnose` opens the EC read-only, never enables EC writes and does not run a
D-Bus server. It cannot run concurrently with the a15kb server; use
`a15kbctl status` while the server is active.

`diagnostics/collect-readonly.sh` optionally collects three samples plus the
DSDT using `acpica-tools`. It does not collect the ACPI MSDM table.

## Bounded hardware test

```sh
cargo build --release --locked --bin a15kb
sudo ./diagnostics/run-test.sh
```

The helper installs the built executable as `/usr/local/sbin/a15kb`, checks the
baseline, temporarily loads `ec_sys` with write support, runs two ten-second
asymmetric setpoint stages, checks that both RPM channels respond independently, restores and verifies
the previous flags and setpoints, waits for spin-down and samples again. It reloads `ec_sys` read-only
at the end. It refuses to run while the service is active.

The test rejects a CPU outside 10–84 C, a GPU at 85 C or higher, an already
fixed baseline, or baseline fan RPM outside 500–9999. During the test it
aborts at 85 C or either fan at 500 RPM or less.

SIGINT, SIGTERM, ordinary errors and unwinding attempt restoration. SIGKILL,
a kernel failure, or power loss cannot run userspace cleanup. This is
experimental EC control, so do not treat these checks as hardware guarantees.

## Install and control

```sh
./install_server.sh --experimental-aero16-ke5
```

The service starts without changing the current mode. Boot startup is **not**
enabled unless `--enable` is supplied. The installer uses a graphical system
authentication prompt when available, otherwise sudo. The installed system
service is `a15kb.service`; D-Bus access is allowed to root and the `sudo` group.
Stopping it restores the settings captured at startup. It is not automatically
reactivated by a status query.

```sh
a15kbctl status
a15kbctl manual 70 50  # separate fan 1 / fan 2 commands
a15kbctl manual 60     # same command for both fans
a15kbctl gaming        # firmware-controlled gaming profile
a15kbctl normal        # firmware-controlled normal profile
sudo systemctl stop a15kb.service
sudo systemctl start a15kb.service
```

The daemon checks temperatures once a second when manual mode is active.
At CPU/GPU 90 C or higher, an invalid CPU reading, or an EC read error, it
attempts to return control to the firmware's gaming profile. That fallback
supersedes the startup snapshot to avoid restoring an unsafe fixed mode.
Temperature checks and userspace cleanup do not replace firmware protection.

The original Qt applet is not validated on Plasma 6. A native Rust desktop
interface is available; it uses the same service and verified fan mapping.
QML dependencies remain optional for building and testing the daemon.

## D-Bus API

`GetThermalInfo` already returns separate RPM values. The new property
`FixedFanSpeeds` has signature `(dd)` for fan 1 and fan 2 normalized setpoints.
Both are validated before either is written. `FixedFanSpeed` remains compatible:
writing it sets both, reading it returns their average. Set the speeds before
selecting fixed mode (`FanMode` 3).

```sh
busctl --system set-property com.offbyond.a15kb /com/offbyond/a15kb/Controller1 \
  com.offbyond.a15kb.Controller1 FixedFanSpeeds '(dd)' 0.70 0.50
busctl --system set-property com.offbyond.a15kb /com/offbyond/a15kb/Controller1 \
  com.offbyond.a15kb.Controller1 FanMode y 3
```

## Remove the installation

First stop the service to restore its snapshot:

```sh
sudo systemctl disable --now a15kb.service
sudo rm /etc/systemd/system/a15kb.service /etc/dbus-1/system.d/com.offbyond.a15kb.conf
sudo rm /usr/local/sbin/a15kb /usr/local/bin/a15kbctl /usr/local/libexec/a15kb-prepare-ec
sudo systemctl daemon-reload
sudo modprobe -r ec_sys
sudo modprobe ec_sys write_support=0
```

No modprobe configuration or out-of-tree module is installed. Disabling/stopping
the service does not by itself unload ec_sys; the last two commands remove its
write capability after all EC clients have closed their handles.

## Observed hardware results — 2026-12-13

Read-only baseline: CPU about 48–51 C, GPU 45–48 C, fan 1 about 2260 RPM,
fan 2 about 2210 RPM. Firmware gaming mode was active, with raw setpoints 57/57.

Enabling GFAN without ADJF did not give independent fixed control. With both
flags, and TENF disabled, raw command B0=180/B1=115 yielded last-five-sample
means of **3695.8 / 4947.2 RPM** (RPM1/RPM2). Swapping to B0=115/B1=180 yielded
**4997.6 / 3646.8 RPM**. CPU stayed at 47–48 C and GPU at 43–45 C.
This identifies the reversed command/telemetry mapping. Startup flags and both
setpoints were restored and verified after each test.

These short idle tests do not validate prolonged load, suspend/resume,
all firmware profiles, or every possible fan command. Keep support experimental.

After mapping commands to the matching RPM channels, the final bounded test
confirmed both directions: commands 180/115 gave means **5014.6 / 3651.6 RPM**;
commands 115/180 gave **3690.8 / 4938.0 RPM**. The means use the last five samples
of each ten-second stage.

The installed service was then tested through D-Bus: `manual 70 50` produced
about **4667 / 3642 RPM** after six seconds. A tuple containing an invalid
10% command was rejected without changing either setpoint. Stopping the
service with SIGTERM restored the startup flags and both setpoints; it was
restarted in the original automatic gaming profile. `a15kbctl status` worked
as the normal desktop user. Boot startup remained disabled.


## Bounded CPU load test

Run `./diagnostics/load-test.py --dry-run` to check the baseline without changing
fan commands or generating load. `./diagnostics/load-test.py` runs eight seconds
of fan warm-up, two 30-second load stages (2 and 4 lower-priority Python workers,
each limited to approximately 60% duty), then eight seconds of cooldown.
Both fan commands are 80% during the test. This is limited CPU load, not a
full CPU/GPU stress test. Mains power and a baseline below 65 C are required.

The script samples the EC temperatures and RPM plus Linux's native coretemp
sensor every second. It stops at 85 C, an invalid sensor value, a fan RPM
outside 501–9999, an unexpected fan mode, or a D-Bus error. Cleanup stops all
workers before restoring the original normal/gaming firmware profile. The
stored manual setpoints remain at 80%; they are inactive in firmware mode.
Stopping the daemon still restores its original startup snapshot.

On 2026-12-13 the complete run recorded 76 warm-up/load/cooldown samples.
Maximum temperatures were EC CPU **49 C**, native CPU **50 C**, GPU **46 C**.
Both fans settled near 5000 RPM at the manual 80% commands. No sensor errors,
fan stops, thermal aborts, or unexpected mode changes occurred. Firmware
gaming mode was restored; subsequent RPMs returned to about 2100 per fan.


## Native Rust desktop interface

The desktop interface is a native Rust/egui executable. It has no Python or Qt
runtime dependency. The daemon and D-Bus protocol are unchanged. Building the
GUI requires Rust 1.95 or later; the tested machine provides Rust 1.96.

```sh
./scripts/install-gui.sh
~/.local/bin/a15kb-gui
```

Find **Aero Control** in the application menu. The installer builds the `gui`
feature and installs the executable in `~/.local/bin`, its desktop entry in
`${XDG_DATA_HOME:-~/.local/share}/applications`, and its icon in the matching
`icons/hicolor/scalable/apps` directory. The executable replaces the previous
Python frontend. No extra driver or boot-start setting is installed.

The frontend exposes four firmware/manual profiles: **Quiet**, **Normal**,
**Gaming** and **Manual**. Both RPM readings remain separate. There is exactly
one manual intensity control; the frontend cannot adjust fan commands
independently. Applying Manual uses the scalar D-Bus property, setting both
fans to the same command before enabling fixed mode. The separate-control API
remains available to other clients, including the diagnostic tooling.

The displayed 0–100 scale is an internal remapping of the controller's allowed
30–100% range: `hardware = 0.30 + 0.70 * displayed / 100`. The hardware floor
and raw command percentages are not displayed in the frontend. The inverse
mapping accounts for upward rounding to the EC's 229-step scale so polling
does not cause the displayed value to drift. In particular, displayed 0 is a
minimum cooling command, not a fan-off command.

Opening the application and moving its slider do not change hardware settings.
Select a profile, adjust the single control if Manual is selected, then click
**Aplicar perfil** (or Ctrl+Enter). Incoming sensor updates preserve unapplied
edits. Closing the application keeps the selected profile. The daemon's manual
thermal fallback remains active independently of the window.

A worker thread communicates directly with the system D-Bus through the Rust
client; the frontend does not launch busctl or parse CLI output. Sensor updates
arrive every two seconds. Failed reads clear stale telemetry and disable apply.
**Iniciar serviço** requests system authentication only when explicitly clicked.
Starting the frontend does not require root. UI rendering sleeps between user
input and data updates.

```sh
cargo test --features gui --lib --bin a15kb-gui --jobs 2
cargo clippy --features gui --lib --bin a15kb-gui -- -D warnings
```

Tests cover the full 0–100 conversion including EC quantization, a single
linked manual command, explicit Quiet selection, slider endpoints, pending
edits during polling, and error recovery. UI interaction tests use egui with a
fake command channel and do not write to hardware.

The separate ignored hardware test requires the running service and the exact
supported machine. It temporarily selects Quiet, then linked manual commands
at displayed 0 and 50, checks both physical command registers, monitors
sensors, and restores the previous firmware-controlled profile on exit:

```sh
cargo test --features gui --lib quiet_and_linked_manual_hardware -- --ignored --nocapture
```

For read-only visual inspection, `a15kb-gui --screenshot PATH.png` captures its
own rendered window after connecting, then closes it. It does not apply a
profile or generate a load. This is a rendering diagnostic, not a screenshot
of unrelated desktop content.

To remove the frontend, delete `~/.local/bin/a15kb-gui`, its desktop entry
`a15kb-fans.desktop` and icon `aero-control.svg` from the user data directories
above. The daemon and terminal controls are installed separately.


### Rust frontend hardware validation — 2026-12-13

All eleven non-hardware Rust tests passed, including both headless UI interaction
tests. Clippy passed with warnings denied. The separate ignored hardware test
was deliberately run once and passed, with the original Gaming mode restored.
CPU stayed at or below 51 C and GPU at or below 47 C.

The Quiet flag remained selected during a five-second idle check. RPM readings
decreased and included a stopped-fan reading of zero. The EC also reported
transient readings of exactly 7000 during this transition; these are retained
as observed telemetry and have not been established as real physical speeds.
This check does not characterize the entire Quiet curve or its CPU/GPU
performance limits.

At displayed manual 0, both EC command registers read 69, and the fans reached
about 2484 / 2469 RPM after five seconds. At displayed manual 50, both registers
read 149 and the fans reached about 4400 / 4364 RPM after five seconds. Equal
commands do not imply identical measured RPM. The original firmware Gaming
profile was restored and checked after the test.

The optimized executable replaced the installed Python frontend. Its desktop
entry passed validation. The application was visually checked using a capture
of its own live rendered window with all four metrics and profile controls.
