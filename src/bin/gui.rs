mod gui_dashboard;
mod gui_updates;
use aero16_control_center_linux::desktop::{self, Backend, Model, Profile, Snapshot, Speed};
#[cfg(test)]
use eframe::egui::Rect;
use eframe::egui::{self, Color32, FontId, Pos2, RichText, Sense, Stroke, Vec2};
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc,
};
use std::thread;
use std::time::{Duration, Instant};

const BG: Color32 = Color32::from_rgb(14, 18, 25);
const CARD: Color32 = Color32::from_rgb(22, 28, 38);
const BORDER: Color32 = Color32::from_rgb(41, 50, 66);
const TEXT: Color32 = Color32::from_rgb(237, 242, 249);
const MUTED: Color32 = Color32::from_rgb(148, 163, 184);
const ACCENT: Color32 = Color32::from_rgb(91, 224, 190);
const BLUE: Color32 = Color32::from_rgb(124, 174, 255);

#[derive(Clone, Copy, Debug)]
enum Command {
    Apply(Profile, Speed),
    StartService,
}
struct Update {
    result: Result<Snapshot, String>,
    applied: bool,
    dashboard: aero16_control_center_linux::telemetry::Dashboard,
}

struct Worker {
    commands: Option<mpsc::SyncSender<Command>>,
    updates: mpsc::Receiver<Update>,
    stop: Arc<AtomicBool>,
    join: Option<thread::JoinHandle<()>>,
}

fn start_service(stop: &AtomicBool) -> anyhow::Result<()> {
    let mut child = std::process::Command::new("pkexec")
        .args([
            "/usr/bin/systemctl",
            "start",
            "aero16-control-center-linux.service",
        ])
        .spawn()?;
    let started = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            anyhow::ensure!(
                status.success(),
                "O início do serviço foi cancelado ou falhou."
            );
            return Ok(());
        }
        if stop.load(Ordering::Relaxed) || started.elapsed() > Duration::from_secs(120) {
            let _ = child.kill();
            let _ = child.wait();
            anyhow::bail!("Autenticação cancelada.");
        }
        thread::sleep(Duration::from_millis(100));
    }
}

impl Worker {
    fn new(ctx: egui::Context) -> Self {
        let (sender, commands) = mpsc::sync_channel::<Command>(1);
        let (updates, receiver) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = Arc::clone(&stop);
        let join = thread::spawn(move || {
            let mut client = None;
            let mut first = true;
            while !worker_stop.load(Ordering::Relaxed) {
                let command = if first {
                    first = false;
                    None
                } else {
                    match commands.recv_timeout(Duration::from_secs(2)) {
                        Ok(command) => Some(command),
                        Err(mpsc::RecvTimeoutError::Timeout) => None,
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                };
                let result = (|| -> anyhow::Result<Snapshot> {
                    if matches!(command, Some(Command::StartService)) {
                        start_service(&worker_stop)?;
                        client = None;
                    }
                    if client.is_none() {
                        client = Some(aero16_control_center_linux::Client::new()?);
                    }
                    let backend = client.as_ref().expect("initialized client");
                    match command {
                        Some(Command::Apply(profile, speed)) => {
                            desktop::apply(backend, profile, speed)
                        }
                        _ => backend.read(),
                    }
                })()
                .map_err(|error| format!("{error:#}"));
                if result.is_err() {
                    client = None;
                }
                if updates
                    .send(Update {
                        result,
                        applied: command.is_some(),
                        dashboard: aero16_control_center_linux::telemetry::Dashboard::collect(),
                    })
                    .is_err()
                {
                    break;
                }
                ctx.request_repaint();
            }
        });
        Self {
            commands: Some(sender),
            updates: receiver,
            stop,
            join: Some(join),
        }
    }

    fn send(&self, command: Command) -> bool {
        self.commands
            .as_ref()
            .is_some_and(|sender| sender.try_send(command).is_ok())
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.commands.take();
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

fn fan_icon(painter: &egui::Painter, center: Pos2, radius: f32, color: Color32) {
    painter.circle_stroke(center, radius, Stroke::new(1.5, color.gamma_multiply(0.4)));
    for index in 0..3 {
        let angle = index as f32 * std::f32::consts::TAU / 3.0 - 0.5;
        let point = center + Vec2::angled(angle) * radius * 0.47;
        painter.circle_filled(point, radius * 0.33, color);
    }
    painter.circle_filled(center, radius * 0.17, BG);
}

fn tile() -> egui::Frame {
    egui::Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(16)
        .inner_margin(20)
}

fn muted(text: &str, size: f32) -> RichText {
    RichText::new(text).size(size).color(MUTED)
}

struct AeroApp {
    supported: bool,
    background: bool,
    releases: gui_updates::UpdatesUi,
    model: Model,
    dashboard: gui_dashboard::Panel,
    worker: Option<Worker>,
    capture: Option<PathBuf>,
    capture_done: Arc<AtomicBool>,
    started: Instant,
    #[cfg(test)]
    targets: [Rect; 6],
}

impl AeroApp {
    fn new(ctx: &egui::Context, capture: Option<PathBuf>, background: bool) -> Self {
        configure_style(ctx);
        let supported = desktop::check_hardware();
        let mut model = Model::default();
        if let Err(error) = &supported {
            model.error = Some(format!("{error:#}"));
        }
        Self {
            supported: supported.is_ok(),
            background,
            releases: if capture.is_some() {
                gui_updates::UpdatesUi::default()
            } else {
                gui_updates::UpdatesUi::new(ctx)
            },
            model,
            dashboard: gui_dashboard::Panel::default(),
            worker: (supported.is_ok() && !background).then(|| Worker::new(ctx.clone())),
            capture,
            capture_done: Arc::new(AtomicBool::new(false)),
            started: Instant::now(),
            #[cfg(test)]
            targets: [Rect::NOTHING; 6],
        }
    }

    fn apply(&mut self) {
        if !self.model.busy
            && self.model.latest.is_some()
            && self.model.dirty
            && self.worker.as_ref().is_some_and(|worker| {
                worker.send(Command::Apply(self.model.selected, self.model.speed))
            })
        {
            self.model.busy = true;
            self.model.error = None;
        }
    }

    fn draw(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let connected = self.model.latest.is_some();
        let can_edit = connected && !self.model.busy;
        egui::Frame::new().fill(BG).inner_margin(28).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(48.0), Sense::hover());
                ui.painter()
                    .rect_filled(rect, 14, Color32::from_rgb(26, 53, 49));
                fan_icon(ui.painter(), rect.center(), 17.0, ACCENT);
                ui.add_space(5.0);
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("AERO 16 CONTROL CENTER")
                            .size(21.0)
                            .strong()
                            .color(TEXT),
                    );
                    ui.label(muted("GIGABYTE AERO 16  /  KE5", 11.0));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    egui::Frame::new()
                        .fill(if connected {
                            Color32::from_rgb(25, 48, 43)
                        } else {
                            CARD
                        })
                        .corner_radius(20)
                        .inner_margin(egui::Margin::symmetric(13, 8))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let (dot, _) =
                                    ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                                ui.painter().circle_filled(
                                    dot.center(),
                                    3.0,
                                    if connected { ACCENT } else { MUTED },
                                );
                                ui.label(
                                    RichText::new(if connected {
                                        "Conectado"
                                    } else if self.model.error.is_some() {
                                        "Sem conexão"
                                    } else {
                                        "Conectando"
                                    })
                                    .size(12.0)
                                    .color(if connected {
                                        ACCENT
                                    } else {
                                        MUTED
                                    }),
                                );
                            });
                        });
                });
            });
            ui.add_space(12.0);
            self.dashboard.navigation(ui);
            ui.add_space(18.0);
            if !self.dashboard.cooling() {
                self.dashboard.draw(ui);
                return;
            }
            ui.label(
                RichText::new("Ventilação do notebook")
                    .size(27.0)
                    .strong()
                    .color(TEXT),
            );
            ui.label(muted("Temperaturas e rotações em tempo real.", 13.0));
            ui.add_space(18.0);
            let metric_width = (ui.available_width() - 3.0 * 12.0) / 4.0;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                let latest = self.model.latest.as_ref();
                let values = [
                    (
                        "CPU",
                        latest.map_or("—".into(), |s| format!("{} °C", s.cpu)),
                        "Temperatura",
                        BLUE,
                    ),
                    (
                        "GPU",
                        latest.map_or("—".into(), |s| {
                            if s.gpu == 0 {
                                "Em repouso".into()
                            } else {
                                format!("{} °C", s.gpu)
                            }
                        }),
                        "Temperatura",
                        BLUE,
                    ),
                    (
                        "VENTOINHA 1",
                        latest.map_or("—".into(), |s| rpm_text(s.rpm.0)),
                        "RPM",
                        ACCENT,
                    ),
                    (
                        "VENTOINHA 2",
                        latest.map_or("—".into(), |s| rpm_text(s.rpm.1)),
                        "RPM",
                        ACCENT,
                    ),
                ];
                for (index, (label, value, unit, color)) in values.into_iter().enumerate() {
                    tile().inner_margin(16).show(ui, |ui| {
                        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                            ui.set_width(metric_width - 34.0);
                            ui.set_min_height(91.0);
                            ui.label(muted(label, 10.0));
                            ui.add_space(10.0);
                            ui.label(
                                RichText::new(value)
                                    .size(if index == 1 && latest.is_some_and(|s| s.gpu == 0) {
                                        18.0
                                    } else {
                                        28.0
                                    })
                                    .strong()
                                    .color(color),
                            );
                            ui.label(muted(unit, 11.0));
                        });
                    });
                }
            });
            ui.add_space(25.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Perfil de ventilação").size(17.0).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let active = self
                        .model
                        .latest
                        .as_ref()
                        .and_then(|s| s.profile)
                        .map_or("—", Profile::title);
                    ui.label(muted(&format!("ATIVO  ·  {active}"), 11.0));
                });
            });
            ui.add_space(11.0);
            let width = (ui.available_width() - 3.0 * 12.0) / 4.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                for (index, profile) in Profile::ALL.into_iter().enumerate() {
                    let selected = self.model.selected == profile;
                    let mut button = egui::Button::new(
                        RichText::new(format!("{}\n{}", profile.title(), profile.description()))
                            .size(14.0)
                            .color(if selected { ACCENT } else { TEXT }),
                    )
                    .min_size(Vec2::new(width, 72.0))
                    .corner_radius(12)
                    .fill(if selected {
                        Color32::from_rgb(26, 48, 44)
                    } else {
                        CARD
                    })
                    .stroke(Stroke::new(
                        if selected { 1.5 } else { 1.0 },
                        if selected { ACCENT } else { BORDER },
                    ));
                    if selected {
                        button = button.selected(true);
                    }
                    let response = ui.add_enabled(can_edit, button);
                    #[cfg(test)]
                    {
                        self.targets[index] = response.rect;
                    }
                    #[cfg(not(test))]
                    let _ = index;
                    if response.clicked() {
                        self.model.select(profile);
                    }
                }
            });
            ui.add_space(18.0);
            tile().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("Intensidade de ventilação")
                                .size(16.0)
                                .strong(),
                        );
                        ui.label(muted("Um único ajuste para as duas ventoinhas.", 12.0));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{}%", self.model.speed.display()))
                                .size(29.0)
                                .strong()
                                .color(if self.model.selected == Profile::Manual {
                                    ACCENT
                                } else {
                                    MUTED
                                }),
                        );
                    });
                });
                ui.add_space(16.0);
                let mut value = self.model.speed.display();
                ui.spacing_mut().slider_width = ui.available_width();
                let slider = ui.add_enabled(
                    can_edit && self.model.selected == Profile::Manual,
                    egui::Slider::new(&mut value, 0..=100)
                        .show_value(false)
                        .trailing_fill(true),
                );
                #[cfg(test)]
                {
                    self.targets[4] = slider.rect;
                }
                if slider.changed() {
                    self.model
                        .edit_speed(Speed::new(value).expect("slider range"));
                }
                ui.horizontal(|ui| {
                    ui.label(muted("0%  ·  Mais silencioso", 11.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(muted("Mais ventilação  ·  100%", 11.0));
                    });
                });
                ui.add_space(9.0);
                ui.label(muted(
                    if self.model.selected == Profile::Manual {
                        "A velocidade só muda quando você aplica o ajuste."
                    } else {
                        "Neste perfil, o notebook ajusta a ventilação automaticamente."
                    },
                    11.0,
                ));
            });
            ui.add_space(18.0);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    if self.model.busy {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Aplicando…");
                        });
                    } else if self.model.error.is_some() {
                        ui.label(
                            RichText::new(if self.supported {
                                "Não foi possível acessar o controlador"
                            } else {
                                "Modelo ou BIOS não validado"
                            })
                            .color(Color32::from_rgb(248, 181, 109))
                            .size(12.0),
                        );
                        ui.label(muted(
                            if self.supported {
                                "Confira se o serviço está em execução."
                            } else {
                                "Compatível com AERO 16 KE5 / P86VE / BIOS FB12."
                            },
                            11.0,
                        ));
                    } else if !connected {
                        ui.label(RichText::new("Conectando ao notebook…").size(12.0));
                        ui.label(muted("Aguardando a primeira leitura dos sensores.", 11.0));
                    } else if self.model.dirty {
                        ui.label(RichText::new("Alterações prontas para aplicar").size(12.0));
                        ui.label(muted(
                            "O perfil ativo continua em uso até você aplicar.",
                            11.0,
                        ));
                    } else {
                        ui.label(RichText::new("Perfil sincronizado").size(12.0));
                        ui.label(muted("Monitoramento em tempo real", 11.0));
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if !self.supported {
                        ui.label(muted("Controle indisponível neste hardware", 12.0));
                    } else if !connected && self.model.error.is_some() && !self.model.busy {
                        if ui
                            .add(
                                egui::Button::new("Iniciar serviço")
                                    .min_size(Vec2::new(170.0, 44.0))
                                    .corner_radius(10),
                            )
                            .clicked()
                            && self
                                .worker
                                .as_ref()
                                .is_some_and(|w| w.send(Command::StartService))
                        {
                            self.model.busy = true;
                        }
                    } else {
                        let apply = ui.add_enabled(
                            can_edit && self.model.dirty,
                            egui::Button::new(
                                RichText::new("Aplicar perfil")
                                    .size(14.0)
                                    .strong()
                                    .color(BG),
                            )
                            .fill(ACCENT)
                            .min_size(Vec2::new(170.0, 44.0))
                            .corner_radius(10),
                        );
                        #[cfg(test)]
                        {
                            self.targets[5] = apply.rect;
                        }
                        if apply.clicked() {
                            self.apply();
                        }
                    }
                });
            });
            if let Some(error) = &self.model.error {
                ui.add_space(6.0);
                ui.collapsing("Detalhes da conexão", |ui| {
                    ui.label(muted(error, 11.0));
                });
            }
            ui.add_space(22.0);
            ui.separator();
            ui.add_space(9.0);
            ui.horizontal(|ui| {
                ui.label(muted("Fechar a janela mantém o perfil aplicado.", 11.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(muted("AERO 16 KE5 · FB12", 11.0));
                });
            });
        });
        if self.dashboard.cooling()
            && ctx.input(|input| input.modifiers.ctrl && input.key_pressed(egui::Key::Enter))
        {
            self.apply();
        }
    }
}

impl eframe::App for AeroApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.releases.logic(ctx);
        if self.background {
            if self.releases.open {
                self.background = false;
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                if self.supported {
                    self.worker = Some(Worker::new(ctx.clone()));
                }
            } else if self.releases.background_finished() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        if let Some(worker) = &self.worker {
            while let Ok(update) = worker.updates.try_recv() {
                self.dashboard.receive(update.dashboard);
                self.model.receive(update.result, update.applied);
            }
        }
        if self.capture_done.load(Ordering::Relaxed) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if (self.model.latest.is_some() || self.model.error.is_some())
            && self.started.elapsed() > Duration::from_millis(600)
        {
            if let Some(path) = self.capture.take() {
                let done = Arc::clone(&self.capture_done);
                let context = ctx.clone();
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
                    egui::ScreenshotCallback::new(move |image| {
                        if let Err(error) = save_png(&path, &image) {
                            eprintln!("Screenshot: {error:#}");
                        }
                        done.store(true, Ordering::Relaxed);
                        context.request_repaint();
                    }),
                ));
            }
        }
        if self.capture.is_some() {
            ctx.request_repaint_after(Duration::from_millis(200));
            if self.started.elapsed() > Duration::from_secs(15) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.releases.toolbar(ui);
        ui.separator();
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| self.draw(ui));
        self.releases.draw(ui.ctx());
    }
}

fn configure_style(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BG;
    visuals.window_fill = CARD;
    visuals.override_text_color = Some(TEXT);
    visuals.selection.bg_fill = Color32::from_rgb(27, 58, 50);
    visuals.selection.stroke = Stroke::new(1.0, ACCENT);
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(45, 55, 72);
    visuals.widgets.active.bg_fill = ACCENT;
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(54, 77, 76);
    ctx.set_visuals(visuals);
    ctx.set_theme(egui::Theme::Dark);
    ctx.style_mut_of(egui::Theme::Dark, |style| {
        style.spacing.item_spacing = Vec2::new(10.0, 7.0);
        style.spacing.interact_size.y = 28.0;
        style
            .text_styles
            .insert(egui::TextStyle::Body, FontId::proportional(13.0));
        style
            .text_styles
            .insert(egui::TextStyle::Button, FontId::proportional(13.0));
        style
            .text_styles
            .insert(egui::TextStyle::Small, FontId::proportional(11.0));
    });
}

fn app_icon() -> egui::IconData {
    let mut rgba = Vec::with_capacity(64 * 64 * 4);
    for y in 0..64 {
        for x in 0..64 {
            let point = Vec2::new(x as f32 + 0.5 - 32.0, y as f32 + 0.5 - 32.0);
            let corner = Vec2::new(
                (point.x.abs() - 16.0).max(0.0),
                (point.y.abs() - 16.0).max(0.0),
            );
            let mut color = if corner.length() > 15.0 {
                Color32::TRANSPARENT
            } else {
                Color32::from_rgb(21, 31, 41)
            };
            if (point.length() - 23.0).abs() < 0.8 {
                color = Color32::from_rgb(53, 94, 86);
            }
            for index in 0..3 {
                let center = Vec2::angled(index as f32 * std::f32::consts::TAU / 3.0 - 0.5) * 10.0;
                if (point - center).length() < 7.0 {
                    color = ACCENT;
                }
            }
            if point.length() < 3.5 {
                color = BG;
            }
            rgba.extend_from_slice(&color.to_array());
        }
    }
    egui::IconData {
        rgba,
        width: 64,
        height: 64,
    }
}

fn rpm_text(value: u16) -> String {
    if value < 1000 {
        value.to_string()
    } else {
        format!("{}.{:03}", value / 1000, value % 1000)
    }
}

fn save_png(path: &std::path::Path, image: &egui::ColorImage) -> anyhow::Result<()> {
    let writer = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut encoder = png::Encoder::new(
        writer,
        image.resolution()[0] as u32,
        image.resolution()[1] as u32,
    );
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    let pixels: Vec<u8> = image
        .pixels()
        .iter()
        .flat_map(|pixel| pixel.to_array())
        .collect();
    writer.write_image_data(&pixels)?;
    writer.finish()?;
    Ok(())
}

fn main() -> anyhow::Result<()> {
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!(
            "aero16-control-center-linux {}",
            aero16_control_center_linux::VERSION
        );
        return Ok(());
    }
    if std::env::args().nth(1).as_deref() == Some("--help") {
        println!("Usage: aero16-control-center-linux [--version | --help | --background-update | --screenshot PATH]");
        return Ok(());
    }
    let mut args = std::env::args().skip(1);
    let mut background = false;
    let capture = match args.next().as_deref() {
        None => None,
        Some("--background-update") => {
            background = true;
            None
        }
        Some("--screenshot") => Some(PathBuf::from(
            args.next()
                .ok_or_else(|| anyhow::anyhow!("missing screenshot path"))?,
        )),
        Some(_) => anyhow::bail!(
            "Usage: aero16-control-center-linux [--background-update | --screenshot PATH]"
        ),
    };
    anyhow::ensure!(args.next().is_none(), "too many arguments");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_visible(!background)
            .with_title("Aero 16 Control Center")
            .with_app_id("io.github.rhafaelcm.Aero16ControlCenterLinux")
            .with_icon(app_icon())
            .with_inner_size([920.0, 840.0])
            .with_min_inner_size([720.0, 640.0]),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "Aero 16 Control Center",
        options,
        Box::new(move |cc| Ok(Box::new(AeroApp::new(&cc.egui_ctx, capture, background)))),
    )
    .map_err(|error| anyhow::anyhow!("{error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(ctx: &egui::Context) -> (AeroApp, mpsc::Receiver<Command>) {
        configure_style(ctx);
        let (sender, commands) = mpsc::sync_channel(1);
        let (_, updates) = mpsc::channel();
        let worker = Worker {
            commands: Some(sender),
            updates,
            stop: Arc::new(AtomicBool::new(false)),
            join: None,
        };
        let mut model = Model::default();
        model.receive(
            Ok(Snapshot {
                cpu: 47,
                gpu: 44,
                rpm: (2200, 2100),
                profile: Some(Profile::Gaming),
                speed: Speed::new(50).unwrap(),
            }),
            false,
        );
        (
            AeroApp {
                supported: true,
                background: false,
                releases: gui_updates::UpdatesUi::default(),
                model,
                dashboard: gui_dashboard::Panel::default(),
                worker: Some(worker),
                capture: None,
                capture_done: Arc::new(AtomicBool::new(false)),
                started: Instant::now(),
                targets: [Rect::NOTHING; 6],
            },
            commands,
        )
    }

    fn frame(ctx: &egui::Context, app: &mut AeroApp, events: Vec<egui::Event>) {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(920.0, 1000.0))),
            events,
            ..Default::default()
        };
        ctx.run_ui(input, |ui| app.draw(ui))
            .drop_without_applying_deltas();
    }

    fn click(ctx: &egui::Context, app: &mut AeroApp, point: Pos2) {
        frame(ctx, app, vec![egui::Event::PointerMoved(point)]);
        for pressed in [true, false] {
            frame(
                ctx,
                app,
                vec![egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                }],
            );
        }
    }

    #[test]
    fn quiet_selection_requires_explicit_apply() {
        let ctx = egui::Context::default();
        let (mut app, commands) = app(&ctx);
        frame(&ctx, &mut app, vec![]);
        let quiet = app.targets[0].center();
        click(&ctx, &mut app, quiet);
        assert_eq!(app.model.selected, Profile::Quiet);
        assert!(commands.try_recv().is_err());
        let apply = app.targets[5].center();
        click(&ctx, &mut app, apply);
        assert!(matches!(
            commands.try_recv(),
            Ok(Command::Apply(Profile::Quiet, _))
        ));
        assert!(app.model.busy);
    }

    #[test]
    fn one_slider_reaches_both_display_endpoints_and_emits_one_linked_command() {
        let ctx = egui::Context::default();
        let (mut app, commands) = app(&ctx);
        frame(&ctx, &mut app, vec![]);
        let manual = app.targets[3].center();
        click(&ctx, &mut app, manual);
        let slider = app.targets[4];
        click(
            &ctx,
            &mut app,
            Pos2::new(slider.left() + 1.0, slider.center().y),
        );
        assert_eq!(app.model.speed.display(), 0);
        click(
            &ctx,
            &mut app,
            Pos2::new(slider.right() - 1.0, slider.center().y),
        );
        assert_eq!(app.model.speed.display(), 100);
        assert!(commands.try_recv().is_err());
        let apply = app.targets[5].center();
        click(&ctx, &mut app, apply);
        assert!(
            matches!(commands.try_recv(), Ok(Command::Apply(Profile::Manual, speed)) if speed.display() == 100)
        );
    }
}
