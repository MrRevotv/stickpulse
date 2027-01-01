//! Il colore della nave in cui ci si siede, preso dalla casa che l'ha costruita.
use super::{Finestra, luci::luci, pezzi::*, stato::Vista};
use crate::{
    Tipo,
    case::{self, CASE, Casa, Mezzo},
    config::{Config, Effetto, Vibrazione, regole_di_partenza},
    reazioni::Luce,
    stile::*,
};
use eframe::egui::{Align2, Button, CursorIcon, FontId, Rect, Sense, TextStyle, Ui, Vec2, pos2, vec2};
use egui_phosphor::regular as segni;

/// Le luci che possono prendere il colore della nave. Gli Ursa Minor no: la loro luce è solo bianca.
pub fn colorabili(c: &Config, v: &Vista) -> Vec<(Luce, String)> {
    let ursa = |l: &Luce| v.joystick.iter().any(|j| j.tipo == Tipo::Ursa && *l == Luce::Joystick(j.pid));
    luci(c, v).into_iter().filter(|(l, _)| !ursa(l)).collect()
}

impl Finestra {
    pub(super) fn navi(&mut self, ui: &mut Ui, v: &Vista) {
        scheda(ui, |ui| {
            ui.heading("Il colore della tua nave");
            let spiega = "Quando ti siedi in una nave o in un veicolo terrestre le luci scelte prendono il colore di chi l'ha costruita. Le situazioni di Colori vengono prima.";
            opzione(ui, &mut self.config.navi.attivo, "Usa il colore della nave", spiega);
            ui.add_space(4.0);
            self.nave_adesso(ui, v);
        });
        if self.config.navi.attivo {
            scheda(ui, |ui| self.chi_si_colora(ui, v));
        }
        scheda(ui, |ui| {
            ui.heading("Colori delle case");
            ui.label(tenue("Di partenza si basano sugli schermi di bordo di ogni casa, resi più vivi per i LED. Premi una casa per cambiare il suo."));
            ui.add_space(4.0);
            ui.spacing_mut().item_spacing.y = 2.0;
            let adesso = v.in_gioco().and_then(case::mezzo).and_then(|m| m.casa).map(|c| c.sigla);
            for casa in &CASE {
                self.riga_casa(ui, casa, adesso == Some(casa.sigla));
            }
        });
    }

    fn nave_adesso(&self, ui: &mut Ui, v: &Vista) {
        let Some(Mezzo { casa, modello }) = v.in_gioco().and_then(case::mezzo) else {
            return stato(ui, TENUE, "Adesso non sei in una nave né in un veicolo.");
        };
        match casa {
            Some(casa) => stato(ui, schermo(self.config.navi.colore(casa)), &format!("Sei su {modello}, di {}.", casa.nome)),
            None => stato(ui, GIALLO, &format!("Non so chi ha costruito {modello}: le luci restano come sono.")),
        }
    }

    fn chi_si_colora(&mut self, ui: &mut Ui, v: &Vista) {
        ui.heading("Quali luci");
        let tutte = colorabili(&self.config, v);
        if tutte.is_empty() {
            ui.label("Nessuna luce a colori in uso. Si scelgono in Dispositivi e in Altre luci.");
        }
        for (luce, nome) in &tutte {
            let mut usa = self.config.navi.usa(luce);
            if opzione(ui, &mut usa, nome, "") {
                self.config.navi.scegli(luce, usa);
            }
        }
        if v.joystick.iter().any(|j| j.tipo == Tipo::Ursa) {
            ui.label(tenue("Gli Ursa Minor hanno una luce solo bianca, quindi qui non ci sono."));
        }
    }

    fn riga_casa(&mut self, ui: &mut Ui, casa: &'static Casa, adesso: bool) {
        ui.push_id(casa.sigla, |ui| {
            let (aperta, colore) = (self.casa == Some(casa.sigla), self.config.navi.colore(casa));
            let (area, r) = riga(ui, 44.0, casa.nome);
            let (p, y) = (ui.painter().clone(), area.center().y);
            campione(&p, Rect::from_center_size(pos2(area.left() + 19.0, y), vec2(38.0, 26.0)), schermo(colore));
            let piccolo = TextStyle::Small.resolve(ui.style());
            let segno = if aperta { segni::CARET_DOWN } else { segni::CARET_RIGHT };
            p.text(pos2(area.right() - 12.0, y), Align2::CENTER_CENTER, segno, FontId::proportional(15.0), TENUE);
            let nota = match (adesso, colore != casa.colore) {
                (true, _) => "la tua nave",
                (_, true) => "scelto da te",
                _ => "",
            };
            let n = p.text(pos2(area.right() - 72.0, y), Align2::RIGHT_CENTER, nota, piccolo, if adesso { VERDE } else { TENUE });
            let x = area.left() + 50.0;
            testo_corto(&p, pos2(x, y), n.left() - x - 8.0, casa.nome, TextStyle::Button.resolve(ui.style()), TESTO);

            let dove = Rect::from_center_size(pos2(area.right() - 44.0, y), Vec2::splat(34.0));
            let b = ui.interact(dove, ui.scope_id().with("prova"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            if b.hovered() {
                p.rect_filled(dove, 8.0, LINEA);
            }
            fuoco(ui, &b, dove, 8.0);
            p.text(dove.center(), Align2::CENTER_CENTER, segni::PLAY, FontId::proportional(17.0), if b.hovered() { TESTO } else { TENUE });
            if b.on_hover_text("Prova il colore per 3 secondi, su tutte le luci").clicked() {
                let mut prova = regole_di_partenza().swap_remove(0);
                (prova.colore, prova.effetto, prova.vibrazione) = (colore, Effetto::Fisso, Vibrazione::No);
                self.prova_luci(&prova);
            } else if r.clicked() {
                self.casa = (!aperta).then_some(casa.sigla);
            }
            if !aperta {
                return;
            }
            rientro(ui, |ui| {
                ui.set_max_width(400.0);
                ui.add_space(6.0);
                let mut scelto = colore;
                scegli_colore(ui, "casa", &mut scelto);
                if scelto != colore {
                    self.config.navi.colora(casa, scelto);
                }
                if scelto != casa.colore {
                    ui.add_space(4.0);
                    if ui.add(Button::new("Rimetti il colore della casa").min_size(vec2(0.0, 36.0))).clicked() {
                        self.config.navi.colora(casa, casa.colore);
                    }
                }
                ui.add_space(10.0);
            });
        });
    }
}
