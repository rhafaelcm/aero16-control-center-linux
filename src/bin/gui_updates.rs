use aero16_control_center_linux::{
    updates::{self, Check},
    VERSION,
};
use eframe::egui;
use std::{
    fs,
    path::PathBuf,
    process::{Command, Stdio},
    sync::mpsc,
    thread,
};

enum Event {
    Checked(Result<Check, String>),
    Installed(Result<(), String>),
}
pub struct UpdatesUi {
    pub open: bool,
    check: Option<Check>,
    error: Option<String>,
    checking: bool,
    pub installing: bool,
    installed: bool,
    confirm: bool,
    sender: mpsc::Sender<Event>,
    receiver: mpsc::Receiver<Event>,
}
impl Default for UpdatesUi {
    fn default() -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            open: false,
            check: None,
            error: None,
            checking: false,
            installing: false,
            installed: false,
            confirm: false,
            sender,
            receiver,
        }
    }
}
impl UpdatesUi {
    pub fn new(ctx: &egui::Context) -> Self {
        let mut ui = Self {
            check: updates::load_cache(),
            ..Default::default()
        };
        if let Some(check) = &ui.check {
            ui.error = check.last_error.clone();
            ui.open = check.available();
        }
        if updates::should_check(ui.check.as_ref().map(|c| c.checked_at), updates::now()) {
            ui.check(ctx);
        }
        ui
    }
    fn check(&mut self, ctx: &egui::Context) {
        if self.checking || self.installing {
            return;
        }
        self.checking = true;
        self.error = None;
        let sender = self.sender.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let result = updates::check_and_cache().map_err(|e| format!("{e:#}"));
            let _ = sender.send(Event::Checked(result));
            ctx.request_repaint();
        });
    }
    fn install(&mut self, ctx: &egui::Context) {
        let Some(version) = self
            .check
            .as_ref()
            .filter(|c| c.available())
            .and_then(|c| c.latest.clone())
        else {
            return;
        };
        self.installing = true;
        self.confirm = false;
        self.error = None;
        let sender = self.sender.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let result = (|| -> anyhow::Result<()> {
                // Regular file descriptors keep package-manager output valid even
                // if the desktop process exits unexpectedly during a transaction.
                let cache = std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".cache"))
                    .join(updates::PACKAGE);
                fs::create_dir_all(&cache)?;
                let log = fs::OpenOptions::new().create(true).append(true).open(cache.join("install.log"))?;
                let status = Command::new("pkexec").args([updates::HELPER, "--target-version", &version])
                    .stdin(Stdio::null()).stdout(Stdio::from(log.try_clone()?)).stderr(Stdio::from(log)).status()?;
                anyhow::ensure!(status.success(), "A atualização foi cancelada ou falhou. Consulte o arquivo install.log no cache do aplicativo.");
                Ok(())
            })().map_err(|e| format!("{e:#}"));
            let _ = sender.send(Event::Installed(result));
            ctx.request_repaint();
        });
    }
    pub fn logic(&mut self, ctx: &egui::Context) {
        while let Ok(event) = self.receiver.try_recv() {
            match event {
                Event::Checked(result) => {
                    self.checking = false;
                    match result {
                        Ok(check) => {
                            if check.available() {
                                self.open = true;
                            }
                            self.check = Some(check);
                            self.error = None;
                        }
                        Err(error) => self.error = Some(error),
                    }
                }
                Event::Installed(result) => {
                    self.installing = false;
                    match result {
                        Ok(()) => self.installed = true,
                        Err(error) => self.error = Some(error),
                    }
                }
            }
        }
        if self.installing && ctx.input(|input| input.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.open = true;
        }
    }
    pub fn launcher(&mut self, ui: &mut egui::Ui) {
        let text = if self.check.as_ref().is_some_and(Check::available) && !self.installed {
            "● Atualização disponível"
        } else {
            "Sobre e atualizações"
        };
        if ui.small_button(text).clicked() {
            self.open = true;
        }
        ui.weak(format!("v{VERSION}"));
    }
    pub fn draw(&mut self, ctx: &egui::Context) {
        if !self.open {
            return;
        }
        let mut open = true;
        egui::Window::new("Sobre e atualizações").open(&mut open).collapsible(false)
            .default_width(520.0).resizable(false).show(ctx, |ui| {
                ui.heading("Aero 16 Control Center");
                ui.label(format!("Versão instalada: {VERSION}"));
                ui.label("Controle de ventilação para GIGABYTE AERO 16 KE5 / FB12.");
                ui.add_space(8.0);
                ui.hyperlink_to("Projeto e Releases no GitHub", updates::RELEASES_URL);
                ui.hyperlink_to("Baseado em mjguynn/a15kb · Licença MIT", "https://github.com/mjguynn/a15kb");
                ui.separator();
                if self.installed {
                    ui.colored_label(egui::Color32::LIGHT_GREEN, "Atualização instalada. Reabra o aplicativo para usar a nova versão.");
                    if ui.button("Reabrir aplicativo").clicked() {
                        match Command::new("/usr/bin/aero16-control-center-linux").spawn() {
                            Ok(_) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                            Err(error) => self.error = Some(error.to_string()),
                        }
                    }
                } else if let Some(check) = &self.check {
                    if let Some(latest) = &check.latest {
                        ui.label(format!("Última versão publicada: {latest}"));
                        if check.available() { ui.colored_label(egui::Color32::LIGHT_GREEN, "Uma nova versão está disponível."); }
                        else if self.error.is_none() {
                            if !check.package_available { ui.label("A Release publicada ainda não oferece um pacote compatível para atualização neste sistema."); }
                            else { ui.label("Você está usando a versão mais recente disponível para este sistema."); }
                        }
                        ui.hyperlink_to("Abrir notas da versão", &check.release_url);
                        if !check.notes.is_empty() {
                            ui.collapsing("Notas da versão", |ui| {
                                egui::ScrollArea::vertical().max_height(160.0).show(ui, |ui| { ui.label(&check.notes); });
                            });
                        }
                    } else { ui.label("Ainda não há uma versão estável publicada."); }
                    let elapsed = updates::now().saturating_sub(check.checked_at);
                    ui.weak(if elapsed < 60 { "Última consulta: agora".into() } else { format!("Última consulta: há {} minutos", elapsed / 60) });
                }
                if let Some(error) = &self.error { ui.colored_label(egui::Color32::LIGHT_RED, error); }
                if self.checking { ui.horizontal(|ui| { ui.spinner(); ui.label("Consultando o GitHub…"); }); }
                if self.installing {
                    ui.horizontal(|ui| { ui.spinner(); ui.label("Aguarde a autenticação e a instalação pelo sistema…"); });
                } else if !self.installed {
                    ui.horizontal(|ui| {
                        if ui.add_enabled(!self.checking, egui::Button::new("Verificar atualizações")).clicked() { self.check(ctx); }
                        if self.check.as_ref().is_some_and(Check::available) {
                            let enabled = std::path::Path::new(updates::HELPER).is_file();
                            if ui.add_enabled(enabled && !self.checking, egui::Button::new("Instalar atualização")).clicked() { self.confirm = true; }
                            if !enabled { ui.weak("Instale o pacote para habilitar a atualização integrada."); }
                        }
                    });
                    if self.confirm {
                        ui.add_space(8.0);
                        ui.label("Instalar a nova versão? O sistema solicitará autenticação administrativa e atualizará o serviço.");
                        ui.horizontal(|ui| {
                            if ui.button("Confirmar instalação").clicked() { self.install(ctx); }
                            if ui.button("Cancelar").clicked() { self.confirm = false; }
                        });
                    }
                }
                ui.add_space(8.0);
                ui.weak("A consulta automática ocorre no máximo uma vez por dia. Nenhuma atualização é instalada sem sua confirmação.");
            });
        if !self.installing {
            self.open = open;
        }
    }
}
