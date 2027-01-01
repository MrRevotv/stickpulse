//! Come reagisce ogni luce: la vista d'insieme in Colori, gli interruttori nella sua pagina, i colori diversi in una situazione.
use super::{AltraLuce, Finestra, Pagina, pezzi::*, stato::*};
use crate::{
    config::{Colore, Condizione, Config},
    disegni::{Disegno, dispositivo},
    reazioni::{Eccezione, Luce},
    stile::*,
};
use eframe::egui::{
    self, Align, Align2, Button, CursorIcon, FontId, Layout, Rect, Sense, TextStyle, Ui, UiBuilder, Vec2, pos2, vec2,
};
use egui_phosphor::regular as segni;

pub const RIGA_LUCE: f32 = 50.0;
/// Quanto è larga la colonna di un interruttore.
const COLONNA: f32 = 116.0;

/// Le luci in uso che seguono le situazioni di Colori, con il loro nome. I pannelli no: hanno le loro.
pub fn luci(c: &Config, v: &Vista) -> Vec<(Luce, String)> {
    let joystick = v.joystick.iter().filter(|j| usa(c, j) && !j.tipo.a_tasti());
    let mut tutte: Vec<_> = joystick.map(|j| (Luce::Joystick(j.pid), nome_umano(j.tipo, &j.nome))).collect();
    if c.striscia.attiva {
        tutte.push((Luce::Strip, "Strip LED".into()));
    }
    if c.openrgb.attivo {
        let pc = v.openrgb.periferiche.iter().filter(|p| c.openrgb.usa(p));
        tutte.extend(pc.map(|p| (Luce::Pc(p.nome.clone()), p.nome.clone())));
    }
    if c.hue.attivo {
        tutte.push((Luce::Hue, "Philips Hue".into()));
    }
    // Due dispositivi uguali hanno le stesse scelte: basta una riga.
    let mut viste = vec![];
    tutte.retain(|(l, _)| {
        let nuova = !viste.contains(l);
        viste.push(l.clone());
        nuova
    });
    tutte
}

/// Le situazioni in cui una luce non fa come le altre. Quelle tolte dall'elenco non contano, perché non succedono.
pub fn eccezioni(c: &Config, luce: &Luce) -> Vec<Condizione> {
    let mia = c.reazione(luce);
    c.regole.iter().filter(|r| mia.segue && r.attiva && mia.eccezione(r.quando).is_some()).map(|r| r.quando).collect()
}

/// Le scelte rapide sul lampeggio.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Lampeggiano {
    Tutte,
    Joystick,
    Nessuna,
}

impl Lampeggiano {
    fn nome(self) -> &'static str {
        match self {
            Lampeggiano::Tutte => "Lampeggiano tutte",
            Lampeggiano::Joystick => "Solo i joystick",
            Lampeggiano::Nessuna => "Nessuna",
        }
    }

    fn vale(self, l: &Luce) -> bool {
        match self {
            Lampeggiano::Tutte => true,
            Lampeggiano::Joystick => matches!(l, Luce::Joystick(_)),
            Lampeggiano::Nessuna => false,
        }
    }

    /// Quelle che hanno senso con queste luci.
    pub fn voci(luci: &[(Luce, String)]) -> Vec<Lampeggiano> {
        let mut possono = luci.iter().filter(|l| l.0 != Luce::Hue);
        let quante = possono.clone().count();
        let joystick = possono.clone().filter(|l| Lampeggiano::Joystick.vale(&l.0)).count();
        match (possono.nth(1), joystick) {
            (None, _) => vec![],
            (_, j) if j == 0 || j == quante => vec![Lampeggiano::Tutte, Lampeggiano::Nessuna],
            _ => vec![Lampeggiano::Tutte, Lampeggiano::Joystick, Lampeggiano::Nessuna],
        }
    }

    /// Quella che corrisponde a come sono messe adesso.
    pub fn adesso(c: &Config, luci: &[(Luce, String)]) -> Option<Lampeggiano> {
        let uguale = |q: &Lampeggiano| luci.iter().filter(|l| l.0 != Luce::Hue).all(|l| c.reazione(&l.0).lampeggia == q.vale(&l.0));
        Self::voci(luci).into_iter().find(uguale)
    }
}

/// I due interruttori di una luce, uguali in tutte le pagine. Dove ce ne sono tante la spiegazione si scrive una volta sola.
pub fn come_reagisce(ui: &mut Ui, c: &mut Config, luce: &Luce, spiega: bool) {
    let spiega = |testo| if spiega { testo } else { "" };
    let mut mia = c.reazione(luce);
    opzione(ui, &mut mia.segue, "Segue il gioco", spiega("Da spento resta sempre come quando non succede niente"));
    // Le Hue non reggono i lampeggi.
    if *luce != Luce::Hue {
        let mut lampeggia = mia.segue && mia.lampeggia;
        ui.add_enabled_ui(mia.segue, |ui| {
            if opzione(ui, &mut lampeggia, "Lampeggia", spiega("Da spento cambia colore e resta fissa")) {
                mia.lampeggia = lampeggia;
            }
        });
    }
    if mia != c.reazione(luce) {
        c.imposta_reazione(mia);
    }
    let nomi: Vec<_> = eccezioni(c, luce).iter().map(|q| q.nome()).collect();
    if !nomi.is_empty() {
        ui.label(tenue(format!("Fa a modo suo in: {}. Si cambia in Colori, dentro la situazione.", nomi.join(", "))));
    }
}

/// Il titolo dei colori scelti dall'utente, e quando si vedono.
pub fn i_tuoi_colori(ui: &mut Ui, c: &Config, luce: &Luce) {
    ui.add_space(8.0);
    ui.label(forte("I tuoi colori"));
    ui.label(tenue(if c.reazione(luce).segue { "Si vedono quando non succede niente." } else { "Si vedono sempre, perché non segue il gioco." }));
}

/// Dove stanno i due interruttori di una riga.
pub fn interruttori(area: Rect) -> [Rect; 2] {
    [1.5, 0.5].map(|n| Rect::from_center_size(pos2(area.right() - COLONNA * n, area.center().y), vec2(38.0, 22.0)))
}

impl Finestra {
    /// Tutte le luci in una tabella.
    pub(super) fn panoramica(&mut self, ui: &mut Ui, v: &Vista) {
        let luci = luci(&self.config, v);
        if luci.is_empty() {
            self.senza_luci(ui);
        } else {
            scheda(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.set_min_height(36.0);
                    ui.label("Chi non lampeggia cambia colore e resta fisso.");
                    // Il bottone c'è solo se serve, ma il suo posto resta: le righe sotto non si spostano.
                    if !self.config.reazioni.is_empty() {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let b = ui.add(Button::new("Rimetti tutte uguali").min_size(vec2(0.0, 36.0)));
                            if b.on_hover_text("Tutte seguono il gioco, lampeggiano e non hanno eccezioni").clicked() {
                                self.ricorda("Luci rimesse tutte uguali".into());
                                self.config.reazioni.clear();
                            }
                        });
                    }
                });
                self.scelta_rapida(ui, &luci);
                ui.add_space(4.0);
                let (_, area) = ui.allocate_space(vec2(ui.available_width(), 20.0));
                for (posto, nome) in interruttori(area).iter().zip(["Segue il gioco", "Lampeggia"]) {
                    ui.painter().text(posto.center(), Align2::CENTER_CENTER, nome, TextStyle::Small.resolve(ui.style()), TENUE);
                }
                ui.spacing_mut().item_spacing.y = 2.0;
                for (luce, nome) in &luci {
                    self.riga_luce(ui, v, luce, nome);
                }
            });
        }
        if luci.len() > 1 {
            ui.label(tenue("Per dare a una luce un colore diverso apri una situazione e premi Colori diversi per luce."));
        }
        if self.config.openrgb.attivo && !v.openrgb.aperto {
            ui.label(tenue("Tastiera, mouse e PC compaiono quando OpenRGB è collegato."));
        }
        if v.joystick.iter().any(|j| j.tipo.a_tasti() && usa(&self.config, j)) {
            ui.label(tenue("I pannelli si regolano tasto per tasto in Dispositivi."));
        }
    }

    fn senza_luci(&mut self, ui: &mut Ui) {
        scheda(ui, |ui| {
            ui.heading("Nessuna luce in uso");
            ui.label("Collega un joystick, oppure accendi strip LED, tastiera, PC o Philips Hue in Altre luci.");
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if principale(ui, "Apri Dispositivi").clicked() {
                    self.fai(Azione::Vai(Pagina::Dispositivi));
                }
                if ui.add(Button::new("Apri Altre luci").min_size(vec2(0.0, 36.0))).clicked() {
                    self.fai(Azione::Vai(Pagina::Striscia));
                }
            });
        });
    }

    pub(super) fn scelta_rapida(&mut self, ui: &mut Ui, luci: &[(Luce, String)]) {
        let voci: Vec<_> = Lampeggiano::voci(luci).into_iter().map(|q| (Some(q), q.nome())).collect();
        if voci.is_empty() {
            return;
        }
        let prima = Lampeggiano::adesso(&self.config, luci);
        let mut scelta = prima;
        segmenti(ui, &mut scelta, &voci);
        let Some(q) = scelta.filter(|_| scelta != prima) else { return };
        if prima.is_none() {
            // Erano state regolate una per una: si deve poter tornare indietro.
            self.ricorda("Lampeggio cambiato a tutte".into());
        }
        for (luce, _) in luci.iter().filter(|l| l.0 != Luce::Hue) {
            let mut mia = self.config.reazione(luce);
            mia.lampeggia = q.vale(luce);
            self.config.imposta_reazione(mia);
        }
    }

    pub(super) fn riga_luce(&mut self, ui: &mut Ui, v: &Vista, luce: &Luce, nome: &str) {
        ui.push_id(luce, |ui| {
            let (_, area) = ui.allocate_space(vec2(ui.available_width(), RIGA_LUCE));
            let zona = area.with_max_x(area.right() - COLONNA * 2.0 - 8.0);
            let r = ui.interact(zona, ui.scope_id().with("nome"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            let fondo = zona.expand2(vec2(8.0, 0.0));
            if r.hovered() {
                ui.painter().rect_filled(fondo, 8.0, SOPRA);
            }
            fuoco(ui, &r, fondo, 8.0);
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, nome));

            let (p, y) = (ui.painter(), zona.center().y);
            let colore = luce_di(&self.config, v, luce);
            let acceso = colore.is_some_and(|c| c != schermo(crate::config::SPENTO));
            let quadro = Rect::from_center_size(pos2(zona.left() + 26.0, y), Vec2::splat(48.0));
            match disegno_di(v, luce) {
                Ok(d) => dispositivo(p, quadro, d, colore.unwrap_or(GRIGIO), acceso),
                Err(segno) => {
                    let colore = colore.filter(|_| acceso).unwrap_or(TENUE);
                    p.text(quadro.center(), Align2::CENTER_CENTER, segno, FontId::proportional(27.0), colore);
                }
            }
            p.text(pos2(zona.right() - 8.0, y), Align2::CENTER_CENTER, segni::CARET_RIGHT, FontId::proportional(15.0), TENUE);
            let (x, diverse) = (zona.left() + 64.0, eccezioni(&self.config, luce).len());
            let largo = zona.right() - 24.0 - x;
            let su = if diverse > 0 { 10.0 } else { 0.0 };
            testo_corto(p, pos2(x, y - su), largo, nome, TextStyle::Button.resolve(ui.style()), TESTO);
            if diverse > 0 {
                let testo = if diverse == 1 { "1 eccezione".into() } else { format!("{diverse} eccezioni") };
                testo_corto(p, pos2(x, y + 11.0), largo, &testo, TextStyle::Small.resolve(ui.style()), TENUE);
            }

            let mut mia = self.config.reazione(luce);
            let [segue, lampeggia] = interruttori(area);
            if acceso_o_spento(ui, segue, "Segue il gioco", nome, true, &mut mia.segue) {
                self.config.imposta_reazione(mia.clone());
            }
            if *luce == Luce::Hue {
                let carattere = TextStyle::Small.resolve(ui.style());
                ui.painter().text(lampeggia.center(), Align2::CENTER_CENTER, "sempre fissa", carattere, TENUE);
            } else {
                let mut si = mia.segue && mia.lampeggia;
                if acceso_o_spento(ui, lampeggia, "Lampeggia", nome, mia.segue, &mut si) {
                    mia.lampeggia = si;
                    self.config.imposta_reazione(mia);
                }
            }
            if r.clicked() {
                self.fai(match luce {
                    Luce::Joystick(pid) => Azione::Apri(*pid),
                    Luce::Strip => Azione::Luci(AltraLuce::Strip),
                    Luce::Hue => Azione::Luci(AltraLuce::Hue),
                    Luce::Pc(_) => Azione::Luci(AltraLuce::OpenRgb),
                });
            }
        });
    }

    /// Dentro una situazione: chi non fa come le altre.
    pub(super) fn per_luce(&mut self, ui: &mut Ui, v: &Vista, quando: Condizione, colore: Colore) {
        let c = &mut self.config;
        let luci = luci(c, v);
        let diverse = luci.iter().filter(|l| eccezioni(c, &l.0).contains(&quando)).count();
        // Con una luce sola non c'è niente da distinguere.
        if luci.len() < 2 && diverse == 0 {
            return;
        }
        let titolo = if diverse > 0 { format!("Colori diversi per luce ({diverse})") } else { "Colori diversi per luce".into() };
        pieghevole(ui, &mut self.diversi, &titolo, |ui| {
            for (luce, nome) in &luci {
                ui.push_id(luce, |ui| {
                    ui.add_space(4.0);
                    ui.label(nome);
                    let mut mia = c.reazione(luce);
                    if !mia.segue {
                        ui.label(tenue("Non segue il gioco."));
                        return;
                    }
                    let prima = mia.eccezione(quando);
                    let suo = match prima {
                        Some(Eccezione::Colore(c)) => c,
                        _ => colore,
                    };
                    let mut scelta = prima;
                    let voci = [(None, "Come le altre"), (Some(Eccezione::Colore(suo)), "Un colore suo"), (Some(Eccezione::Ignora), "Non reagisce")];
                    segmenti(ui, &mut scelta, &voci);
                    if let Some(Eccezione::Colore(c)) = &mut scelta {
                        scegli_colore(ui, "suo", c);
                    }
                    if scelta != prima {
                        mia.imposta(quando, scelta);
                        c.imposta_reazione(mia);
                    }
                });
            }
        });
    }
}

/// Un interruttore in un punto preciso, che non sposta il resto.
fn acceso_o_spento(ui: &mut Ui, dove: Rect, cosa: &str, di: &str, attivo: bool, si: &mut bool) -> bool {
    let mut figlio = ui.new_child(UiBuilder::new().id_salt(cosa).max_rect(dove));
    if !attivo {
        figlio.disable();
    }
    let r = interruttore(&mut figlio, si);
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, attivo, *si, format!("{cosa}: {di}")));
    r.changed()
}

/// Il disegno di una luce o, per quelle che non ne hanno uno, un'icona.
fn disegno_di(v: &Vista, luce: &Luce) -> Result<Disegno, &'static str> {
    match luce {
        Luce::Joystick(pid) => v.joystick.iter().find(|j| j.pid == *pid).map(disegno).ok_or(segni::JOYSTICK),
        Luce::Strip => Ok(Disegno::Strip),
        Luce::Hue => Err(segni::LAMP),
        Luce::Pc(nome) => Err(match v.openrgb.periferiche.iter().find(|p| p.nome == *nome).map_or(-1, |p| p.tipo) {
            0 => segni::CIRCUITRY,
            1 => segni::MEMORY,
            2 => segni::GRAPHICS_CARD,
            3 => segni::FAN,
            5 | 18 => segni::KEYBOARD,
            6 => segni::MOUSE,
            8 | 9 => segni::HEADPHONES,
            _ => segni::LIGHTBULB,
        }),
    }
}
