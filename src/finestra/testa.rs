//! La plancia: la barra delle pagine a sinistra e, in alto, i dispositivi con le luci che hanno adesso.
use super::{AltraLuce, Finestra, Pagina, pezzi::*, stato::*};
use crate::{
    Joystick,
    aggiornamento::{AUTORE, Fase, PAGINA, VERSIONE},
    disegni::{Disegno, dispositivo},
    stile::*,
};
use eframe::egui::{
    self, Align, Align2, Button, Color32, CursorIcon, FontFamily, FontId, Layout, Rect, Sense, TextStyle, Ui, UiBuilder, Vec2, pos2, vec2,
};
use egui_phosphor::regular as segni;

/// Un dispositivo da mostrare in alto. Senza joystick è la strip.
struct Esposto<'a> {
    joystick: Option<&'a Joystick>,
    disegno: Disegno,
    nome: String,
    luce: Option<Color32>,
    usato: bool,
}

impl Finestra {
    pub(super) fn lato(&mut self, ui: &mut Ui, v: &Vista) {
        ui.vertical_centered(|ui| ui.label(titolo("StickPulse", 22.0)));
        ui.add_space(12.0);
        let voci = [
            (Pagina::Inizio, segni::HOUSE, "Inizio"),
            (Pagina::Colori, segni::PALETTE, "Colori"),
            (Pagina::Dispositivi, segni::JOYSTICK, "Dispositivi"),
            (Pagina::Striscia, segni::LIGHTBULB, "Altre luci"),
            (Pagina::Navi, segni::ROCKET, "Navi"),
            (Pagina::Dati, segni::GAUGE, "Dati"),
            (Pagina::Impostazioni, segni::GEAR_SIX, "Impostazioni"),
        ];
        ui.spacing_mut().item_spacing.y = 4.0;
        for (pagina, segno, nome) in voci {
            let (area, r) = ui.allocate_exact_size(vec2(ui.available_width(), 58.0), Sense::click());
            let questa = self.pagina == pagina;
            if questa || r.hovered() {
                ui.painter().rect_filled(area, 10.0, if questa { SOPRA } else { SCHEDA });
            }
            fuoco(ui, &r, area, 10.0);
            let colore = if questa { TESTO } else { TENUE };
            let p = ui.painter();
            p.text(area.center() - vec2(0.0, 10.0), Align2::CENTER_CENTER, segno, FontId::proportional(23.0), colore);
            p.text(area.center() + vec2(0.0, 15.0), Align2::CENTER_CENTER, nome, FontId::new(13.5, FontFamily::Name("medio".into())), colore);
            if pagina == Pagina::Inizio && !questa && !problemi(&self.config, v).is_empty() {
                p.circle_filled(area.center() + vec2(15.0, -19.0), 4.0, GIALLO);
            }
            r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, questa, nome));
            if r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                self.pagina = pagina;
            }
        }
        ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.spacing_mut().button_padding.x = 6.0;
            let largo = vec2(ui.available_width(), 34.0);
            let chiaro = |testo| Button::new(egui::RichText::new(testo).color(LATO)).fill(TESTO).min_size(largo);
            match &v.aggiornamento {
                Fase::Pronto(n) => {
                    if ui.add(chiaro("Riavvia")).on_hover_text(format!("Riavvia StickPulse per passare alla {n}")).clicked() {
                        self.riavvia(ui);
                    }
                    ui.label(tenue(format!("{n} pronta")));
                }
                Fase::Disponibile(n) => {
                    if ui.add(chiaro("Scarica")).on_hover_text(format!("Scarica la versione {n}")).clicked() {
                        self.condiviso.lock().unwrap().cerca_aggiornamento = true;
                    }
                    ui.label(tenue(format!("{n} uscita")));
                }
                Fase::Scarico(n) => {
                    ui.label(tenue(format!("Scarico {n}…")));
                }
                _ => {
                    ui.hyperlink_to(tenue(format!("di {AUTORE}")), PAGINA);
                    ui.label(tenue(VERSIONE));
                }
            }
        });
    }

    pub(super) fn riavvia(&self, ui: &Ui) {
        self.condiviso.lock().unwrap().riavvia = true;
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
    }

    fn esposti<'a>(&self, v: &'a Vista) -> Vec<Esposto<'a>> {
        let mut e: Vec<_> = v
            .joystick
            .iter()
            .map(|j| Esposto {
                joystick: Some(j),
                disegno: disegno(j),
                nome: nome_umano(j.tipo, &j.nome),
                luce: luce(&self.config, v, j),
                usato: usa(&self.config, j),
            })
            .collect();
        let pannello = |e: &Esposto| e.joystick.is_some_and(|j| j.tipo.a_tasti());
        e.sort_by_key(|e| !e.usato);
        if self.config.striscia.attiva {
            let posto = e.iter().position(|e| !e.usato || pannello(e)).unwrap_or(e.len());
            e.insert(posto, Esposto { joystick: None, disegno: Disegno::Strip, nome: "Strip LED".into(), luce: luce_strip(&self.config, v), usato: true });
        }
        e
    }

    /// Che cosa sta succedendo e, accanto, i dispositivi. In Inizio stanno sotto, in grande.
    pub(super) fn testa(&mut self, ui: &mut Ui, v: &Vista) {
        let area = colonna(ui.available_rect_before_wrap());
        let riga = Rect::from_min_size(area.min, vec2(area.width(), 84.0));
        ui.allocate_rect(Rect::from_min_size(ui.max_rect().min, vec2(ui.available_width(), 84.0)), Sense::hover());

        let dove = Rect::from_min_size(pos2(riga.right() - 112.0, riga.center().y - 19.0), vec2(112.0, 38.0));
        let testo = if v.pausa { format!("{}  Riprendi", segni::PLAY) } else { format!("{}  Pausa", segni::PAUSE) };
        let spiega = "Rimette i colori del profilo e lascia liberi i dispositivi. Usala prima di aprire il loro configuratore";
        let bottone = if v.pausa { Button::new(egui::RichText::new(testo).color(LATO)).fill(TESTO) } else { Button::new(testo) };
        if ui.put(dove, bottone).on_hover_text(spiega).clicked() {
            self.condiviso.lock().unwrap().pausa = !v.pausa;
        }

        let esposti = self.esposti(v);
        let mut destra = dove.left() - 24.0;
        if self.pagina != Pagina::Inizio {
            const LATO_PICCOLO: f32 = 76.0;
            let spazio = ((destra - riga.left() - 300.0) / LATO_PICCOLO).floor().clamp(0.0, 5.0) as usize;
            // Se non ci stanno tutti, l'ultimo posto dice quanti altri ce ne sono.
            let visti = if esposti.len() > spazio { spazio.saturating_sub(1) } else { esposti.len() };
            if esposti.len() > visti && spazio > 0 {
                destra -= 40.0;
                let c = pos2(destra + 20.0, riga.center().y);
                ui.painter().text(c, Align2::CENTER_CENTER, format!("+{}", esposti.len() - visti), TextStyle::Button.resolve(ui.style()), TENUE);
            }
            destra -= visti as f32 * LATO_PICCOLO;
            for (i, e) in esposti[..visti].iter().enumerate() {
                let q = Rect::from_min_size(pos2(destra + i as f32 * LATO_PICCOLO, riga.top()), vec2(LATO_PICCOLO, riga.height()));
                self.esponi(ui, q, 62.0, e, i);
            }
        }

        let largo = destra - riga.left() - 16.0;
        let (colore, sotto) = v.sottotitolo(&self.config, self.pagina);
        let grande = FontId::new(34.0, FontFamily::Name("titoli".into()));
        let p = ui.painter();
        testo_corto(p, pos2(riga.left(), riga.top() + 32.0), largo, &v.titolo(), grande, TESTO);
        let y = riga.top() + 64.0;
        p.circle_filled(pos2(riga.left() + 5.0, y), 4.0, colore);
        testo_corto(p, pos2(riga.left() + 16.0, y), largo - 16.0, &sotto, TextStyle::Small.resolve(ui.style()), TENUE);

        if self.pagina == Pagina::Inizio {
            self.palco(ui, area, &esposti);
        }
    }

    /// I dispositivi in grande, con il nome sotto.
    fn palco(&mut self, ui: &mut Ui, area: Rect, esposti: &[Esposto]) {
        let alto = (ui.ctx().content_rect().height() * 0.29).clamp(176.0, 250.0);
        let (_, intero) = ui.allocate_space(vec2(ui.available_width(), alto));
        let piano = Rect::from_x_y_ranges(area.x_range(), intero.y_range());
        if esposti.is_empty() {
            // Le sagome di quello che manca.
            let mut p = ui.painter().clone();
            p.set_opacity(0.45);
            for (i, d) in [Disegno::Virpil { destro: false }, Disegno::Pannello, Disegno::Virpil { destro: true }].into_iter().enumerate() {
                let c = piano.center() + vec2((i as f32 - 1.0) * 150.0, -12.0);
                dispositivo(&p, Rect::from_center_size(c, Vec2::splat(alto - 52.0)), d, GRIGIO, false);
            }
            let sotto = pos2(piano.center().x, piano.bottom() - 14.0);
            ui.painter().text(sotto, Align2::CENTER_CENTER, "Qui vedrai i tuoi dispositivi con le luci che hanno adesso", TextStyle::Small.resolve(ui.style()), TENUE);
            return;
        }
        let posti = ((piano.width() / 132.0).floor() as usize).min(7);
        let visti = if esposti.len() > posti { posti - 1 } else { esposti.len() };
        let quanti = visti + (esposti.len() > visti) as usize;
        let passo = (piano.width() / quanti as f32).min(196.0);
        let sinistra = piano.center().x - passo * quanti as f32 / 2.0;
        let posto = |i: usize| Rect::from_min_size(pos2(sinistra + i as f32 * passo, piano.top()), vec2(passo, alto - 4.0));
        for (i, e) in esposti[..visti].iter().enumerate() {
            let q = posto(i);
            self.esponi(ui, q, (alto - 72.0).min(passo - 8.0), e, i);
            // Il lato va a capo: così il nome ci sta intero.
            let (nome, lato) = match e.nome.rsplit_once(' ') {
                Some((n, l)) if l == "destro" || l == "sinistro" => (n, l),
                _ => (&e.nome[..], ""),
            };
            let (p, carattere) = (ui.painter(), TextStyle::Small.resolve(ui.style()));
            for (testo, y, colore) in [(nome, 32.0, if e.usato { TESTO } else { TENUE }), (lato, 14.0, TENUE)] {
                let largo = p.layout_no_wrap(testo.into(), carattere.clone(), TENUE).size().x.min(passo - 8.0);
                testo_corto(p, pos2(q.center().x - largo / 2.0, q.bottom() - y), passo - 8.0, testo, carattere.clone(), colore);
            }
        }
        if esposti.len() > visti {
            let (q, altri) = (posto(visti), esposti.len() - visti);
            let mut figlio = ui.new_child(UiBuilder::new().max_rect(Rect::from_center_size(q.center(), vec2(90.0, 38.0))));
            if figlio.button(format!("Altri {altri}")).clicked() {
                self.pagina = Pagina::Dispositivi;
            }
        }
    }

    /// Un dispositivo illuminato: premendolo si apre la sua pagina.
    fn esponi(&mut self, ui: &mut Ui, posto: Rect, grande: f32, e: &Esposto, i: usize) {
        let r = ui.interact(posto, ui.scope_id().with(("esposto", i)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        if r.hovered() {
            ui.painter().rect_filled(posto.shrink(2.0), 10.0, SCHEDA);
        }
        fuoco(ui, &r, posto.shrink(2.0), 10.0);
        let mut p = ui.painter().clone();
        if !e.usato {
            p.set_opacity(0.45);
        }
        // Più in alto quando sotto c'è il nome.
        let su = if posto.height() > 100.0 { 14.0 } else { 0.0 };
        let area = Rect::from_center_size(posto.center() - vec2(0.0, su), Vec2::splat(grande));
        dispositivo(&p, area, e.disegno, e.luce.unwrap_or(GRIGIO), e.luce.is_some_and(|c| c != schermo(crate::config::SPENTO)));
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &e.nome));
        if r.on_hover_text(&e.nome).clicked() {
            match e.joystick {
                Some(j) => self.fai(Azione::Apri(j.pid)),
                None => self.fai(Azione::Luci(AltraLuce::Strip)),
            }
        }
    }
}
