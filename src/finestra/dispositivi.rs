//! Un riquadro per dispositivo: si accende, si spegne e si apre per scegliere le sue luci.
use super::{DURATA_PROVA, Finestra, pezzi::*, stato::*};
use crate::{
    Joystick, Tipo,
    config::{Led, SPENTO, Scheda, Vibrazione, regole_di_partenza},
    disegni::{Disegno, dispositivo},
    stile::*,
    vkb,
};
use eframe::egui::{self, Align, Align2, Button, CursorIcon, DragValue, FontFamily, FontId, Rect, Sense, Slider, TextStyle, Ui, UiBuilder, Vec2, pos2, vec2};
use egui_phosphor::regular as segni;
use std::time::Instant;

const TESTATA: f32 = 76.0;
/// I numeri che può avere un LED dei VKB.
const NUMERI_VKB: std::ops::RangeInclusive<u8> = 0..=98;

impl Finestra {
    pub(super) fn dispositivi(&mut self, ui: &mut Ui, v: &Vista) {
        if v.joystick.is_empty() {
            return nessuno(ui);
        }
        if self.ricerca.is_some()
            && let Some(j) = v.joystick.iter().find(|j| j.tipo == Tipo::Virpil && usa(&self.config, j))
        {
            self.aperto = Some(j.pid);
        }
        for (i, j) in v.joystick.iter().enumerate() {
            ui.push_id((i, j.pid), |ui| scheda(ui, |ui| self.dispositivo(ui, v, j)));
        }
        ui.label(tenue("Quelli spenti restano liberi per altri programmi. I pannelli e i VKB partono spenti."));
    }

    fn dispositivo(&mut self, ui: &mut Ui, v: &Vista, j: &Joystick) {
        let aperto = self.aperto == Some(j.pid);
        // La testata prende tutto il riquadro, margini compresi.
        let (_, dentro) = ui.allocate_space(vec2(ui.available_width(), TESTATA - 16.0));
        let area = dentro.expand2(vec2(20.0, 20.0));
        let r = ui.interact(area, ui.scope_id().with("testata"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        if r.hovered() {
            ui.painter().rect_filled(area, 12.0, SOPRA.gamma_multiply(0.6));
        }
        fuoco(ui, &r, area, 12.0);
        let nome = nome_umano(j.tipo, &j.nome);
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, aperto, &nome));
        if r.clicked() {
            self.aperto = (!aperto).then_some(j.pid);
            self.ricerca = None;
        }

        if aperto && std::mem::take(&mut self.in_vista) {
            ui.scroll_to_rect(area, Some(Align::TOP));
        }

        let y = dentro.center().y;
        let mut usato = usa(&self.config, j);
        let luce = luce(&self.config, v, j);
        let mut p = ui.painter().clone();
        if !usato {
            p.set_opacity(0.5);
        }
        let quadro = Rect::from_center_size(pos2(dentro.left() + 38.0, y), Vec2::splat(76.0));
        dispositivo(&p, quadro, disegno(j), luce.unwrap_or(GRIGIO), luce.is_some_and(|l| l != schermo(SPENTO)));
        let x = dentro.left() + 100.0;
        let largo = dentro.right() - x - 110.0;
        let grande = FontId::new(20.0, FontFamily::Name("titoli".into()));
        testo_corto(ui.painter(), pos2(x, y - 13.0), largo, &nome, grande, TESTO);
        testo_corto(ui.painter(), pos2(x, y + 13.0), largo, &mostra(&self.config, v, j), TextStyle::Small.resolve(ui.style()), TENUE);

        let segno = if aperto { segni::CARET_UP } else { segni::CARET_DOWN };
        ui.painter().text(pos2(dentro.right() - 10.0, y), Align2::CENTER_CENTER, segno, FontId::proportional(18.0), TENUE);
        let dove = Rect::from_center_size(pos2(dentro.right() - 58.0, y), vec2(38.0, 22.0));
        // Un figlio a parte, così non sposta quello che c'è sotto.
        let mut figlio = ui.new_child(UiBuilder::new().id_salt("usa").max_rect(dove));
        if interruttore(&mut figlio, &mut usato).on_hover_text(if usato { "Lascialo libero" } else { "Usalo" }).changed() {
            self.config.scegli_uso(j.pid, j.tipo.da_scegliere(), usato);
            if usato {
                self.aperto = Some(j.pid);
            }
        }

        if self.aperto != Some(j.pid) {
            return;
        }
        ui.add_space(12.0);
        ui.separator();
        ui.add_space(4.0);
        if !usato {
            ui.label("Accendilo per scegliere le sue luci. Finché è spento StickPulse non gli manda niente.");
        } else if v.pausa {
            ui.label("In pausa i dispositivi sono lasciati liberi. Premi Riprendi, in alto, per scegliere le luci.");
        } else {
            match j.tipo {
                Tipo::Virpil => {
                    self.virpil(ui, v);
                    self.colori_personali(ui, j);
                }
                Tipo::PannelloVirpil | Tipo::Logitech(_) => self.pannello(ui, j),
                Tipo::Ursa => {
                    self.ursa(ui);
                    self.colori_personali(ui, j);
                }
                Tipo::Vkb => {
                    self.vkb(ui, j);
                    self.colori_personali(ui, j);
                    self.riposo_vkb(ui);
                }
            }
        }
        // Aprire la scheda non basta per avere colori propri.
        self.config.personali.retain(|p| !p.colori.is_empty());
        ui.add_space(4.0);
        ui.label(tenue(format!("Nome USB: {}, PID {:04X}", j.nome, j.pid)));
    }

    fn virpil(&mut self, ui: &mut Ui, v: &Vista) {
        self.guidata(ui);
        ui.add_space(4.0);
        altro(ui, "manuale", "Scelta manuale", |ui| {
            ui.label("Premi un numero per usarlo o non usarlo più: lampeggia per 3 secondi, così vedi qual è. In chiaro quelli usati.");
            for scheda in Scheda::TUTTE {
                ui.add_space(4.0);
                ui.label(tenue(scheda.nome()));
                self.numeri(ui, 1..=scheda.quanti(), |f, ui, n| {
                    let led: Led = (scheda, n);
                    let scelto = f.config.led.contains(&led);
                    let r = casella(ui, &n.to_string(), scelto, v.trova == Some(led), None).on_hover_text("Clic destro: fallo solo lampeggiare");
                    if r.clicked() {
                        f.usa_led(led, !scelto);
                        f.config.led_visti = true;
                    }
                    if r.clicked() || r.secondary_clicked() {
                        f.fai_lampeggiare(led);
                    }
                });
            }
        });
        ui.label(tenue("Questa scelta vale per tutti i joystick VIRPIL collegati. I colori delle situazioni si decidono nella pagina Colori."));
    }

    /// File di dieci caselle numerate.
    pub(super) fn numeri(&mut self, ui: &mut Ui, quali: std::ops::RangeInclusive<u8>, mut una: impl FnMut(&mut Self, &mut Ui, u8)) {
        let tutti: Vec<u8> = quali.collect();
        for fila in tutti.chunks(10) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for &n in fila {
                    una(self, ui, n);
                }
            });
        }
    }

    fn usa_led(&mut self, led: Led, usa: bool) {
        self.config.led.retain(|l| *l != led);
        if usa {
            self.config.led.push(led);
        }
    }

    fn fai_lampeggiare(&self, led: Led) {
        self.condiviso.lock().unwrap().trova = Some((led, Instant::now() + DURATA_PROVA));
    }

    /// Un LED alla volta: "lampeggia?" sì o no.
    fn guidata(&mut self, ui: &mut Ui) {
        // Prima le schede dove di solito sono i LED delle impugnature.
        let ordine = [Scheda::Add, Scheda::Extra, Scheda::OnBoard, Scheda::Slave];
        let tutti: Vec<Led> = ordine.iter().flat_map(|s| (1..=s.quanti()).map(move |n| (*s, n))).collect();
        let Some(i) = self.ricerca else {
            ui.label(match self.config.led.len() {
                0 => "Nessun LED scelto: le luci restano quelle del profilo.".to_string(),
                1 => "Si colora 1 LED.".into(),
                n => format!("Si colorano {n} LED."),
            });
            ui.horizontal(|ui| {
                if principale(ui, format!("{}  Cerca i LED", segni::MAGNIFYING_GLASS)).clicked() {
                    self.ricerca = Some(0);
                }
                if !self.config.led.is_empty() && ui.add(Button::new(format!("{}  Prova", segni::PLAY)).min_size(vec2(0.0, 36.0))).clicked() {
                    self.prova_luci(&regole_di_partenza()[1]);
                }
            });
            ui.label(tenue("La ricerca fa lampeggiare i LED uno alla volta e tu dici quali vedi."));
            return;
        };
        let led = tutti[i];
        self.fai_lampeggiare(led);
        let mut avanti = false;
        ui.label(titolo("Vedi un LED che lampeggia bianco e viola?", 22.0));
        let trovati = self.config.led.len();
        ui.label(tenue(format!("Prova {} di {}: {} {}. LED scelti finora: {trovati}", i + 1, tutti.len(), led.0.nome(), led.1)));
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width().min(420.0), 4.0), Sense::hover());
        ui.painter().rect_filled(area, 2.0, LATO);
        ui.painter().rect_filled(area.with_max_x(area.left() + area.width() * (i + 1) as f32 / tutti.len() as f32), 2.0, TESTO);
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            for (testo, usa) in [("Sì, usalo", true), ("No", false)] {
                let r = if usa { principale(ui, testo) } else { ui.add(Button::new(testo).min_size(vec2(72.0, 36.0))) };
                if r.clicked() {
                    self.usa_led(led, usa);
                    self.config.led_visti |= usa;
                    avanti = true;
                }
            }
            ui.add_space(12.0);
            if ui.add(Button::new("Ho finito").min_size(vec2(0.0, 36.0))).clicked() {
                self.ricerca = None;
                self.config.led_visti = true;
            }
        });
        ui.label(tenue("Quando hai trovato tutti i LED che vedi, premi Ho finito."));
        if avanti {
            self.ricerca = Some(i + 1).filter(|i| *i < tutti.len());
        }
        if self.ricerca.is_none() {
            self.condiviso.lock().unwrap().trova = None;
        }
    }

    fn ursa(&mut self, ui: &mut Ui) {
        ui.label("Luce quando non succede niente");
        ui.spacing_mut().slider_width = 280.0;
        ui.add(Slider::new(&mut self.config.luce_ursa, 0..=100).suffix("%"));
        ui.label(tenue("La luce è solo bianca: nelle situazioni cambia intensità o lampeggia. La vibrazione si sceglie in Colori, tra le altre opzioni di ogni situazione."));
        ui.add_space(4.0);
        if principale(ui, format!("{}  Prova luce e vibrazione", segni::PLAY)).clicked() {
            let mut r = regole_di_partenza().swap_remove(1);
            (r.vibrazione, r.forza) = (Vibrazione::Impulsi, 60);
            self.prova_luci(&r);
        }
    }

    fn vkb(&mut self, ui: &mut Ui, j: &Joystick) {
        let luci = self.config.luci_vkb(j.pid);
        let piene = luci.len() >= vkb::MASSIMO;
        let noto = |n: u8| vkb::LUCI.iter().find(|l| l.0 == n).map(|l| l.1.to_string());
        let altre = luci.iter().filter(|n| noto(**n).is_none());
        ui.label(forte("Luci da colorare"));
        ui.label(tenue(format!("Premine una: lampeggia per 3 secondi, così vedi qual è. Ne serve almeno una, al massimo {}.", vkb::MASSIMO)));
        ui.horizontal_wrapped(|ui| {
            for &n in vkb::LUCI.iter().map(|l| &l.0).chain(altre) {
                let scelta = luci.contains(&n);
                let nome = noto(n).unwrap_or_else(|| format!("LED {n}"));
                if casella(ui, &nome, scelta, false, None).clicked() {
                    // L'ultima resta comunque, e oltre il massimo non se ne aggiungono.
                    self.config.usa_led_vkb(j.pid, n, !scelta);
                    self.lampeggia_tasto(j.pid, (Scheda::OnBoard, n));
                }
            }
        });
        altro(ui, "altre", "Altre opzioni", |ui| {
            ui.label("Il tuo modello ha altre luci? Prova i numeri e aggiungi quelli che vedi lampeggiare.");
            ui.horizontal(|ui| {
                ui.spacing_mut().interact_size.y = 36.0;
                ui.label("LED numero");
                let prima = self.led_a_mano;
                ui.add(DragValue::new(&mut self.led_a_mano).range(NUMERI_VKB));
                for (segno, passo, spiega) in [(segni::MINUS, -1, "Il numero prima"), (segni::PLUS, 1, "Il numero dopo")] {
                    if ui.add(Button::new(segno).min_size(vec2(36.0, 36.0))).on_hover_text(spiega).clicked() {
                        self.led_a_mano = self.led_a_mano.saturating_add_signed(passo).min(*NUMERI_VKB.end());
                    }
                }
                let n = self.led_a_mano;
                let lampeggia = ui.add(Button::new("Fallo lampeggiare").min_size(vec2(0.0, 36.0))).clicked();
                if lampeggia || n != prima {
                    self.lampeggia_tasto(j.pid, (Scheda::OnBoard, n));
                }
                if ui.add_enabled(!piene && !luci.contains(&n), Button::new("Aggiungi").min_size(vec2(0.0, 36.0))).clicked() {
                    self.config.usa_led_vkb(j.pid, n, true);
                }
            });
            ui.label(tenue(if piene { "Per aggiungerne un'altra togline prima una." } else { "Le manette S-TECS usano 0, 1, 2, 3 e 10. I moduli hanno numeri dal 10 in su." }));
        });
    }

    /// Il colore delle luci che non ne hanno uno loro: un VKB non sa tornare da solo al profilo.
    fn riposo_vkb(&mut self, ui: &mut Ui) {
        altro(ui, "riposo-vkb", "Colore di tutti i VKB", |ui| {
            ui.label(tenue("Per le luci senza un colore tuo, se non ne hai scelto uno nemmeno in Colori."));
            ui.scope(|ui| {
                ui.set_max_width(376.0);
                scegli_colore(ui, "riposo", &mut self.config.riposo_vkb);
            });
        });
        ui.label(tenue("Le luci che non hanno tutti i colori mostrano solo quanto è forte quello scelto."));
        ui.label(tenue("Per riavere i colori del profilo spegni qui il joystick, poi scollegalo e ricollegalo."));
    }

    pub(super) fn lampeggia_tasto(&self, pid: u16, led: Led) {
        self.condiviso.lock().unwrap().trova_tasto = Some((pid, led, Instant::now() + DURATA_PROVA));
    }
}

/// Che cosa si può collegare.
fn nessuno(ui: &mut Ui) {
    scheda(ui, |ui| {
        ui.heading("Nessun dispositivo collegato");
        ui.label("Collega il joystick o il pannello al PC: compare qui da solo in pochi secondi.");
        ui.add_space(12.0);
        ui.label(forte("Funzionano questi"));
        ui.add_space(4.0);
        for (disegno, nome, cosa) in [
            (Disegno::Virpil { destro: true }, "VIRPIL", "Joystick, manette e pannelli con LED a colori"),
            (Disegno::Vkb { destro: true }, "VKB", "Joystick e manette con LED a colori"),
            (Disegno::Ursa { destro: true }, "WINWING Ursa Minor", "Luce bianca e vibrazione"),
            (Disegno::SwitchPanel, "Logitech Switch Panel", "Le tre luci del carrello"),
            (Disegno::MultiPanel, "Logitech Multi Panel", "Gli otto tasti luminosi"),
        ] {
            let (_, area) = ui.allocate_space(vec2(ui.available_width(), 64.0));
            let y = area.center().y;
            dispositivo(ui.painter(), Rect::from_center_size(pos2(area.left() + 32.0, y), Vec2::splat(60.0)), disegno, GRIGIO, false);
            let x = area.left() + 84.0;
            let largo = area.right() - x;
            testo_corto(ui.painter(), pos2(x, y - 11.0), largo, nome, TextStyle::Button.resolve(ui.style()), TESTO);
            testo_corto(ui.painter(), pos2(x, y + 11.0), largo, cosa, TextStyle::Small.resolve(ui.style()), TENUE);
        }
    });
}
