//! I colori dei singoli tasti di un pannello.
use super::{Finestra, aggiungi::Per, colori::{aspetto, quadretto, tinta}, pezzi::*};
use crate::{
    Joystick,
    config::{Colore, Condizione, Effetto, Led, Regola, SPENTO, Scheda, Tasto, regole_di_partenza},
    logitech::Logitech,
    stile::*,
};
use eframe::egui::{Align2, Button, CursorIcon, FontId, Role, Sense, TextStyle, Ui, WidgetInfo, pos2, vec2};
use egui_phosphor::regular as segni;

/// Quanto è larga la parte che cambia i colori di un tasto.
const EDITOR: f32 = 376.0;

pub fn nome_tasto(l: Option<Logitech>, n: u8) -> String {
    l.and_then(|l| l.luci().get(n as usize - 1)).map_or_else(|| n.to_string(), |s| s.to_string())
}

/// Le luci dello Switch Panel come su un aereo vero.
pub fn luci_carrello(pid: u16) -> Vec<Tasto> {
    let regole = regole_di_partenza();
    let r = |quando, colore, effetto| {
        let r = regole.iter().find(|r| r.quando == quando).cloned();
        r.map(|r| Regola { attiva: true, colore, effetto, ..r })
    };
    let situazioni: Vec<_> = [
        r(Condizione::CarrelloMuove, Colore(3, 0, 0), Effetto::Lento),
        r(Condizione::CarrelloGiu, Colore(0, 3, 0), Effetto::Fisso),
    ]
    .into_iter()
    .flatten()
    .collect();
    let luci = 1..=Logitech::Switch.luci().len() as u8;
    luci.map(|n| Tasto { pid, led: (Scheda::OnBoard, n), riposo: None, situazioni: situazioni.clone() }).collect()
}

impl Finestra {
    pub(super) fn pannello(&mut self, ui: &mut Ui, j: &Joystick) {
        let l = j.tipo.logitech();
        if l == Some(Logitech::Switch) && !self.config.tasti.iter().any(|t| t.pid == j.pid) {
            if principale(ui, "Usa le tre luci per il carrello").clicked() {
                self.config.tasti.extend(luci_carrello(j.pid));
            }
            ui.label(tenue("Verdi quando è abbassato, rosse lampeggianti mentre si muove, spente quando è alzato. Oppure scegli una luce alla volta."));
            ui.add_space(4.0);
        }
        ui.label(if l == Some(Logitech::Switch) { "Premi una luce: lampeggia per 3 secondi, così vedi qual è." } else { "Premi un tasto: lampeggia per 3 secondi, così vedi qual è." });
        let quanti = l.map_or(Scheda::OnBoard.quanti(), |l| l.luci().len() as u8);
        self.numeri(ui, 1..=quanti, |f, ui, n| {
            let led: Led = (Scheda::OnBoard, n);
            let tasto = f.config.tasti.iter().find(|t| (t.pid, t.led) == (j.pid, led));
            let colore = tasto.and_then(|t| t.situazioni.first().map(|r| r.colore).or(t.riposo));
            let colore = colore.map(|c| schermo(l.map_or(c, |l| l.adatta(c))));
            if casella(ui, &nome_tasto(l, n), tasto.is_some(), f.tasto == Some((j.pid, led)), colore).clicked() {
                (f.tasto, f.situazione) = (Some((j.pid, led)), None);
                f.lampeggia_tasto(j.pid, led);
            }
        });
        ui.label(tenue(match l {
            None => "Sotto ai numeri c'è il colore scelto da te. I numeri possono essere più dei tasti del pannello.",
            Some(Logitech::Switch) => "Queste luci fanno solo verde, rosso e giallo.",
            Some(Logitech::Multi) => "Questi tasti hanno una luce sola, senza colori. Mentre li usi le cifre del pannello restano spente.",
        }));
        let Some((_, led)) = self.tasto.filter(|t| t.0 == j.pid) else { return };

        // Si lavora su una copia: un tasto senza più scelte sparisce dalle impostazioni.
        let posto = self.config.tasti.iter().position(|t| (t.pid, t.led) == (j.pid, led));
        let mut t = posto.map_or(Tasto { pid: j.pid, led, riposo: None, situazioni: vec![] }, |i| self.config.tasti[i].clone());
        ui.add_space(4.0);
        ui.separator();
        ui.push_id(led, |ui| self.editor_tasto(ui, &mut t, l));
        let vuoto = t.riposo.is_none() && t.situazioni.is_empty();
        match posto {
            Some(i) if vuoto => drop(self.config.tasti.remove(i)),
            Some(i) => self.config.tasti[i] = t,
            None if !vuoto => self.config.tasti.push(t),
            None => {}
        }
    }

    fn editor_tasto(&mut self, ui: &mut Ui, t: &mut Tasto, l: Option<Logitech>) {
        let nome = if l.is_some() { nome_tasto(l, t.led.1) } else { format!("Tasto {}", t.led.1) };
        ui.label(titolo(&nome, 22.0));
        ui.label(match t.situazioni.len() {
            0 => "Scegli che cosa lo colora.",
            1 => "Lo colora questa situazione.",
            _ => "Se succedono più cose insieme vince quella più in alto.",
        });
        let (mut sposta, mut togli) = (None, None);
        let quante = t.situazioni.len();
        for (i, r) in t.situazioni.iter_mut().enumerate() {
            let aperta = self.situazione == Some(r.quando);
            ui.push_id(r.quando, |ui| {
                ui.horizontal(|ui| {
                    quadretto(ui, r);
                    if apribile(ui, r.quando.nome(), aperta) {
                        self.situazione = (!aperta).then_some(r.quando);
                    }
                    let segno = |s| Button::new(s).min_size(vec2(34.0, 34.0));
                    if ui.add(segno(segni::PLAY)).on_hover_text("Prova per 3 secondi, su tutti i dispositivi").clicked() {
                        self.prova(r);
                    }
                    if quante > 1 {
                        if ui.add_enabled(i > 0, segno(segni::ARROW_UP)).on_hover_text("Più importante").clicked() {
                            sposta = Some((i, i - 1));
                        }
                        if ui.add_enabled(i + 1 < quante, segno(segni::ARROW_DOWN)).on_hover_text("Meno importante").clicked() {
                            sposta = Some((i, i + 1));
                        }
                    }
                    if ui.add(segno(segni::X)).on_hover_text("Togli").clicked() {
                        togli = Some(i);
                    }
                });
                if self.situazione == Some(r.quando) {
                    ui.scope(|ui| {
                        ui.set_max_width(EDITOR);
                        aspetto(ui, r, l, false);
                    });
                    ui.add_space(8.0);
                }
            });
        }
        if let Some((da, a)) = sposta {
            t.situazioni.swap(da, a);
        }
        if let Some(i) = togli {
            self.ricorda(format!("{} tolta da {nome}", t.situazioni[i].quando.nome()));
            t.situazioni.remove(i);
        }
        let testo = format!("{}  Aggiungi situazione", segni::PLUS);
        let b = if quante == 0 { principale(ui, testo) } else { ui.add(Button::new(testo).min_size(vec2(0.0, 36.0))) };
        if b.clicked() {
            self.chiedi_situazione(Per::Tasto(t.pid, t.led, l));
        }
        ui.add_space(8.0);
        ui.label(forte("Quando non succede niente"));
        ui.scope(|ui| {
            ui.set_max_width(EDITOR);
            riposo(ui, t, l);
        });
    }
}

/// Una voce che si apre sotto di sé.
fn apribile(ui: &mut Ui, nome: &str, aperta: bool) -> bool {
    let (area, r) = ui.allocate_exact_size(vec2(270.0, 34.0), Sense::click());
    ui.painter().rect_filled(area, 8.0, if r.hovered() { LINEA } else { SOPRA });
    fuoco(ui, &r, area, 8.0);
    let y = area.center().y;
    testo_corto(ui.painter(), pos2(area.left() + 12.0, y), 226.0, nome, TextStyle::Button.resolve(ui.style()), TESTO);
    let segno = if aperta { segni::CARET_UP } else { segni::CARET_DOWN };
    ui.painter().text(pos2(area.right() - 17.0, y), Align2::CENTER_CENTER, segno, FontId::proportional(15.0), TENUE);
    r.widget_info(|| WidgetInfo::selected(Role::Button, true, aperta, nome));
    r.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

fn riposo(ui: &mut Ui, t: &mut Tasto, l: Option<Logitech>) {
    if l.is_some() {
        let mut c = t.riposo.unwrap_or(SPENTO);
        tinta(ui, "riposo", &mut c, l);
        t.riposo = Some(c).filter(|c| *c != SPENTO);
        return;
    }
    let mut profilo = t.riposo.is_none();
    segmenti(ui, &mut profilo, &[(true, "Del profilo VIRPIL"), (false, "Scelto da te")]);
    if profilo {
        t.riposo = None;
        ui.label(tenue("Per tornare al profilo il pannello va ripristinato tutto: si perdono i colori messi da altri programmi. Con un colore scelto da te non succede."));
    } else {
        scegli_colore(ui, "riposo", t.riposo.get_or_insert(Colore(1, 1, 1)));
    }
}
