//! La pagina delle altre luci, e la scheda della strip LED: collegamento, quantità di luce, colore di riposo.
use super::{AltraLuce, Finestra, luci::{come_reagisce, i_tuoi_colori}, pezzi::*, stato::*};
use crate::{
    config::{Chiusura, Colore, Controller, Effetto, Ordine, SPENTO, Striscia, regole_di_partenza},
    disegni::{Disegno, dispositivo},
    miboxer,
    reazioni::Luce,
    stile::*,
    striscia::{self, Linea, Rete},
};
use eframe::egui::{Align, Color32, Grid, Layout, Margin, Rect, Slider, TextEdit, Ui, UiBuilder, Vec2, pos2, vec2};
use egui_phosphor::regular as segni;

fn riassunto_ritardo(l: &Linea) -> String {
    let Some(r) = l.ritardo() else { return "misuro il ritardo…".into() };
    // Si misura andata e ritorno: il comando ci mette circa la metà.
    let ms = |v: f32| format!("{:.1}", v / 2.0).replace('.', ",");
    format!("ritardo {} ms, al peggio {} ms, persi {:.0}%", ms(r.tipico), ms(r.peggiore), r.persi)
}

impl Finestra {
    pub(super) fn altre_luci(&mut self, ui: &mut Ui, v: &Vista) {
        let voci = [(AltraLuce::Strip, "Strip LED"), (AltraLuce::OpenRgb, "Tastiera, mouse e PC"), (AltraLuce::Hue, "Philips Hue")];
        segmenti(ui, &mut self.altra_luce, &voci);
        match self.altra_luce {
            AltraLuce::Strip => self.striscia(ui, v),
            AltraLuce::OpenRgb => self.openrgb(ui, v),
            AltraLuce::Hue => self.hue(ui, v),
        }
    }

    fn striscia(&mut self, ui: &mut Ui, v: &Vista) {
        let luce = luce_strip(&self.config, v);
        let s = &mut self.config.striscia;
        scheda(ui, |ui| {
            let (_, area) = ui.allocate_space(vec2(ui.available_width(), 84.0));
            let quadro = Rect::from_center_size(pos2(area.left() + 46.0, area.center().y), Vec2::splat(92.0));
            dispositivo(ui.painter(), quadro, Disegno::Strip, luce.unwrap_or(GRIGIO), luce.is_some_and(|l| l != schermo(SPENTO)));
            let testo = Rect::from_min_max(pos2(area.left() + 116.0, area.top() + 10.0), area.max);
            let mut dentro = ui.new_child(UiBuilder::new().max_rect(testo).layout(Layout::top_down(Align::LEFT)));
            dentro.heading("Strip LED");
            opzione(&mut dentro, &mut s.attiva, "Usa la strip", "Mostra le stesse situazioni dei joystick, su tutta la strip");
            if !s.attiva {
                ui.add_space(4.0);
                ui.label(tenue("Serve un controller MiBoxer Wi-Fi, per le strip comuni, oppure un ESP32, per quelle a LED indirizzabili."));
            }
            if s.attiva {
                ui.add_space(8.0);
                ui.label("Che cosa la comanda");
                segmenti(ui, &mut s.controller, &[(Controller::Miboxer, "MiBoxer Wi-Fi"), (Controller::Esp32, "ESP32, LED indirizzabili")]);
            }
        });
        if !s.attiva {
            return;
        }
        let esp32 = s.controller == Controller::Esp32;
        scheda(ui, |ui| if esp32 { collegamento_esp32(ui, v) } else { collegamento_miboxer(ui, v, s) });
        if esp32 && v.usb.dove.is_some() {
            scheda(ui, |ui| self.rete(ui, v));
        }
        scheda(ui, |ui| self.luce_della_strip(ui, esp32));
        scheda(ui, |ui| {
            ui.heading("Nel gioco");
            come_reagisce(ui, &mut self.config, &Luce::Strip, true);
            i_tuoi_colori(ui, &self.config, &Luce::Strip);
            ui.scope(|ui| {
                ui.set_max_width(376.0);
                scegli_colore(ui, "riposo", &mut self.config.striscia.riposo);
            });
        });
    }

    fn rete(&mut self, ui: &mut Ui, v: &Vista) {
        ui.heading("Rete Wi-Fi della scheda");
        let (colore, testo) = match v.scheda.map(|s| (s.rete, s.segnale)) {
            Some((Rete::Collegata, segnale)) => (VERDE, format!("Collegata, segnale {segnale} dBm")),
            Some((Rete::Cerca, _)) => (GIALLO, "Si sta collegando…".into()),
            Some((Rete::Password, _)) => (ROSSO, "La rete rifiuta la password".into()),
            Some((Rete::NonTrovata, _)) => (ROSSO, "Rete non trovata: serve una rete a 2,4 GHz".into()),
            _ => (TENUE, "Non ancora impostata".into()),
        };
        stato(ui, colore, &testo);
        let (nome, password) = &mut self.rete;
        Grid::new("rete").num_columns(2).spacing([18.0, 8.0]).show(ui, |ui| {
            ui.label("Nome");
            ui.add(TextEdit::singleline(nome).desired_width(260.0).margin(Margin::symmetric(12, 8)));
            ui.end_row();
            ui.label("Password");
            ui.add(TextEdit::singleline(password).password(true).desired_width(260.0).margin(Margin::symmetric(12, 8)));
            ui.end_row();
        });
        let valida = striscia::rete_valida(nome, password);
        if ui.add_enabled_ui(valida, |ui| principale(ui, "Manda alla scheda")).inner.clicked() {
            self.condiviso.lock().unwrap().collegamenti.rete_nuova = Some((nome.clone(), std::mem::take(password)));
        }
        ui.label(tenue("Passa dal cavo e resta nella scheda: StickPulse non la salva. L'ESP32 vede solo le reti a 2,4 GHz."));
    }

    fn luce_della_strip(&mut self, ui: &mut Ui, esp32: bool) {
        let s = &mut self.config.striscia;
        ui.heading("Luce");
        Grid::new("strip").num_columns(2).spacing([18.0, 10.0]).show(ui, |ui| {
            ui.spacing_mut().slider_width = 260.0;
            ui.label("Luminosità");
            ui.add(Slider::new(&mut s.luminosita, 1..=100).suffix("%"));
            ui.end_row();
            if esp32 {
                ui.label("Quanti LED ha");
                ui.add(Slider::new(&mut s.quanti, 1..=striscia::MASSIMO).logarithmic(true));
                ui.end_row();
                ui.label("Corrente massima");
                ui.add(con_virgola(Slider::new(&mut s.ampere, 0.5..=20.0).step_by(0.5).suffix(" A")));
                ui.end_row();
            }
        });
        if esp32 {
            ui.label(tenue("Metti circa l'80% di quello che dà l'alimentatore: oltre, la luminosità si abbassa da sola."));
        }
        ui.add_space(4.0);
        ui.label("Controlla i colori");
        let mut da_provare = None;
        ui.horizontal(|ui| {
            for (nome, colore) in [("Rosso", Colore(3, 0, 0)), ("Verde", Colore(0, 3, 0)), ("Blu", Colore(0, 0, 3))] {
                if ui.button(format!("{}  {nome}", segni::PLAY)).on_hover_text("Per 3 secondi, su tutti i dispositivi").clicked() {
                    let mut r = regole_di_partenza().swap_remove(0);
                    (r.colore, r.effetto) = (colore, Effetto::Fisso);
                    da_provare = Some(r);
                }
            }
        });
        if let Some(r) = da_provare {
            self.prova_luci(&r);
        }
        if !esp32 {
            ui.label(tenue("Se i colori sono scambiati, scambia i fili sui morsetti del controller, a corrente staccata."));
            return;
        }
        ui.label(tenue("Se premendo Rosso si accende un altro colore, cambia l'ordine."));
        ui.scope(|ui| {
            ui.set_max_width(480.0);
            segmenti(ui, &mut self.config.striscia.ordine, &[(Ordine::Grb, "GRB (WS2812B)"), (Ordine::Rgb, "RGB"), (Ordine::Brg, "BRG")]);
        });
    }
}

fn collegamento_miboxer(ui: &mut Ui, v: &Vista, s: &mut Striscia) {
    ui.heading("Collegamento");
    let (colore, testo): (Color32, String) = match (&v.miboxer.dove, &v.miboxer.errore) {
        (Some(d), _) => {
            let conferma = v.miboxer.tipico().map_or(String::new(), |ms| format!(", conferma in {ms:.0} ms"));
            (VERDE, format!("Collegato a {d}{conferma}"))
        }
        (_, Some(e)) => (ROSSO, e.clone()),
        _ => (GIALLO, "Lo sto cercando…".into()),
    };
    stato(ui, colore, &testo);
    if v.miboxer.dove.is_none() && !miboxer::chiave_presente() {
        ui.label("Serve la chiave del controller: si legge una volta sola con strumenti/chiave_miboxer.py.");
    }
    if v.miboxer.dove.is_none() {
        ui.label(tenue("Se non si collega, chiudi Smart Life sul telefono."));
    }
    ui.add_space(4.0);
    ui.label("Quando chiudo StickPulse o spengo il PC");
    ui.scope(|ui| {
        ui.set_max_width(480.0);
        segmenti(ui, &mut s.chiusura, &[(Chiusura::Spegni, "Spegni la strip"), (Chiusura::ComEra, "Torna com'era")]);
    });
    if s.chiusura == Chiusura::Spegni {
        ui.label(tenue("Se il PC si blocca o salta la corrente, la strip si spegne da sola entro due minuti."));
    }
}

fn collegamento_esp32(ui: &mut Ui, v: &Vista) {
    ui.heading("Collegamento");
    for (nome, l) in [("Wi-Fi", &v.wifi), ("Cavo USB", &v.usb)] {
        let (colore, testo) = match (&l.dove, &l.errore) {
            (Some(d), _) => (VERDE, format!("{nome}: collegato a {d}, {}", riassunto_ritardo(l))),
            (_, Some(e)) => (ROSSO, format!("{nome}: {e}")),
            _ => (TENUE, format!("{nome}: non collegato")),
        };
        stato(ui, colore, &testo);
    }
    if let Some(r) = v.wifi.ritardo() {
        ui.label(if r.va_bene() {
            "Il Wi-Fi è abbastanza veloce: puoi staccare il cavo USB."
        } else {
            "Il Wi-Fi è lento o perde pacchetti: conviene lasciare il cavo USB."
        });
    }
    ui.label(tenue(if v.scheda.is_none() {
        "La prima volta collega la scheda con il cavo USB: poi puoi darle il Wi-Fi."
    } else {
        "Se ci sono tutti e due i comandi passano da entrambi, e vale il primo che arriva."
    }));
}
