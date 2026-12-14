use aero16_control_center_linux::telemetry::{Battery, Dashboard, Temperature};
use eframe::egui::{self, RichText};
use std::time::{Duration, Instant};

use super::{muted, tile, ACCENT, BLUE, TEXT};

#[derive(Default, PartialEq, Eq, Clone, Copy)]
enum Page {
    #[default]
    Cooling,
    Sensors,
    Battery,
}

#[derive(Default)]
pub(super) struct Panel {
    page: Page,
    data: Option<Dashboard>,
    updated: Option<Instant>,
}

impl Panel {
    pub(super) fn receive(&mut self, data: Dashboard) {
        self.data = Some(data);
        self.updated = Some(Instant::now());
    }

    pub(super) fn cooling(&self) -> bool {
        self.page == Page::Cooling
    }

    pub(super) fn navigation(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            for (page, title) in [
                (Page::Cooling, "Ventilação"),
                (Page::Sensors, "Sensores"),
                (Page::Battery, "Bateria"),
            ] {
                ui.selectable_value(&mut self.page, page, RichText::new(title).size(14.0));
            }
        });
    }

    pub(super) fn draw(&self, ui: &mut egui::Ui) {
        let Some(data) = &self.data else {
            ui.label(muted("Aguardando a primeira leitura do sistema…", 13.0));
            return;
        };
        if self
            .updated
            .is_none_or(|time| time.elapsed() > Duration::from_secs(10))
        {
            ui.label("As leituras estão atrasadas. Aguardando nova coleta.");
            return;
        }
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(if self.page == Page::Sensors {
                    "Sensores do notebook"
                } else {
                    "Bateria e alimentação"
                })
                .size(25.0)
                .strong()
                .color(TEXT),
            );
        });
        ui.label(muted("Atualização automática · leitura do sistema", 12.0));
        ui.add_space(20.0);
        match self.page {
            Page::Sensors => sensors(ui, data),
            Page::Battery => batteries(ui, data),
            Page::Cooling => {}
        }
    }
}

fn value(value: Option<f64>, unit: &str, precision: usize) -> String {
    value.map_or_else(
        || "Indisponível".into(),
        |n| format!("{n:.precision$} {unit}"),
    )
}

fn metric(ui: &mut egui::Ui, label: &str, reading: &str, detail: &str) {
    tile().inner_margin(16).show(ui, |ui| {
        ui.set_width((ui.available_width() - 2.0).max(0.0));
        ui.set_min_height(85.0);
        ui.label(muted(label, 11.0));
        ui.add_space(7.0);
        ui.label(
            RichText::new(reading)
                .size(if reading == "Indisponível" {
                    17.0
                } else {
                    25.0
                })
                .strong()
                .color(BLUE),
        );
        ui.label(muted(detail, 11.0));
    });
}

fn temperature_card(ui: &mut egui::Ui, title: &str, sensor: Option<&Temperature>) {
    metric(
        ui,
        title,
        &value(sensor.map(|s| s.celsius), "°C", 1),
        sensor.map_or("Sem leitura disponível", |s| &s.source),
    );
}

fn sensors(ui: &mut egui::Ui, data: &Dashboard) {
    ui.columns(3, |columns| {
        temperature_card(
            &mut columns[0],
            "PACOTE DA CPU",
            data.temperatures
                .iter()
                .find(|s| s.source == "coretemp" && s.label == "Pacote da CPU"),
        );
        temperature_card(
            &mut columns[1],
            "ARMAZENAMENTO",
            data.temperatures.iter().find(|s| s.source == "nvme"),
        );
        temperature_card(
            &mut columns[2],
            "WI-FI",
            data.temperatures
                .iter()
                .find(|s| s.source.starts_with("iwlwifi")),
        );
    });
    ui.add_space(20.0);
    let mut cores: Vec<_> = data
        .temperatures
        .iter()
        .filter(|s| s.source == "coretemp" && s.label != "Pacote da CPU")
        .collect();
    cores.sort_by_key(|s| {
        s.label
            .split_whitespace()
            .next_back()
            .and_then(|n| n.parse::<u32>().ok())
            .unwrap_or(u32::MAX)
    });
    ui.label(
        RichText::new(format!("Núcleos da CPU · {} leituras", cores.len()))
            .size(17.0)
            .strong(),
    );
    ui.add_space(10.0);
    if cores.is_empty() {
        ui.label(muted("Não há leituras individuais disponíveis.", 12.0));
    }
    let columns = if ui.available_width() >= 800.0 { 4 } else { 3 };
    for row in cores.chunks(columns) {
        ui.columns(columns, |cells| {
            for (sensor, cell) in row.iter().zip(cells) {
                tile().inner_margin(12).show(cell, |ui| {
                    ui.set_width((ui.available_width() - 2.0).max(0.0));
                    ui.label(muted(&sensor.label, 11.0));
                    ui.label(
                        RichText::new(format!("{:.1} °C", sensor.celsius))
                            .size(21.0)
                            .color(if sensor.alarm == Some(true) {
                                egui::Color32::LIGHT_RED
                            } else {
                                ACCENT
                            }),
                    );
                });
            }
        });
        ui.add_space(8.0);
    }
    ui.add_space(12.0);
    tile().show(ui, |ui| {
        ui.set_width((ui.available_width() - 2.0).max(0.0));
        ui.label(RichText::new("Tela e conectividade").size(16.0).strong());
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(muted("Brilho atual da tela", 12.0));
            ui.label(value(data.display_brightness, "%", 0));
        });
        for radio in &data.radios {
            ui.horizontal(|ui| {
                ui.label(muted(&radio.label, 12.0));
                ui.label(if radio.blocked {
                    "Rádio bloqueado"
                } else {
                    "Rádio habilitado"
                });
            });
        }
    });
    ui.add_space(18.0);
    ui.collapsing("Fontes, limites e alertas dos sensores", |ui| {
        ui.label(muted(
            "Limites informados pelo driver. Não representam máximas e mínimas registradas.",
            11.0,
        ));
        for sensor in &data.temperatures {
            ui.add_space(7.0);
            ui.label(RichText::new(&sensor.label).strong())
                .on_hover_text(&sensor.id);
            ui.label(muted(
                &format!(
                    "{} · {} · limite alto {} · crítico {} · alerta {}",
                    sensor.source,
                    value(Some(sensor.celsius), "°C", 1),
                    value(sensor.high, "°C", 1),
                    value(sensor.critical, "°C", 1),
                    match sensor.alarm {
                        Some(true) => "ativo",
                        Some(false) => "inativo",
                        None => "indisponível",
                    }
                ),
                11.0,
            ));
        }
    });
}

fn status(battery: &Battery) -> &'static str {
    match battery.status.as_str() {
        "Full" => "Carga completa",
        "Charging" => "Carregando",
        "Discharging" => "Em uso pela bateria",
        "Not charging" => "Sem carregamento",
        _ => "Estado indisponível",
    }
}

fn batteries(ui: &mut egui::Ui, data: &Dashboard) {
    if data.batteries.is_empty() {
        ui.label(muted(
            "Nenhuma bateria com informações disponíveis foi encontrada.",
            13.0,
        ));
    }
    for battery in &data.batteries {
        tile().show(ui, |ui| {
            ui.set_width((ui.available_width() - 2.0).max(0.0));
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(status(battery)).size(19.0).strong());
                    ui.label(muted(
                        &format!("{} · informações do sistema", battery.id),
                        11.0,
                    ));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(value(battery.percent, "%", 0))
                            .size(30.0)
                            .color(ACCENT),
                    );
                });
            });
            if let Some(percent) = battery.percent {
                ui.add_space(12.0);
                ui.add(
                    egui::ProgressBar::new((percent / 100.0) as f32)
                        .desired_width(ui.available_width())
                        .fill(ACCENT),
                );
            }
        });
        ui.add_space(16.0);
        ui.columns(2, |columns| {
            metric(
                &mut columns[0],
                "TENSÃO",
                &value(battery.voltage, "V", 2),
                "Leitura atual",
            );
            metric(
                &mut columns[1],
                "CORRENTE",
                &value(battery.current, "A", 3),
                "Valor informado pelo sistema",
            );
        });
        ui.add_space(16.0);
        tile().show(ui, |ui| {
            ui.set_width((ui.available_width() - 2.0).max(0.0));
            ui.label(RichText::new("Capacidade e energia").size(17.0).strong());
            ui.add_space(10.0);
            egui::Grid::new(("battery-capacity", &battery.id)).num_columns(3).striped(true).spacing([22.0, 12.0]).show(ui, |ui| {
                for title in ["", "Carga elétrica", "Energia"] { ui.label(muted(title, 12.0)); }
                ui.end_row();
                for (label, charge, energy) in [
                    ("Disponível agora", battery.charge_mah, battery.energy_wh),
                    ("Capacidade plena", battery.full_mah, battery.full_wh),
                    ("Capacidade de projeto", battery.design_mah, battery.design_wh),
                ] {
                    ui.label(label); ui.label(value(charge, "mAh", 0)); ui.label(value(energy, "Wh", 2)); ui.end_row();
                }
            });
            ui.add_space(12.0);
            ui.label(muted("Valores informados pelo firmware. A energia pode ser calculada usando a tensão nominal da bateria.", 11.0));
        });
        ui.add_space(14.0);
        ui.label(muted("Ciclos, temperatura e estimativa de desgaste ainda não têm leituras validadas neste firmware.", 12.0));
        ui.add_space(16.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sensor_and_battery_pages_fit_the_minimum_width_with_partial_data() {
        let ctx = egui::Context::default();
        super::super::configure_style(&ctx);
        for page in [Page::Sensors, Page::Battery] {
            let mut panel = Panel {
                page,
                ..Default::default()
            };
            panel.receive(Dashboard {
                batteries: vec![Battery {
                    id: "BAT1".into(),
                    status: "Full".into(),
                    percent: Some(100.0),
                    voltage: Some(16.961),
                    current: Some(0.0),
                    charge_mah: None,
                    full_mah: Some(6514.0),
                    design_mah: Some(6514.0),
                    energy_wh: None,
                    full_wh: Some(99.0128),
                    design_wh: Some(99.0128),
                }],
                ..Default::default()
            });
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(720.0, 2000.0),
                )),
                ..Default::default()
            };
            ctx.run_ui(input, |ui| {
                egui::Frame::new().inner_margin(28).show(ui, |ui| {
                    panel.draw(ui);
                    assert!(
                        ui.min_rect().right() <= 720.0,
                        "telemetry page exceeds the minimum window width"
                    );
                });
            })
            .drop_without_applying_deltas();
        }
    }
}
