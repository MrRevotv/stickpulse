//! Le situazioni che cambiano colore, in ordine di importanza, e i loro dettagli.
use super::{Finestra, aggiungi::Per, pezzi::*, stato::Vista};
use crate::{
    Tipo,
    config::{Colore, Condizione, Effetto, Regola, SPENTO, Vibrazione},
    led::colore_adesso,
    logitech::Logitech,
    stile::*,
};
use eframe::egui::{
    self, Align, Align2, Button, CursorIcon, FontId, Label, Layout, Rect, ScrollArea, Sense, Slider, Stroke, StrokeKind, TextStyle, Ui,
    UiBuilder, Vec2, pos2, vec2,
};
use egui_phosphor::regular as segni;

pub const RIGA: f32 = 52.0;
pub const TRA_RIGHE: f32 = 6.0;

fn riassunto(r: &Regola) -> String {
    let mut parti = vec![];
    if let Some(s) = r.quando.soglia() {
        let verso = if r.quando == Condizione::ForzaG { "sopra" } else { "sotto" };
        parti.push(format!("{verso} {:.0}{}", r.soglia, s.unita));
    }
    parti.push(r.effetto.nome().to_lowercase());
    if r.colori().len() > 2 {
        parti.push(format!("{} colori", r.colori().len()));
    }
    if r.vibrazione != Vibrazione::No {
        parti.push("vibra".into());
    }
    let testo = parti.join(", ");
    testo[..1].to_uppercase() + &testo[1..]
}

impl Finestra {
    pub(super) fn colori(&mut self, ui: &mut Ui, v: &Vista) {
        let area = colonna(ui.available_rect_before_wrap());
        ui.scope_builder(UiBuilder::new().max_rect(area), |ui| {
            segmenti(ui, &mut self.per_luci, &[(false, "Situazioni"), (true, "Luci")]);
        });
        ui.add_space(6.0);
        if self.per_luci {
            return pagina(ui, "luci", |ui| self.panoramica(ui, v));
        }
        let area = colonna(ui.available_rect_before_wrap());
        let editor = (area.width() * 0.4).clamp(330.0, 400.0);
        let sinistra = area.with_max_x(area.right() - editor - 20.0);
        let destra = area.with_min_x(area.right() - editor);
        ui.scope_builder(UiBuilder::new().max_rect(sinistra), |ui| self.elenco(ui, v));
        ui.scope_builder(UiBuilder::new().max_rect(destra.with_max_x(destra.right() + 12.0)), |ui| {
            ScrollArea::vertical().id_salt("editor").auto_shrink(false).show(ui, |ui| {
                ui.set_max_width(editor);
                scheda(ui, |ui| self.editor(ui, v));
            });
        });
    }

    fn elenco(&mut self, ui: &mut Ui, v: &Vista) {
        ui.allocate_ui_with_layout(vec2(ui.available_width(), 40.0), Layout::right_to_left(Align::Center), |ui| {
            if principale(ui, format!("{}  Aggiungi situazione", segni::PLUS)).clicked() {
                self.chiedi_situazione(Per::Joystick);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(Label::new(tenue("Vince quella più in alto. Trascina per cambiare l'ordine.")).wrap());
            });
        });
        ui.add_space(4.0);
        ScrollArea::vertical().id_salt("elenco").auto_shrink(false).show(ui, |ui| {
            ui.set_max_width(ui.available_width() - 10.0);
            self.righe(ui, v);
            ui.add_space(12.0);
        });
    }

    pub(super) fn righe(&mut self, ui: &mut Ui, v: &Vista) {
        ui.spacing_mut().item_spacing.y = TRA_RIGHE;
        let mut sposta = None;
        let attive: Vec<usize> = (0..self.config.regole.len()).filter(|i| self.config.regole[*i].attiva).collect();
        for i in attive {
            let Some(regola) = self.config.regole.get(i).cloned() else { break };
            let r = self.riga(ui, Some(&regola), v.attiva == Some(regola.quando));
            r.dnd_set_drag_payload(i);
            if let Some(da) = r.dnd_hover_payload::<usize>()
                && *da != i
            {
                let mezzo = TRA_RIGHE / 2.0;
                let y = if *da < i { r.rect.bottom() + mezzo } else { r.rect.top() - mezzo };
                ui.painter().hline(r.rect.x_range(), y, Stroke::new(2.0, TESTO));
            }
            if let Some(da) = r.dnd_release_payload::<usize>() {
                sposta = Some((*da, i));
            }
        }
        // In fondo, sempre: quello che si vede quando non succede niente.
        self.riga(ui, None, v.attiva.is_none() && v.collegato());
        if let Some((da, a)) = sposta {
            let r = self.config.regole.remove(da);
            self.config.regole.insert(a, r);
        }
    }

    /// Una riga dell'elenco. Senza regola è quella del colore standard.
    fn riga(&mut self, ui: &mut Ui, regola: Option<&Regola>, adesso: bool) -> egui::Response {
        let quando = regola.map(|r| r.quando);
        let (_, area) = ui.allocate_space(vec2(ui.available_width(), RIGA));
        let senso = if regola.is_some() { Sense::click_and_drag() } else { Sense::click() };
        let r = ui.interact(area, ui.scope_id().with(("riga", quando)), senso);
        if r.clicked() {
            self.scelta = quando;
        }
        if self.scelta == quando && std::mem::take(&mut self.in_vista) {
            ui.scroll_to_rect(area, None);
        }
        let nome = quando.map_or("Tutto il resto del tempo", |q| q.nome());
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, self.scelta == quando, nome));
        let scelta = self.scelta == quando;
        let sopra = ui.rect_contains_pointer(area);
        let p = ui.painter().clone();
        p.rect_filled(area, 10.0, if scelta || sopra || r.dragged() { SOPRA } else { SCHEDA });
        if scelta {
            p.rect_stroke(area, 10.0, Stroke::new(1.5, TENUE), StrokeKind::Inside);
        }
        fuoco(ui, &r, area, 10.0);
        let y = area.center().y;
        if regola.is_some() {
            let colore = if sopra { TESTO } else { GRIGIO };
            p.text(pos2(area.left() + 16.0, y), Align2::CENTER_CENTER, segni::DOTS_SIX_VERTICAL, FontId::proportional(18.0), colore);
        }
        let quadro = Rect::from_center_size(pos2(area.left() + 51.0, y), vec2(38.0, 26.0));
        let sotto = match regola {
            Some(g) => {
                campione_regola(&p, quadro, g);
                riassunto(g)
            }
            None => {
                campione(&p, quadro, self.config.standard.map_or(GRIGIO, schermo));
                if self.config.standard.is_none() { "I colori di ogni dispositivo" } else { "Colore scelto da te" }.into()
            }
        };
        let x = area.left() + 82.0;
        let largo = area.right() - x - if regola.is_some() { 80.0 } else { 12.0 };
        testo_corto(&p, pos2(x, y - 10.0), largo, nome, TextStyle::Button.resolve(ui.style()), TESTO);
        let sotto = if adesso { "Si vede adesso".into() } else { sotto };
        testo_corto(&p, pos2(x, y + 11.0), largo, &sotto, TextStyle::Small.resolve(ui.style()), if adesso { VERDE } else { TENUE });

        let Some(g) = regola else { return r };
        for (i, (segno, spiega)) in [(segni::X, "Togli"), (segni::PLAY, "Prova per 3 secondi")].into_iter().enumerate() {
            let dove = Rect::from_center_size(pos2(area.right() - 24.0 - 36.0 * i as f32, y), Vec2::splat(34.0));
            let b = ui.interact(dove, ui.scope_id().with((spiega, quando)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            if b.hovered() {
                p.rect_filled(dove, 8.0, LINEA);
            }
            fuoco(ui, &b, dove, 8.0);
            p.text(dove.center(), Align2::CENTER_CENTER, segno, FontId::proportional(17.0), if b.hovered() { TESTO } else { TENUE });
            b.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{spiega}: {nome}")));
            if b.on_hover_text(spiega).clicked() {
                if i == 0 { self.togli(g.quando) } else { self.prova(g) }
            }
        }
        r
    }

    /// La situazione esce dall'elenco ma tiene colore e soglia, per quando la si riaggiunge.
    fn togli(&mut self, quando: Condizione) {
        self.ricorda(format!("{} tolta", quando.nome()));
        self.config.regole.iter_mut().filter(|r| r.quando == quando).for_each(|r| r.attiva = false);
        if self.scelta == Some(quando) {
            self.scelta = self.config.regole.iter().find(|r| r.attiva).map(|r| r.quando);
        }
    }

    fn editor(&mut self, ui: &mut Ui, v: &Vista) {
        let Some(i) = self.config.regole.iter().position(|r| r.attiva && Some(r.quando) == self.scelta) else {
            return self.editor_standard(ui);
        };
        let r = &mut self.config.regole[i];
        ui.heading(r.quando.nome());
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
        campione(ui.painter(), area, schermo(colore_adesso(r, self.inizio.elapsed())));
        ui.add_space(4.0);
        ui.push_id(r.quando, |ui| aspetto(ui, r, None, v.joystick.iter().any(|j| j.tipo == Tipo::Ursa)));
        let copia = r.clone();
        self.per_luce(ui, v, copia.quando, copia.colore);
        ui.add_space(8.0);

        ui.horizontal(|ui| {
            let in_prova = v.in_prova.as_ref().is_some_and(|p| p.quando == copia.quando);
            let testo = if in_prova { "In prova…".into() } else { format!("{}  Prova", segni::PLAY) };
            if principale(ui, testo).on_hover_text("Per 3 secondi, su tutti i dispositivi").clicked() {
                self.prova(&copia);
            }
            // Lo stesso del trascinamento, per chi preferisce i pulsanti.
            let attiva = |j: &usize| self.config.regole[*j].attiva;
            let su = (0..i).rev().find(attiva);
            let giu = (i + 1..self.config.regole.len()).find(attiva);
            for (segno, dove, spiega) in [(segni::ARROW_UP, su, "Più importante"), (segni::ARROW_DOWN, giu, "Meno importante")] {
                let b = ui.add_enabled(dove.is_some(), Button::new(segno).min_size(vec2(36.0, 36.0)));
                if b.on_hover_text(spiega).clicked()
                    && let Some(j) = dove
                {
                    let r = self.config.regole.remove(i);
                    self.config.regole.insert(j, r);
                    break;
                }
            }
            if ui.add(Button::new("Togli").min_size(vec2(0.0, 36.0))).clicked() {
                self.togli(copia.quando);
            }
        });
    }

    fn editor_standard(&mut self, ui: &mut Ui) {
        ui.heading("Tutto il resto del tempo");
        ui.label("Il colore di joystick, tastiera, mouse e PC quando non succede niente, nei menu e a gioco chiuso.");
        ui.add_space(4.0);
        let mut profilo = self.config.standard.is_none();
        segmenti(ui, &mut profilo, &[(true, "Del dispositivo"), (false, "Scelto da te")]);
        ui.add_space(4.0);
        if profilo {
            self.config.standard = None;
            ui.label(tenue("I VIRPIL tornano ai colori del loro profilo, tastiera, mouse e PC a com'erano. I VKB usano quello scelto nella loro pagina."));
        } else {
            scegli_colore(ui, "standard", self.config.standard.get_or_insert(Colore(0, 0, 3)));
        }
        ui.add_space(4.0);
        ui.label(tenue("I colori scelti nella pagina di una luce vengono prima di questo. Strip, Hue, Ursa Minor e pannelli usano solo quelli."));
    }
}

/// Sui pannelli Logitech si sceglie solo tra i colori che ci sono.
pub fn tinta(ui: &mut Ui, id: &str, c: &mut Colore, l: Option<Logitech>) {
    match l {
        Some(l) => drop(ui.push_id(id, |ui| segmenti(ui, c, l.colori()))),
        None => scegli_colore(ui, id, c),
    }
}

fn cursore(ui: &mut Ui, s: Slider) {
    ui.spacing_mut().slider_width = ui.available_width() - 76.0;
    ui.add(s);
}

/// Colore, lampeggio e soglia di una regola. Il resto sta in "Altre opzioni".
pub fn aspetto(ui: &mut Ui, r: &mut Regola, l: Option<Logitech>, vibra: bool) {
    if let Some(s) = r.quando.soglia() {
        ui.label(if r.quando == Condizione::ForzaG { "Quando supera" } else { "Quando scende sotto" });
        cursore(ui, Slider::new(&mut r.soglia, 0.0..=s.massimo).max_decimals(0).suffix(s.unita));
        ui.add_space(4.0);
    }
    ui.label("Colore");
    tinta(ui, "primo", &mut r.colore, l);
    ui.add_space(4.0);
    ui.label("Lampeggio");
    segmenti(ui, &mut r.effetto, &[(Effetto::Fisso, "Fisso"), (Effetto::Lento, "Lento"), (Effetto::Veloce, "Veloce")]);
    if r.effetto != Effetto::Fisso {
        ui.add_space(4.0);
        let mut spento = r.alterna == SPENTO;
        ui.label("Si alterna con");
        if l.is_some() {
            tinta(ui, "secondo", &mut r.alterna, l);
        } else {
            let prima = spento;
            segmenti(ui, &mut spento, &[(true, "Spento"), (false, "Un altro colore")]);
            if spento != prima {
                // Un bianco sul bianco non lampeggerebbe.
                let altro = if r.colore == Colore(3, 3, 3) { Colore(0, 0, 3) } else { Colore(3, 3, 3) };
                r.alterna = if spento { SPENTO } else { altro };
            }
            if !spento {
                scegli_colore(ui, "secondo", &mut r.alterna);
            }
        }
        altri_colori(ui, r, l);
    }
    ui.add_space(4.0);
    altro(ui, "altre", "Altre opzioni", |ui| {
        ui.label("Quando è finita resta ancora");
        cursore(ui, con_virgola(Slider::new(&mut r.durata, 0.0..=10.0).step_by(0.1).suffix(" s")));
        if vibra {
            ui.add_space(4.0);
            ui.label("Vibrazione degli Ursa Minor");
            segmenti(ui, &mut r.vibrazione, &[(Vibrazione::No, "No"), (Vibrazione::Colpo, "Un colpo"), (Vibrazione::Impulsi, "Finché dura")]);
            if r.vibrazione != Vibrazione::No {
                cursore(ui, Slider::new(&mut r.forza, 10..=100).suffix("%"));
            }
            ui.label(tenue("La loro luce è solo bianca: del colore conta quanto è forte."));
        }
    });
}

/// Dal terzo colore in poi.
pub fn altri_colori(ui: &mut Ui, r: &mut Regola, l: Option<Logitech>) {
    let mut togli = None;
    for (i, c) in r.altri.iter_mut().enumerate() {
        ui.add_space(4.0);
        let nome = format!("Colore {}", i + 3);
        ui.horizontal(|ui| {
            ui.label(&nome);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let b = ui.add(Button::new(segni::X).min_size(vec2(34.0, 30.0)));
                b.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Togli: {nome}")));
                if b.on_hover_text("Togli questo colore").clicked() {
                    togli = Some(i);
                }
            });
        });
        tinta(ui, &nome, c, l);
    }
    if let Some(i) = togli {
        r.altri.remove(i);
    }
    // Dove c'è una luce sola, accesa o spenta, non c'è altro da aggiungere.
    if r.altri.len() + 2 < Regola::MASSIMO_COLORI && l.is_none_or(|l| l.colori().len() > 2) {
        ui.add_space(4.0);
        if ui.add(Button::new(format!("{}  Aggiungi un colore", segni::PLUS)).min_size(vec2(0.0, 36.0))).clicked() {
            r.altri.push(nuovo_colore(r, l));
        }
    }
}

/// Uno che nella situazione non c'è ancora, o almeno diverso da quelli che avrà accanto.
pub fn nuovo_colore(r: &Regola, l: Option<Logitech>) -> Colore {
    let pronti = match l {
        Some(l) => l.colori().iter().map(|c| c.0).filter(|c| *c != SPENTO).collect(),
        None => vec![Colore(3, 3, 3), Colore(0, 0, 3), Colore(3, 0, 0), Colore(0, 3, 0), Colore(3, 3, 0), Colore(2, 0, 3)],
    };
    let ci_sono = r.colori();
    let accanto = [ci_sono.first(), ci_sono.last()];
    let nuovo = pronti.iter().find(|c| !ci_sono.contains(c)).or_else(|| pronti.iter().find(|c| !accanto.contains(&Some(*c))));
    nuovo.copied().unwrap_or(SPENTO)
}

/// Il campione di una regola, da mettere in una riga.
pub fn quadretto(ui: &mut Ui, r: &Regola) {
    let (area, _) = ui.allocate_exact_size(vec2(38.0, 26.0), Sense::hover());
    campione_regola(ui.painter(), area, r);
}
