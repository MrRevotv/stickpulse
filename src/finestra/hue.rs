//! La scheda delle luci Philips Hue: collegamento al bridge, stanze, luminosità.
use super::{Finestra, luci::{come_reagisce, i_tuoi_colori}, pezzi::*, stato::*};
use crate::{config::Colore, reazioni::Luce, stile::*};
use eframe::egui::{Margin, Slider, TextEdit, Ui};
use std::time::{Duration, Instant};

/// Quanto si aspetta che l'utente prema il pulsante sul bridge.
const ABBINAMENTO: Duration = Duration::from_secs(30);

impl Finestra {
    pub(super) fn hue(&mut self, ui: &mut Ui, v: &Vista) {
        scheda(ui, |ui| {
            ui.heading("Philips Hue");
            opzione(ui, &mut self.config.hue.attivo, "Usa le luci Hue", "Colora le stanze che scegli con la situazione in corso");
            if !self.config.hue.attivo {
                ui.add_space(4.0);
                ui.label(tenue("Serve il bridge Hue, nella stessa rete del PC."));
            }
        });
        if !self.config.hue.attivo {
            return;
        }
        scheda(ui, |ui| self.bridge(ui, v));
        if v.hue.dove.is_none() {
            return;
        }
        let c = &mut self.config.hue;
        scheda(ui, |ui| {
            ui.heading("Stanze e zone");
            if v.hue.aree.is_empty() {
                ui.label("Il bridge non ha stanze: creane una nell'app Hue.");
            } else if !v.hue.aree.iter().any(|a| c.aree.contains(&a.id)) {
                stato(ui, GIALLO, "Scegline almeno una");
            }
            ui.horizontal_wrapped(|ui| {
                for a in &v.hue.aree {
                    let usata = c.aree.contains(&a.id);
                    if casella(ui, &a.nome, usata, false, None).clicked() {
                        if usata {
                            c.aree.retain(|id| *id != a.id);
                        } else {
                            c.aree.push(a.id.clone());
                        }
                    }
                }
            });
        });
        scheda(ui, |ui| {
            ui.heading("Luce");
            ui.horizontal(|ui| {
                ui.spacing_mut().slider_width = 260.0;
                ui.label("Luminosità");
                ui.add(Slider::new(&mut c.luminosita, 1..=100).suffix("%"));
            });
            ui.label(tenue("Le Hue sono più lente dei joystick: cambiano colore ma non lampeggiano."));
        });
        scheda(ui, |ui| {
            ui.heading("Nel gioco");
            come_reagisce(ui, &mut self.config, &Luce::Hue, true);
            i_tuoi_colori(ui, &self.config, &Luce::Hue);
            let c = &mut self.config.hue;
            let mut fisso = c.riposo.is_some();
            if opzione(ui, &mut fisso, "Un colore scelto da te", "Da spento le luci tornano com'erano") {
                c.riposo = fisso.then_some(Colore(0, 0, 3));
            }
            if let Some(colore) = &mut c.riposo {
                ui.scope(|ui| {
                    ui.set_max_width(376.0);
                    scegli_colore(ui, "riposo", colore);
                });
            }
        });
    }

    fn bridge(&mut self, ui: &mut Ui, v: &Vista) {
        ui.heading("Collegamento");
        let attesa = v.hue.abbina.map(|t| t.saturating_duration_since(Instant::now())).filter(|t| !t.is_zero());
        match (&v.hue.dove, &v.hue.errore) {
            _ if !v.hue.associato && attesa.is_some() => {
                stato(ui, GIALLO, "Premi adesso il pulsante rotondo sul bridge");
                ui.label(tenue(format!("Aspetto ancora {} secondi…", attesa.unwrap_or_default().as_secs() + 1)));
            }
            (Some(d), _) => stato(ui, VERDE, &format!("Collegato al bridge {d}")),
            (_, Some(e)) => stato(ui, ROSSO, e),
            _ if v.hue.associato => stato(ui, GIALLO, "Cerco il bridge…"),
            _ => stato(ui, TENUE, "Non ancora collegato"),
        }
        if !v.hue.associato && attesa.is_none() {
            ui.label("Dopo aver premuto qui hai 30 secondi per premere il pulsante rotondo sul bridge. Si fa una volta sola.");
            if principale(ui, "Collega il bridge").clicked() {
                self.condiviso.lock().unwrap().hue.abbina = Some(Instant::now() + ABBINAMENTO);
            }
        }
        altro(ui, "bridge", "Altre opzioni", |ui| {
            ui.label("Indirizzo IP del bridge");
            let campo = TextEdit::singleline(&mut self.config.hue.indirizzo).hint_text("Trovato da solo");
            ui.add(campo.desired_width(220.0).margin(Margin::symmetric(12, 8)));
        });
    }
}
