//! La prima pagina: che cosa manca per partire e, quando non manca niente, che cosa sta succedendo.
use super::{AltraLuce, Finestra, Pagina, pezzi::*, stato::*};
use crate::{
    Gioco,
    config::Effetto,
    regole,
    stile::*,
};
use eframe::egui::{self, Align, Align2, Button, FontId, Layout, Rect, Sense, Stroke, TextStyle, Ui, pos2, vec2};
use egui_phosphor::regular as segni;

impl Finestra {
    pub(super) fn inizio(&mut self, ui: &mut Ui, v: &Vista) {
        let passi = passi(&self.config, v);
        let mancano = passi.iter().any(|p| !p.fatto);
        for p in problemi(&self.config, v) {
            self.problema(ui, &p);
        }
        if mancano && !v.pausa {
            scheda(ui, |ui| self.primi_passi(ui, &passi));
        }
        if !mancano || v.in_gioco().is_some() || v.pausa {
            if ui.available_width() < 760.0 {
                scheda(ui, |ui| self.adesso(ui, v));
                scheda(ui, |ui| self.collegamenti(ui, v));
            } else {
                due_colonne(ui, |a, b| {
                    scheda(a, |ui| self.adesso(ui, v));
                    scheda(b, |ui| self.collegamenti(ui, v));
                });
            }
        }
    }

    pub(super) fn fai(&mut self, azione: Azione) {
        match azione {
            Azione::Vai(p) => self.pagina = p,
            Azione::Luci(l) => (self.pagina, self.altra_luce) = (Pagina::Striscia, l),
            Azione::Apri(pid) => (self.pagina, self.aperto, self.in_vista) = (Pagina::Dispositivi, Some(pid), true),
            Azione::CercaLed => (self.pagina, self.ricerca, self.in_vista) = (Pagina::Dispositivi, Some(0), true),
        }
    }

    fn problema(&mut self, ui: &mut Ui, p: &Problema) {
        scheda(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.label(egui::RichText::new(segni::WARNING).size(22.0).color(GIALLO));
                ui.add_space(4.0);
                let largo = ui.available_width() - if p.bottone.is_some() { 190.0 } else { 0.0 };
                ui.allocate_ui_with_layout(vec2(largo, 0.0), Layout::top_down(Align::LEFT), |ui| {
                    ui.set_width(largo);
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.label(forte(&p.testo).size(16.0));
                    ui.label(&p.rimedio);
                    if let Some(d) = &p.dettaglio {
                        ui.label(tenue(format!("Dettaglio: {d}")));
                    }
                });
                if let Some((testo, azione)) = p.bottone {
                    ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                        if principale(ui, testo).clicked() {
                            self.fai(azione);
                        }
                    });
                }
            });
        });
    }

    fn primi_passi(&mut self, ui: &mut Ui, passi: &[Passo; 3]) {
        ui.heading("Tre passi e sei pronto");
        ui.add_space(4.0);
        let primo = passi.iter().position(|p| !p.fatto);
        for (i, p) in passi.iter().enumerate() {
            if i > 0 {
                ui.separator();
            }
            ui.horizontal_top(|ui| {
                ui.set_min_height(44.0);
                let (area, _) = ui.allocate_exact_size(vec2(32.0, 40.0), Sense::hover());
                if p.fatto {
                    ui.painter().circle_filled(area.center(), 15.0, VERDE);
                    ui.painter().text(area.center(), Align2::CENTER_CENTER, segni::CHECK, FontId::proportional(18.0), LATO);
                } else {
                    let adesso = primo == Some(i);
                    ui.painter().circle_stroke(area.center(), 15.0, Stroke::new(1.5, if adesso { TESTO } else { GRIGIO }));
                    let carattere = TextStyle::Button.resolve(ui.style());
                    ui.painter().text(area.center(), Align2::CENTER_CENTER, i + 1, carattere, if adesso { TESTO } else { TENUE });
                }
                ui.add_space(8.0);
                let largo = ui.available_width() - if p.bottone.is_some() { 210.0 } else { 0.0 };
                ui.allocate_ui_with_layout(vec2(largo, 0.0), Layout::top_down(Align::LEFT), |ui| {
                    ui.set_width(largo);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(forte(p.titolo).size(16.0));
                    ui.label(tenue(&p.spiega));
                });
                if let Some((testo, azione)) = p.bottone {
                    ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                        // Un solo bottone chiaro: quello del passo da fare adesso.
                        let b = if primo == Some(i) { principale(ui, testo) } else { ui.add(Button::new(testo).min_size(vec2(0.0, 36.0))) };
                        if b.clicked() {
                            self.fai(azione);
                        }
                    });
                }
            });
        }
    }

    fn adesso(&mut self, ui: &mut Ui, v: &Vista) {
        ui.heading("Sta succedendo");
        let Some(f) = v.in_gioco().filter(|_| !v.pausa) else {
            ui.label(match v.gioco {
                _ if v.pausa => "In pausa le luci restano quelle del profilo. Premi Riprendi, in alto, per ricominciare.",
                Gioco::Collegato | Gioco::Simulatore => "Star Citizen è aperto. Quando entri in gioco le luci cominciano a seguirlo.",
                Gioco::Spento => "Apri Star Citizen quando vuoi: le luci cominciano a seguirlo da sole.",
                _ => "Le luci seguiranno Star Citizen appena sarà collegato.",
            });
            if !v.pausa {
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if principale(ui, "Prova le luci").on_hover_text("Per 3 secondi, come con un missile in arrivo").clicked()
                        && let Some(r) = self.config.regole.iter().find(|r| r.quando == crate::config::Condizione::Missile)
                    {
                        self.prova(r);
                    }
                    self.bottone_simulatore(ui);
                });
            }
            return;
        };
        let vere: Vec<_> = self.config.regole.iter().filter(|r| r.attiva && (v.attiva == Some(r.quando) || regole::vera(r.quando, f, r.soglia))).cloned().collect();
        if vere.is_empty() {
            ui.label("Niente che cambi i colori.");
        }
        ui.spacing_mut().item_spacing.y = 4.0;
        // Quante ne stanno comode: le altre sono coperte comunque.
        for r in vere.iter().take(5) {
            let (area, risposta) = riga(ui, 44.0, r.quando.nome());
            let y = area.center().y;
            let secondo = (r.effetto != Effetto::Fisso).then(|| schermo(r.alterna));
            campione(ui.painter(), Rect::from_center_size(pos2(area.left() + 19.0, y), vec2(38.0, 26.0)), schermo(r.colore), secondo);
            let nota = if v.attiva == Some(r.quando) { "si vede adesso" } else { "coperta" };
            let carattere = TextStyle::Small.resolve(ui.style());
            let n = ui.painter().text(pos2(area.right(), y), Align2::RIGHT_CENTER, nota, carattere, TENUE);
            let x = area.left() + 50.0;
            testo_corto(ui.painter(), pos2(x, y), n.left() - x - 8.0, r.quando.nome(), TextStyle::Button.resolve(ui.style()), TESTO);
            if risposta.clicked() {
                (self.pagina, self.per_luci, self.scelta, self.in_vista) = (Pagina::Colori, false, Some(r.quando), true);
            }
        }
        if vere.len() > 1 {
            ui.add_space(4.0);
            ui.label(tenue("Vince quella più in alto nella pagina Colori."));
        }
    }

    fn collegamenti(&mut self, ui: &mut Ui, v: &Vista) {
        ui.heading("Collegamenti");
        ui.spacing_mut().item_spacing.y = 4.0;
        let (gioco, colore) = match v.gioco {
            Gioco::Collegato => ("Collegato", VERDE),
            Gioco::Simulatore => ("Al suo posto c'è il simulatore", GIALLO),
            Gioco::Spento => ("In attesa che si apra", TENUE),
            _ => ("Da sistemare", ROSSO),
        };
        let usati = v.joystick.iter().filter(|j| usa(&self.config, j)).count();
        let dispositivi = match (usati, v.joystick.len() - usati) {
            (0, 0) => "Nessuno collegato".to_string(),
            (n, 0) => format!("{n} in uso"),
            (n, s) => format!("{n} in uso, {s} lasciati liberi"),
        };
        let strip = match (self.config.striscia.attiva, v.strip_collegata(&self.config)) {
            (false, _) => ("Non usata", TENUE),
            (_, true) => ("Collegata", VERDE),
            _ => ("Non trovata", GIALLO),
        };
        let altra = |collegata| if collegata { ("Collegato", VERDE) } else { ("Non collegato", GIALLO) };
        let mut righe = vec![
            (segni::ROCKET_LAUNCH, "Star Citizen", gioco, colore, Azione::Vai(Pagina::Dati)),
            (segni::JOYSTICK, "Dispositivi", &dispositivi[..], if usati > 0 { VERDE } else { GIALLO }, Azione::Vai(Pagina::Dispositivi)),
            (segni::LIGHTBULB, "Strip LED", strip.0, strip.1, Azione::Luci(AltraLuce::Strip)),
        ];
        if self.config.openrgb.attivo {
            let (stato, colore) = altra(v.openrgb.aperto);
            righe.push((segni::KEYBOARD, "Tastiera, mouse e PC", stato, colore, Azione::Luci(AltraLuce::OpenRgb)));
        }
        if self.config.hue.attivo {
            let (stato, colore) = altra(v.hue.dove.is_some());
            righe.push((segni::LAMP, "Philips Hue", stato, colore, Azione::Luci(AltraLuce::Hue)));
        }
        for (segno, nome, stato, colore, azione) in righe {
            let (area, r) = riga(ui, 44.0, nome);
            let (p, y) = (ui.painter(), area.center().y);
            p.text(pos2(area.left() + 12.0, y), Align2::CENTER_CENTER, segno, FontId::proportional(21.0), TENUE);
            let n = p.text(pos2(area.left() + 36.0, y), Align2::LEFT_CENTER, nome, TextStyle::Button.resolve(ui.style()), TESTO);
            p.text(pos2(area.right() - 6.0, y), Align2::CENTER_CENTER, segni::CARET_RIGHT, FontId::proportional(15.0), TENUE);
            let carattere = TextStyle::Small.resolve(ui.style());
            let spazio = area.right() - 24.0 - n.right() - 32.0;
            let largo = p.layout_no_wrap(stato.into(), carattere.clone(), TENUE).size().x.min(spazio);
            let x = area.right() - 24.0 - largo;
            p.circle_filled(pos2(x - 11.0, y), 4.0, colore);
            testo_corto(p, pos2(x, y), spazio, stato, carattere, TENUE);
            if r.clicked() {
                self.fai(azione);
            }
        }
    }
}
