//! I colori scelti dall'utente a parte dal gioco, LED per LED dove il dispositivo lo permette.
use super::{Finestra, luci::{come_reagisce, i_tuoi_colori}, pezzi::*};
use crate::{
    Joystick, Tipo,
    config::{Colore, Led, Scheda},
    openrgb::{Periferica, Zona},
    reazioni::Luce,
    stile::*,
    vkb,
};
use eframe::egui::{Button, Color32, CursorIcon, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, vec2};

impl Finestra {
    /// Come reagisce un joystick e, per VIRPIL e VKB, un colore per ogni LED scelto.
    pub(super) fn colori_personali(&mut self, ui: &mut Ui, j: &Joystick) {
        ui.add_space(8.0);
        ui.label(forte("Nel gioco"));
        let (c, luce) = (&mut self.config, Luce::Joystick(j.pid));
        come_reagisce(ui, c, &luce, true);
        let led: Vec<(Led, String)> = match j.tipo {
            Tipo::Virpil => c.led.iter().map(|l| (*l, format!("{} {}", l.0.nome(), l.1))).collect(),
            Tipo::Vkb => {
                let nome = |n: u8| vkb::LUCI.iter().find(|l| l.0 == n).map_or_else(|| format!("LED {n}"), |l| l.1.to_string());
                c.luci_vkb(j.pid).into_iter().map(|n| ((Scheda::OnBoard, n), nome(n))).collect()
            }
            _ => vec![],
        };
        if led.is_empty() {
            return;
        }
        i_tuoi_colori(ui, c, &luce);
        // Una luce tolta nel frattempo non resta scelta.
        let scelto = self.led_personale.filter(|l| led.iter().any(|(q, _)| q == l));
        let personale = c.personale_mut(j.pid);
        ui.horizontal_wrapped(|ui| {
            if casella(ui, "Tutte", scelto.is_none(), false, None).clicked() {
                self.led_personale = None;
            }
            for (l, nome) in &led {
                let colore = personale.colore(*l).map_or(GRIGIO, schermo);
                if casella(ui, nome, false, scelto == Some(*l), Some(colore)).clicked() {
                    self.led_personale = Some(*l);
                }
            }
        });
        let quali: Vec<Led> = led.iter().map(|l| l.0).filter(|l| scelto.is_none_or(|s| s == *l)).collect();
        let prima = personale.colore(quali[0]).filter(|c| quali.iter().all(|l| personale.colore(*l) == Some(*c)));
        // Un colore che non c'è nella tavolozza, così nessuno sembra già scelto.
        let mut colore = prima.unwrap_or(NESSUNO);
        ui.scope(|ui| {
            ui.set_max_width(376.0);
            scegli_colore(ui, "personale", &mut colore);
        });
        if colore != prima.unwrap_or(NESSUNO) {
            let colore = Colore(colore.0.min(3), colore.1.min(3), colore.2.min(3));
            quali.iter().for_each(|l| personale.colora(*l, Some(colore)));
        }
        let ha = quali.iter().any(|l| personale.colore(*l).is_some());
        if ui.add_enabled(ha, Button::new("Togli il colore").min_size(vec2(0.0, 36.0))).clicked() {
            quali.iter().for_each(|l| personale.colora(*l, None));
        }
        ui.label(tenue("Senza un colore tuo vale quello scelto in Colori, alla voce Tutto il resto del tempo."));
    }

    /// Una griglia da dipingere per ogni zona di una periferica.
    pub(super) fn dipingi(&mut self, ui: &mut Ui, p: &Periferica) {
        let c = &mut self.config.openrgb;
        let mut attivo = c.personale(&p.nome).is_some();
        if opzione(ui, &mut attivo, "Colori scelti da te", "Un colore per ogni LED, quando non lo decide il gioco") {
            c.usa_personale(&p.nome, attivo);
        }
        // Il numero appena scelto, anche se OpenRGB non l'ha ancora confermato.
        let zone: Vec<Zona> = p.zone.iter().map(|z| Zona { led: c.misura(p, &z.nome).map_or(z.led, |n| n.min(z.massimo)), ..z.clone() }).collect();
        let Some(personale) = c.personale_mut(&p.nome) else { return };
        let pennello = &mut self.pennello;
        scegli_pennello(ui, pennello);
        ui.horizontal(|ui| {
            if ui.add(Button::new("Colora tutto").min_size(vec2(0.0, 36.0))).clicked() {
                for z in &zone {
                    personale.colora_zona(z.numero, z.led as usize, *pennello);
                }
            }
            ui.label(tenue("Oppure premi i LED qui sotto, o trascina per colorarne tanti."));
        });
        let mut inizio = 0;
        for (z, prima) in zone.iter().zip(&p.zone) {
            let nomi = p.led.get(inizio..inizio + prima.led as usize).unwrap_or_default();
            inizio += prima.led as usize;
            if z.led == 0 {
                continue;
            }
            ui.push_id(z.numero, |ui| {
                ui.horizontal(|ui| {
                    ui.label(&z.nome);
                    if ui.button("Colora questa zona").clicked() {
                        personale.colora_zona(z.numero, z.led as usize, *pennello);
                    }
                });
                if let Some(i) = griglia(ui, z, nomi, |i| personale.led(z.numero, i)) {
                    personale.colora_led(z.numero, z.led as usize, i, *pennello);
                }
            });
        }
    }
}

/// Dove sta ogni LED: colonna, riga e numero nella zona. Le tastiere hanno la loro mappa, il resto va a capo.
pub fn posti(z: &Zona, colonne: usize) -> Vec<(usize, usize, usize)> {
    if z.larga == 0 {
        return (0..z.led as usize).map(|i| (i % colonne, i / colonne, i)).collect();
    }
    let larga = z.larga as usize;
    z.mappa.iter().enumerate().filter(|(_, n)| **n < z.led).map(|(i, n)| (i % larga, i / larga, *n as usize)).collect()
}

/// I LED di una zona. Restituisce quello da colorare.
fn griglia(ui: &mut Ui, z: &Zona, nomi: &[String], colore: impl Fn(usize) -> [u8; 3]) -> Option<usize> {
    let largo = ui.available_width();
    let lato = if z.larga > 0 { (largo / z.larga as f32).clamp(8.0, 32.0) } else { 28.0 };
    let posti = posti(z, (largo / lato).floor().max(1.0) as usize);
    let (colonne, righe) = posti.iter().fold((0, 0), |(c, r), p| (c.max(p.0 + 1), r.max(p.1 + 1)));
    let (area, r) = ui.allocate_exact_size(vec2(colonne as f32, righe as f32) * lato, Sense::click_and_drag());
    let dove = |p: &(usize, usize, usize)| Rect::from_min_size(area.min + vec2(p.0 as f32, p.1 as f32) * lato, Vec2::splat(lato));
    let sotto = |q| posti.iter().find(|p| dove(p).contains(q));
    let sopra = r.hover_pos().and_then(sotto);
    for p in &posti {
        let q = dove(p).shrink(1.5);
        let [rosso, verde, blu] = colore(p.2);
        ui.painter().rect_filled(q, 4.0, Color32::from_rgb(rosso, verde, blu));
        let bordo = if sopra == Some(p) { Stroke::new(2.0, TESTO) } else { Stroke::new(1.0, Color32::from_white_alpha(40)) };
        ui.painter().rect_stroke(q, 4.0, bordo, StrokeKind::Inside);
    }
    let premuto = r.is_pointer_button_down_on() || r.clicked();
    let da_colorare = r.interact_pointer_pos().filter(|_| premuto).and_then(sotto).map(|p| p.2);
    if let Some(p) = sopra {
        let nome = nomi.get(p.2).filter(|n| !n.is_empty()).cloned().unwrap_or_else(|| format!("LED {}", p.2 + 1));
        r.on_hover_cursor(CursorIcon::PointingHand).on_hover_text_at_pointer(nome);
    }
    da_colorare
}

/// I colori pronti, e il selettore per tutti gli altri.
fn scegli_pennello(ui: &mut Ui, pennello: &mut [u8; 3]) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(8.0);
        for (colore, nome) in PRONTI {
            let [r, g, b, _] = crate::openrgb::rgb(colore);
            let (area, risposta) = ui.allocate_exact_size(vec2(32.0, 30.0), Sense::click());
            ui.painter().rect_filled(area, 7.0, Color32::from_rgb(r, g, b));
            let scelto = *pennello == [r, g, b];
            let bordo = if scelto || risposta.hovered() { TESTO } else { LINEA };
            ui.painter().rect_stroke(area, 7.0, Stroke::new(if scelto { 2.0 } else { 1.0 }, bordo), StrokeKind::Outside);
            if risposta.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(nome).clicked() {
                *pennello = [r, g, b];
            }
        }
        ui.spacing_mut().interact_size = vec2(56.0, 30.0);
        ui.color_edit_button_srgb(pennello).on_hover_text("Qualunque altro colore");
    });
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn i_led_stanno_al_loro_posto() {
        let mut z = Zona::finta("Strip", 60, 5);
        assert_eq!(posti(&z, 3), [(0, 0, 0), (1, 0, 1), (2, 0, 2), (0, 1, 3), (1, 1, 4)]);
        // Una tastiera con un buco, e un numero che non esiste.
        (z.larga, z.mappa) = (3, vec![0, u32::MAX, 1, 2, 3, 99]);
        assert_eq!(posti(&z, 1), [(0, 0, 0), (2, 0, 1), (0, 1, 2), (1, 1, 3)]);
    }
}
