use aero16_control_center_linux::{
    updates::{self, Check},
    VERSION,
};
use eframe::egui;
use std::{
    fs,
    os::unix::fs::OpenOptionsExt,
    process::{Command, Stdio},
    sync::mpsc,
    thread,
};

enum Event {
    Checked(Result<Check, String>),
    Installed(Result<String, String>),
}

pub struct UpdatesUi {
    pub open: bool,
    check: Option<Check>,
    error: Option<String>,
    notice: Option<String>,
    checking: bool,
    pub installing: bool,
    installed_version: Option<String>,
    lock: Option<fs::File>,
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
            notice: None,
            checking: false,
            installing: false,
            installed_version: None,
            lock: None,
            sender,
            receiver,
        }
    }
}

impl UpdatesUi {
    pub fn new(ctx: &egui::Context) -> Self {
        let ui = Self::with_initial_check(updates::load_cache(), |ui| ui.check(ctx));
        ctx.request_repaint();
        ui
    }

    fn with_initial_check(check: Option<Check>, start: impl FnOnce(&mut Self)) -> Self {
        let mut ui = Self {
            check,
            ..Default::default()
        };
        // Exactly one check per visible application launch; retries still
        // respect server pauses. Results only notify, never install.
        start(&mut ui);
        ui
    }

    fn display_version(&self) -> &str {
        self.installed_version.as_deref().unwrap_or(VERSION)
    }

    fn acquire_lock(&mut self) -> anyhow::Result<bool> {
        if self.lock.is_some() {
            return Ok(true);
        }
        let cache = updates::cache_directory()
            .ok_or_else(|| anyhow::anyhow!("Diretório de cache do usuário indisponível."))?;
        fs::create_dir_all(&cache)?;
        let file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(cache.join("update-session.lock"))?;
        match fs2::FileExt::try_lock_exclusive(&file) {
            Ok(()) => {
                self.lock = Some(file);
                Ok(true)
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => Ok(false),
            Err(error) => Err(error.into()),
        }
    }

    fn check(&mut self, ctx: &egui::Context) {
        if self.checking || self.installing {
            return;
        }
        self.error = None;
        self.notice = None;
        match self.acquire_lock() {
            Ok(true) => {}
            Ok(false) => {
                self.notice =
                    Some("Outra janela já está verificando ou instalando uma atualização.".into());
                return;
            }
            Err(error) => {
                self.error = Some(format!("{error:#}"));
                return;
            }
        }
        self.checking = true;
        let sender = self.sender.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let result = updates::check_and_cache().map_err(|e| format!("{e:#}"));
            let _ = sender.send(Event::Checked(result));
            ctx.request_repaint();
        });
    }

    // Keep the decision separate from process creation so CI can exercise it
    // without starting a network request, pkexec or a package manager.
    fn accept_check(&mut self, result: Result<Check, String>) {
        self.checking = false;
        self.notice = None;
        self.lock.take();
        match result {
            Ok(check) => {
                let available = check.available();
                self.error = None;
                self.notice = Some(if available {
                    format!(
                        "Atualização disponível: versão {}",
                        check.latest.as_deref().unwrap_or("—")
                    )
                } else if check.latest.is_none() {
                    "Ainda não há uma versão estável publicada.".into()
                } else if !check.package_available {
                    "Não há pacote de atualização compatível com este sistema.".into()
                } else {
                    "Você está usando a versão mais recente.".into()
                });
                self.check = Some(check);
            }
            Err(error) => {
                // Do not install from a stale successful check after a failure.
                if let Some(check) = &mut self.check {
                    check.last_error = Some(error.clone());
                }
                self.error = Some(error);
            }
        }
    }

    fn install(&mut self, ctx: &egui::Context) {
        if self.installing || self.checking {
            return;
        }
        let Some(version) = self
            .check
            .as_ref()
            .filter(|c| c.available())
            .and_then(|c| c.latest.clone())
        else {
            return;
        };
        if !std::path::Path::new(updates::HELPER).is_file() {
            self.error = Some(
                "Instale o pacote DEB ou RPM para habilitar a instalação pela interface.".into(),
            );
            self.open = true;
            self.lock.take();
            return;
        }
        match self.acquire_lock() {
            Ok(true) => {}
            Ok(false) => {
                self.notice = Some("Uma atualização já está em andamento em outra janela.".into());
                return;
            }
            Err(error) => {
                self.error = Some(format!("{error:#}"));
                self.open = true;
                return;
            }
        }
        self.installing = true;
        self.open = true;
        self.error = None;
        let sender = self.sender.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let result = (|| -> anyhow::Result<String> {
                let cache = updates::cache_directory().ok_or_else(|| anyhow::anyhow!("Diretório de cache indisponível."))?;
                fs::create_dir_all(&cache)?;
                let log = fs::OpenOptions::new().create(true).append(true).mode(0o600).open(cache.join("install.log"))?;
                // Regular descriptors survive the old GUI binary being replaced.
                let status = updates::installation_command(&version)
                    .stdin(Stdio::null()).stdout(Stdio::from(log.try_clone()?)).stderr(Stdio::from(log)).status()?;
                anyhow::ensure!(status.success(), "A atualização foi cancelada ou falhou. Consulte install.log no cache do aplicativo e tente novamente.");
                Ok(version)
            })().map_err(|e| format!("{e:#}"));
            let _ = sender.send(Event::Installed(result));
            ctx.request_repaint();
        });
    }

    pub fn logic(&mut self, ctx: &egui::Context) {
        while let Ok(event) = self.receiver.try_recv() {
            match event {
                Event::Checked(result) => self.accept_check(result),
                Event::Installed(result) => {
                    self.installing = false;
                    self.lock.take();
                    self.open = true;
                    match result {
                        Ok(version) => {
                            self.notice = Some(format!("Versão {version} instalada com sucesso."));
                            self.installed_version = Some(version);
                            self.reopen(ctx);
                        }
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

    fn reopen(&mut self, ctx: &egui::Context) {
        match Command::new("/usr/bin/aero16-control-center-linux").spawn() {
            Ok(_) => {
                self.open = false;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(error) => {
                self.error = Some(format!(
                    "Atualização instalada, mas não foi possível reabrir: {error}"
                ));
                self.open = true;
            }
        }
    }

    pub fn toolbar(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(20, 9))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "Versão instalada: v{}",
                            self.display_version()
                        ))
                        .strong(),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let label = if self.installing {
                            "Instalando atualização…"
                        } else if self.checking {
                            "Verificando atualizações…"
                        } else {
                            "Verificar atualizações"
                        };
                        if ui
                            .add_enabled(
                                !self.checking
                                    && !self.installing
                                    && self.installed_version.is_none(),
                                egui::Button::new(label),
                            )
                            .on_hover_text(
                                "Consulta a última versão disponível, sem baixar ou instalar.",
                            )
                            .clicked()
                        {
                            self.check(&ctx);
                        }
                        if ui.button("Sobre").clicked() {
                            self.open = true;
                        }
                        if self.checking || self.installing {
                            ui.spinner();
                        }
                    });
                });
                if let Some(error) = &self.error {
                    ui.colored_label(egui::Color32::LIGHT_RED, error);
                } else if let Some(notice) = &self.notice {
                    ui.weak(notice);
                }
                self.update_button(ui);
            });
    }

    fn update_button(&mut self, ui: &mut egui::Ui) {
        if self.installed_version.is_none() && self.check.as_ref().is_some_and(Check::available)
            && ui.add_enabled(!self.checking && !self.installing, egui::Button::new("Atualizar agora"))
                .on_hover_text("Baixa, verifica e instala a versão escolhida. O Linux poderá solicitar autenticação.")
                .clicked() {
                self.install(ui.ctx());
        }
    }

    pub fn draw(&mut self, ctx: &egui::Context) {
        if !self.open {
            return;
        }
        let mut open = true;
        egui::Window::new("Sobre e atualizações").open(&mut open).collapsible(false)
            .default_width(520.0).resizable(false).show(ctx, |ui| {
                ui.heading("Aero 16 Control Center");
                ui.label(format!("Versão instalada: {}", self.display_version()));
                ui.label("Controle de ventilação para GIGABYTE AERO 16 KE5 / FB12.");
                ui.add_space(8.0);
                ui.hyperlink_to("Projeto e Releases no GitHub", updates::RELEASES_URL);
                ui.hyperlink_to("Baseado em mjguynn/a15kb · Licença MIT", "https://github.com/mjguynn/a15kb");
                ui.separator();
                if self.installed_version.is_some() {
                    ui.colored_label(egui::Color32::LIGHT_GREEN, "Atualização instalada. Reabra o aplicativo para carregar a nova versão.");
                    if ui.button("Reabrir aplicativo").clicked() {
                        self.reopen(ctx);
                    }
                } else if let Some(check) = &self.check {
                    if let Some(latest) = &check.latest {
                        ui.label(format!("Última versão publicada: {latest}"));
                        ui.hyperlink_to("Abrir notas da versão", &check.release_url);
                        if !check.notes.is_empty() {
                            ui.collapsing("Notas da versão", |ui| {
                                egui::ScrollArea::vertical().max_height(160.0).show(ui, |ui| { ui.label(&check.notes); });
                            });
                        }
                    }
                }
                if let Some(notice) = &self.notice { ui.label(notice); }
                if let Some(error) = &self.error { ui.colored_label(egui::Color32::LIGHT_RED, error); }
                if self.checking { ui.horizontal(|ui| { ui.spinner(); ui.label("Consultando o GitHub…"); }); }
                if self.installing {
                    ui.horizontal(|ui| { ui.spinner(); ui.label("Aguarde a autenticação e a instalação pelo sistema…"); });
                } else if self.installed_version.is_none() {
                    if ui.add_enabled(!self.checking, egui::Button::new("Verificar atualizações")).clicked() {
                        self.check(ctx);
                    }
                    self.update_button(ui);
                }
                ui.add_space(8.0);
                ui.weak("A consulta ocorre uma vez a cada abertura desta interface ou pelo botão Verificar atualizações. Download e instalação só começam ao clicar em Atualizar agora. Pausas pedidas pelo servidor são respeitadas.");
            });
        if !self.installing {
            self.open = open;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn newer() -> Check {
        let current = semver::Version::parse(VERSION).unwrap();
        Check {
            latest: Some(semver::Version::new(current.major, current.minor + 1, 0).to_string()),
            release_url: updates::RELEASES_URL.into(),
            notes: String::new(),
            checked_at: updates::now(),
            package_available: true,
            last_error: None,
            retry_at: 0,
        }
    }

    #[test]
    fn completed_checks_only_notify_and_never_start_installation() {
        let ctx = egui::Context::default();
        let mut ui = UpdatesUi::default();
        ui.sender.send(Event::Checked(Ok(newer()))).unwrap();
        ui.logic(&ctx);
        assert!(ui.check.as_ref().unwrap().available());
        assert!(ui
            .notice
            .as_ref()
            .unwrap()
            .contains("Atualização disponível"));
        assert!(!ui.installing);
        assert!(!ui.open);
        assert!(ui.lock.is_none());
        ui.sender
            .send(Event::Checked(Err("offline".into())))
            .unwrap();
        ui.logic(&ctx);
        assert!(!ui.check.as_ref().unwrap().available());
        assert!(ui.error.is_some());
        assert!(!ui.installing);
    }

    #[test]
    fn every_opening_requests_one_check_even_with_a_recent_cache() {
        let ctx = egui::Context::default();
        let mut requests = 0;
        for _ in 0..2 {
            let mut ui = UpdatesUi::with_initial_check(Some(newer()), |_| requests += 1);
            for _ in 0..3 {
                ui.logic(&ctx);
                ctx.run_ui(Default::default(), |panel| ui.toolbar(panel))
                    .drop_without_applying_deltas();
            }
        }
        assert_eq!(requests, 2);
    }

    #[test]
    fn cancelled_installation_never_retries_automatically() {
        let ctx = egui::Context::default();
        let mut ui = UpdatesUi {
            check: Some(newer()),
            installing: true,
            ..Default::default()
        };
        ui.sender
            .send(Event::Installed(Err("Autenticação cancelada".into())))
            .unwrap();
        for _ in 0..3 {
            ui.logic(&ctx);
        }
        assert!(!ui.installing);
        assert!(ui.error.as_ref().unwrap().contains("cancelada"));
        assert!(ui.installed_version.is_none());
        assert!(ui.receiver.try_recv().is_err());
    }

    #[test]
    fn installed_version_is_visible_instead_of_the_old_running_version() {
        let mut ui = UpdatesUi::default();
        assert_eq!(ui.display_version(), VERSION);
        ui.installed_version = Some("99.0.0".into());
        assert_eq!(ui.display_version(), "99.0.0");
    }
}
