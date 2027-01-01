//! La finestrella per aggiungere una situazione: si cerca, o si guarda per argomento.
use super::{Finestra, pezzi::*};
use crate::{
    config::{Condizione, Led, Regola, SPENTO, Tasto, Vibrazione},
    logitech::Logitech,
    stile::*,
};
use eframe::egui::{self, Align, Align2, Button, CursorIcon, FontId, Id, Key, Layout, Margin, Modal, ScrollArea, Sense, TextEdit, TextStyle, Ui, pos2, vec2};
use egui_phosphor::regular as segni;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Categoria {
    Pericoli,
    ScudiScafo,
    Volo,
    Quantum,
    Carburante,
    Modalita,
    Personaggio,
    Sistemi,
}

use Categoria::*;

impl Categoria {
    pub const TUTTE: [Categoria; 8] = [Pericoli, ScudiScafo, Volo, Quantum, Carburante, Modalita, Personaggio, Sistemi];

    pub fn nome(self) -> &'static str {
        match self {
            Pericoli => "Pericoli",
            ScudiScafo => "Scudi e scafo",
            Volo => "Volo e carrello",
            Quantum => "Quantum",
            Carburante => "Carburante",
            Modalita => "Modalità",
            Personaggio => "Personaggio",
            Sistemi => "Sistemi della nave",
        }
    }

    /// Senza un "tutto il resto": una condizione nuova deve trovare il suo posto.
    pub fn di(c: Condizione) -> Categoria {
        use Condizione::*;
        match c {
            Missile | Colpito | Avaria | Prossimita => Pericoli,
            ScudiGiu | ScudiBassi | ScafoBasso => ScudiScafo,
            CarrelloMuove | CarrelloGiu | CarrelloSu | BoostAcceso | BoostBasso | ForzaG => Volo,
            QuantumAllinea | QuantumViaggio | QuantumRaffredda => Quantum,
            CarburanteBasso | CarburanteQuantumBasso => Carburante,
            ModoMissili | ModoMining | ModoSalvage | Torretta | Stealth | Nav | Scm => Modalita,
            Morto | SaluteBassa | OssigenoBasso | Ricercato | Eva | Armistizio => Personaggio,
            AlimentazioneAccesa | AlimentazioneSpenta | MotoriAccesi | MotoriSpenti | ScudiAccesi | ScudiSpenti | ArmiAccese | ArmiSpente
            | RadarAcceso | RadarSpento | RaffreddamentoAcceso | RaffreddamentoSpento | LuciAccese | LuciSpente => Sistemi,
        }
    }
}

/// Tutto minuscolo e senza accenti, per cercare.
fn semplice(testo: &str) -> String {
    let senza = |c| match c {
        'à' | 'á' => 'a',
        'è' | 'é' => 'e',
        'ì' => 'i',
        'ò' => 'o',
        'ù' => 'u',
        c => c,
    };
    testo.to_lowercase().chars().map(senza).collect()
}

/// Se la situazione risponde a tutte le parole cercate, nel nome o nella categoria.
pub fn corrisponde(cercato: &str, c: Condizione) -> bool {
    let dove = semplice(&format!("{} {}", c.nome(), Categoria::di(c).nome()));
    semplice(cercato).split_whitespace().all(|p| dove.contains(p))
}

/// A chi si aggiunge la situazione.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Per {
    Joystick,
    Tasto(u16, Led, Option<Logitech>),
}

pub struct Aggiunta {
    pub per: Per,
    pub cercato: String,
    appena_aperta: bool,
}

impl Finestra {
    pub fn chiedi_situazione(&mut self, per: Per) {
        self.aggiunta = Some(Aggiunta { per, cercato: String::new(), appena_aperta: true });
    }

    pub(super) fn aggiungi(&mut self, ui: &mut Ui) {
        let Some(mut a) = self.aggiunta.take() else { return };
        let gia: Vec<Condizione> = match a.per {
            Per::Joystick => self.config.regole.iter().filter(|r| r.attiva).map(|r| r.quando).collect(),
            Per::Tasto(pid, led, _) => {
                let tasto = self.config.tasti.iter().find(|t| (t.pid, t.led) == (pid, led));
                tasto.map_or(vec![], |t| t.situazioni.iter().map(|s| s.quando).collect())
            }
        };
        let schermo = ui.ctx().content_rect();
        let mut presa = None;
        let mut chiudi = false;
        let cornice = egui::Frame::new().fill(SCHEDA).corner_radius(14).inner_margin(20).stroke(egui::Stroke::new(1.0, LINEA));
        let modale = Modal::new(Id::unique("aggiungi")).frame(cornice).show(ui.ctx(), |ui| {
            ui.set_width(620.0f32.min(schermo.width() - 80.0));
            ui.horizontal(|ui| {
                ui.heading("Aggiungi situazione");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    chiudi = ui.add(Button::new(segni::X).min_size(vec2(34.0, 34.0))).on_hover_text("Chiudi").clicked();
                });
            });
            let campo = TextEdit::singleline(&mut a.cercato).hint_text("Cerca, per esempio scudi").desired_width(f32::INFINITY);
            let campo = ui.add(campo.margin(Margin::symmetric(12, 9)));
            if std::mem::take(&mut a.appena_aperta) {
                campo.request_focus();
            }
            let trovate: Vec<Condizione> = self.config.regole.iter().map(|r| r.quando).filter(|c| corrisponde(&a.cercato, *c)).collect();
            if campo.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                presa = Categoria::TUTTE.iter().flat_map(|k| trovate.iter().filter(|c| Categoria::di(**c) == *k)).find(|c| !gia.contains(c)).copied();
            }
            ui.add_space(4.0);
            let alto = (schermo.height() - 220.0).min(460.0);
            ScrollArea::vertical().auto_shrink(false).max_height(alto).min_scrolled_height(alto).show(ui, |ui| {
                ui.set_max_width(ui.available_width() - 12.0);
                if trovate.is_empty() {
                    ui.label("Nessuna situazione con questo nome.");
                }
                for categoria in Categoria::TUTTE {
                    let sue: Vec<Condizione> = trovate.iter().filter(|c| Categoria::di(**c) == categoria).copied().collect();
                    if sue.is_empty() {
                        continue;
                    }
                    ui.label(forte(categoria.nome()));
                    if categoria == Sistemi {
                        ui.label(tenue("Valgono finché il sistema resta così: tienile in basso, o coprono le altre."));
                    }
                    for coppia in sue.chunks(2) {
                        ui.horizontal(|ui| {
                            let largo = (ui.available_width() - 8.0) / 2.0;
                            for c in coppia {
                                if voce(ui, largo, c.nome(), gia.contains(c)) {
                                    presa = Some(*c);
                                }
                            }
                        });
                    }
                    ui.add_space(8.0);
                }
            });
        });
        if let Some(c) = presa {
            self.metti(a.per, c);
        } else if !chiudi && !modale.should_close() {
            self.aggiunta = Some(a);
        }
    }

    /// Aggiunge la situazione, o la apre se c'è già.
    pub(super) fn metti(&mut self, per: Per, quando: Condizione) {
        let Some(i) = self.config.regole.iter().position(|r| r.quando == quando) else { return };
        let Per::Tasto(pid, led, l) = per else {
            self.config.regole[i].attiva = true;
            (self.scelta, self.in_vista) = (Some(quando), true);
            return;
        };
        self.situazione = Some(quando);
        let posto = self.config.tasti.iter().position(|t| (t.pid, t.led) == (pid, led)).unwrap_or_else(|| {
            self.config.tasti.push(Tasto { pid, led, riposo: None, situazioni: vec![] });
            self.config.tasti.len() - 1
        });
        let t = &mut self.config.tasti[posto];
        if t.situazioni.iter().any(|s| s.quando == quando) {
            return;
        }
        // Si parte dal colore che ha già sui joystick.
        let r = &self.config.regole[i];
        let adatta = |c| if c == SPENTO { c } else { l.map_or(c, |l| l.adatta(c)) };
        let (colore, alterna) = (adatta(r.colore), adatta(r.alterna));
        let altri = r.altri.iter().map(|c| adatta(*c)).collect();
        t.situazioni.push(Regola { attiva: true, vibrazione: Vibrazione::No, colore, alterna, altri, ..r.clone() });
    }
}

fn voce(ui: &mut Ui, largo: f32, nome: &str, gia: bool) -> bool {
    let (area, r) = ui.allocate_exact_size(vec2(largo, 38.0), Sense::click());
    ui.painter().rect_filled(area, 8.0, if r.hovered() { LINEA } else { SOPRA });
    fuoco(ui, &r, area, 8.0);
    let (segno, colore) = if gia { (segni::CHECK, TENUE) } else { (segni::PLUS, TESTO) };
    let y = area.center().y;
    ui.painter().text(pos2(area.left() + 19.0, y), Align2::CENTER_CENTER, segno, FontId::proportional(16.0), colore);
    testo_corto(ui.painter(), pos2(area.left() + 36.0, y), largo - 44.0, nome, TextStyle::Button.resolve(ui.style()), colore);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, nome));
    let r = r.on_hover_cursor(CursorIcon::PointingHand);
    if gia { r.on_hover_text("C'è già: premi per aprirla").clicked() } else { r.clicked() }
}
