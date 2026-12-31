//! In diretta, quello che manda il gioco.
use super::{Finestra, pezzi::*, stato::Vista};
use crate::{
    config::{Condizione, regole_di_partenza},
    regole, sc,
    stile::*,
};
use eframe::egui::{Align2, Button, FontId, Grid, Rect, Sense, Stroke, StrokeKind, TextStyle, Ui, Vec2, pos2, vec2};
use egui_phosphor::regular as segni;

const MANCA: &str = "non disponibile";

impl Finestra {
    pub(super) fn bottone_simulatore(&mut self, ui: &mut Ui) {
        let b = Button::new(format!("{}  Apri il simulatore", segni::GAME_CONTROLLER)).min_size(vec2(0.0, 36.0));
        if ui.add(b).on_hover_text("Un finto Star Citizen con i pulsanti, per provare le luci senza giocare").clicked() {
            let esito = std::env::current_exe().and_then(|e| std::process::Command::new(e).arg(crate::SIMULATORE).spawn());
            if let Err(e) = esito {
                self.avviso = Some((ROSSO, format!("Il simulatore non si apre: {e}")));
            }
        }
    }

    pub(super) fn dati(&mut self, ui: &mut Ui, v: &Vista) {
        let Some(f) = &v.frame else {
            scheda(ui, |ui| {
                ui.heading("Ancora nessun dato");
                ui.label("Quando entri in gioco qui vedi in diretta che cosa manda Star Citizen.");
                ui.add_space(4.0);
                self.bottone_simulatore(ui);
            });
            return;
        };
        scheda(ui, |ui| self.succede(ui, f));
        let (misure, letture) = valori(f);
        if ui.available_width() < 700.0 {
            scheda(ui, |ui| livelli(ui, misure));
            scheda(ui, |ui| nave(ui, letture));
        } else {
            due_colonne(ui, |a, b| {
                scheda(a, |ui| livelli(ui, misure));
                scheda(b, |ui| nave(ui, letture));
            });
        }
        scheda(ui, |ui| sistemi(ui, f));
    }

    fn succede(&mut self, ui: &mut Ui, f: &sc::TelemetryStreamResponse) {
        ui.heading("Sta succedendo");
        let vere: Vec<_> = self.config.regole.iter().filter(|r| r.quando.sistema().is_none() && regole::vera(r.quando, f, r.soglia)).collect();
        if vere.is_empty() {
            ui.label(tenue("Niente di particolare"));
            return;
        }
        ui.horizontal_wrapped(|ui| {
            for r in &vere {
                let carattere = TextStyle::Button.resolve(ui.style());
                let largo = ui.painter().layout_no_wrap(r.quando.nome().into(), carattere.clone(), TESTO).size().x;
                let (area, risposta) = ui.allocate_exact_size(vec2(largo + if r.attiva { 44.0 } else { 24.0 }, 32.0), Sense::hover());
                ui.painter().rect(area, 8.0, if r.attiva { SOPRA } else { SCHEDA }, Stroke::new(1.0, LINEA), StrokeKind::Inside);
                let mut x = area.left() + 12.0;
                if r.attiva {
                    campione(ui.painter(), Rect::from_center_size(pos2(x + 6.0, area.center().y), Vec2::splat(13.0)), schermo(r.colore), None);
                    x += 20.0;
                }
                let colore = if r.attiva { TESTO } else { TENUE };
                ui.painter().text(pos2(x, area.center().y), Align2::LEFT_CENTER, r.quando.nome(), carattere, colore);
                risposta.on_hover_text(if r.attiva { "È nella pagina Colori" } else { "Non cambia colore: puoi aggiungerla nella pagina Colori" });
            }
        });
        ui.label(tenue("Hanno il colore accanto quelle scelte nella pagina Colori."));
    }
}

fn livelli(ui: &mut Ui, misure: Vec<Valore<f32>>) {
    ui.heading("Livelli");
    for (nome, quanto) in misure {
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
        let (p, y) = (ui.painter(), area.top() + 11.0);
        let carattere = TextStyle::Body.resolve(ui.style());
        p.text(pos2(area.left(), y), Align2::LEFT_CENTER, nome, carattere.clone(), TESTO);
        let testo = quanto.map_or(MANCA.into(), |q| format!("{:.0}%", q * 100.0));
        p.text(pos2(area.right(), y), Align2::RIGHT_CENTER, testo, carattere, if quanto.is_some() { TESTO } else { TENUE });
        let barra = Rect::from_min_size(pos2(area.left(), area.top() + 25.0), vec2(area.width(), 6.0));
        p.rect_filled(barra, 3.0, LATO);
        if let Some(q) = quanto {
            let colore = if q < 0.3 { ROSSO } else if q < 0.6 { GIALLO } else { TENUE };
            p.rect_filled(barra.with_max_x(barra.left() + barra.width() * q.clamp(0.0, 1.0)), 3.0, colore);
        }
    }
}

fn nave(ui: &mut Ui, letture: Vec<Valore<String>>) {
    ui.heading("Stato della nave");
    ui.spacing_mut().item_spacing.y = 4.0;
    for (nome, valore) in letture {
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
        let (p, y) = (ui.painter(), area.center().y);
        let carattere = TextStyle::Body.resolve(ui.style());
        let n = p.text(pos2(area.left(), y), Align2::LEFT_CENTER, nome, TextStyle::Small.resolve(ui.style()), TENUE);
        let spazio = area.right() - n.right() - 16.0;
        let testo = valore.as_deref().unwrap_or(MANCA);
        let largo = p.layout_no_wrap(testo.into(), carattere.clone(), TESTO).size().x.min(spazio);
        testo_corto(p, pos2(area.right() - largo, y), spazio, testo, carattere, if valore.is_some() { TESTO } else { TENUE });
    }
}

fn sistemi(ui: &mut Ui, f: &sc::TelemetryStreamResponse) {
    ui.heading("Sistemi della nave");
    let tutti: Vec<Condizione> = regole_di_partenza().iter().map(|r| r.quando).filter(|c| c.sistema().is_some()).collect();
    let ora: Vec<_> = tutti.into_iter().filter(|c| regole::vera(*c, f, 0.0)).collect();
    if ora.is_empty() {
        ui.label(tenue(MANCA));
    }
    let colonne = if ui.available_width() < 840.0 { 3 } else { 4 };
    Grid::new("sistemi").num_columns(colonne).spacing([28.0, 8.0]).show(ui, |ui| {
        for (i, c) in ora.into_iter().enumerate() {
            let acceso = c.sistema().is_some_and(|s| s.1);
            ui.horizontal(|ui| {
                let segno = if acceso { segni::CHECK_CIRCLE } else { segni::MINUS_CIRCLE };
                let (area, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                ui.painter().text(area.center(), Align2::CENTER_CENTER, segno, FontId::proportional(18.0), if acceso { VERDE } else { TENUE });
                ui.label(c.nome());
            });
            if i % colonne == colonne - 1 {
                ui.end_row();
            }
        }
    });
}

type Valore<T> = (&'static str, Option<T>);

fn valori(f: &sc::TelemetryStreamResponse) -> (Vec<Valore<f32>>, Vec<Valore<String>>) {
    use sc::{QuantumTravelState as Q, VehicleComponentDeploymentState as D, VehicleMasterMode as M, vehicle_annunciator::AnnunciatorState as S};
    let n = regole::nave(f);
    let volo = n.and_then(|n| n.flight.as_ref());
    let strum = volo.and_then(|v| v.instruments.as_ref());
    let spie = n.and_then(|n| n.annunciators.as_ref());
    let vitali = f.actor.as_ref().and_then(|a| a.vitals.as_ref());
    let parte = |g: &sc::Gauge| (g.max > 0.0).then(|| g.current / g.max);
    let spia = |s: S| match s {
        S::Unspecified => "nessun dato",
        S::Nominal => "a posto",
        S::Off => "spenta",
        S::MinorFlashing | S::MinorOn => "avviso",
        S::MajorFlashing | S::MajorOn => "allarme",
    };
    let livelli = vec![
        ("Scudi", n.and_then(|n| n.shields.as_ref()).map(|s| s.level)),
        ("Scafo", n.and_then(|n| n.health)),
        ("Boost", strum.and_then(|s| s.boost.as_ref()).map(|b| b.reserves)),
        ("Idrogeno", n.and_then(regole::idrogeno)),
        ("Carburante quantum", n.and_then(regole::carburante_quantum)),
        ("Salute pilota", vitali.and_then(|v| v.health.as_ref()).and_then(parte)),
        ("Ossigeno", vitali.and_then(|v| v.oxygen.as_ref()).and_then(parte)),
    ];
    let modo = |m: &sc::VehicleMasterModeState| {
        let nome = match m.mode() {
            M::Unspecified => "nessun dato",
            M::Navigation => "NAV",
            M::Scm => "SCM",
            M::Stealth => "Stealth",
        };
        if m.spooled { nome.to_string() } else { format!("{nome}, in arrivo") }
    };
    let quantum = |q: &sc::VehicleQuantumTravel| match q.state() {
        Q::Unspecified => "nessun dato",
        Q::Off => "spento",
        Q::Idle => "pronto",
        Q::Aligning => "allineamento",
        Q::Traveling => "in viaggio",
        Q::Cooldown => "raffreddamento",
    };
    let carrello = |s: &sc::VehicleFlightState| match s.gear() {
        D::Unspecified => "nessun dato",
        D::Retracted => "chiuso",
        D::Deploying => "si apre",
        D::Deployed => "aperto",
        D::Retracting => "si chiude",
    };
    let letture = vec![
        ("Nave", n.map(|n| n.class_name.replace('_', " "))),
        ("Modalità", n.and_then(|n| n.master_mode.as_ref()).map(modo)),
        ("Quantum", n.and_then(|n| n.quantum_travel.as_ref()).map(|q| quantum(q).into())),
        ("Carica quantum", n.and_then(|n| n.quantum_travel.as_ref()).map(|q| format!("{:.0}%", q.spool_ratio * 100.0))),
        ("Allineamento quantum", n.and_then(|n| n.quantum_travel.as_ref()).map(|q| format!("{:.0}%", q.calibration_ratio * 100.0))),
        ("Carrello", volo.and_then(|v| v.state.as_ref()).map(|s| carrello(s).into())),
        ("Velocità", strum.map(|s| format!("{:.0} m/s", s.speed))),
        ("Forza G", strum.and_then(|s| s.g_meter.as_ref()).map(|g| format!("{:.1} G", g.current))),
        ("Spia missile", spie.map(|s| spia(s.misl()).into())),
        ("Spia colpito", spie.map(|s| spia(s.hit()).into())),
        ("Spia prossimità", spie.map(|s| spia(s.prox()).into())),
    ];
    (livelli, letture)
}
