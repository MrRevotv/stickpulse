//! L'interfaccia: tutto quello che si cambia vale subito e si salva da solo.
use crate::{
    Condiviso, Gioco, Joystick,
    aggiornamento::{AUTORE, Fase, PAGINA, VERSIONE},
    avvio::AVVIO,
    config::{Colore, Condizione, Config, Effetto, Led, Regola, SPENTO, Scheda, Vibrazione, regole_di_partenza},
    led::colore_adesso,
    regole, sc,
    stile::{self, *},
};
use eframe::egui::{
    self, Align, Align2, Button, CentralPanel, Color32, CursorIcon, Frame, Grid, Layout, Margin, Panel, Rect, RichText,
    ScrollArea, Sense, Slider, Stroke, StrokeKind, TextStyle, Ui, Vec2, ViewportBuilder, pos2, vec2,
};
use egui_phosphor::regular as segni;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

const DURATA_PROVA: Duration = Duration::from_secs(3);

#[derive(PartialEq, Clone, Copy)]
enum Pagina {
    Colori,
    Joystick,
    Dati,
    Info,
}

/// Una fotografia di quello che stanno facendo gli altri thread, presa a ogni giro.
struct Vista {
    attiva: Option<Condizione>,
    in_prova: Option<Condizione>,
    colore: Option<Colore>,
    gioco: (Color32, String),
    simulatore: bool,
    joystick: Vec<Joystick>,
    errore_led: Option<String>,
    frame: Option<sc::TelemetryStreamResponse>,
    aggiornamento: Fase,
    pausa: bool,
}

struct Finestra {
    condiviso: Condiviso,
    config: Config,
    avviso: Option<(Color32, String)>,
    pagina: Pagina,
    exe: PathBuf,
    con_windows: bool,
    /// La regola aperta nell'editor, None = il colore standard.
    scelta: Option<Condizione>,
    /// A che punto è la ricerca guidata dei LED.
    ricerca: Option<usize>,
    /// Quando salvare: si aspetta un attimo, per non scrivere a ogni passo di un cursore.
    da_salvare: Option<Instant>,
    inizio: Instant,
}

pub fn apri(
    condiviso: Condiviso,
    mut config: Config,
    errore: Option<String>,
    exe: PathBuf,
    ridotto: bool,
) -> eframe::Result {
    let opzioni = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size([1120.0, 780.0])
            .with_min_inner_size([960.0, 600.0])
            .with_active(!ridotto)
            .with_icon(stile::icona()),
        ..Default::default()
    };
    let mut avviso = errore.map(|e| (ROSSO, e));
    let mut da_salvare = None;
    if config.ultima_versione != VERSIONE {
        if !config.ultima_versione.is_empty() && avviso.is_none() {
            let rinominato = ["1.0.", "1.1."].iter().any(|v| config.ultima_versione.starts_with(v));
            let nome = if rinominato { ". Luci VIRPIL adesso si chiama StickPulse" } else { "" };
            avviso = Some((VERDE, format!("Aggiornato alla versione {VERSIONE}{nome}")));
        }
        config.ultima_versione = VERSIONE.into();
        da_salvare = Some(Instant::now());
    }
    let scelta = config.regole.iter().find(|r| r.attiva).map(|r| r.quando);
    eframe::run_native(
        "StickPulse",
        opzioni,
        Box::new(move |cc| {
            stile::applica(&cc.egui_ctx);
            if ridotto {
                cc.egui_ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            }
            Ok(Box::new(Finestra {
                condiviso,
                config,
                avviso,
                pagina: Pagina::Colori,
                exe,
                con_windows: AVVIO.attivo(),
                scelta,
                ricerca: None,
                da_salvare,
                inizio: Instant::now(),
            }))
        }),
    )
}

impl eframe::App for Finestra {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let prima = self.config.clone();
        let vista = self.guarda();

        let lato = Frame::new().fill(LATO).inner_margin(Margin::symmetric(14, 18));
        Panel::left("lato").exact_size(206.0).resizable(false).show_separator_line(false).frame(lato).show(ui, |ui| {
            self.lato(ui, &vista);
        });
        let testa = Frame::new().fill(FONDO).inner_margin(Margin { left: 26, right: 26, top: 14, bottom: 6 });
        Panel::top("testa").resizable(false).show_separator_line(false).frame(testa).show(ui, |ui| self.testa(ui, &vista));
        let centro = Frame::new().fill(FONDO).inner_margin(Margin { left: 26, right: 26, top: 6, bottom: 20 });
        CentralPanel::default().frame(centro).show(ui, |ui| match self.pagina {
            Pagina::Colori => self.colori(ui, &vista),
            Pagina::Joystick => scorri(ui, |ui| self.joystick(ui, &vista)),
            Pagina::Dati => scorri(ui, |ui| self.dati(ui, &vista)),
            Pagina::Info => scorri(ui, |ui| self.info(ui, &vista)),
        });

        if self.pagina != Pagina::Joystick {
            self.ricerca = None;
        }
        if self.config != prima {
            self.condiviso.lock().unwrap().config = self.config.clone();
            self.da_salvare = Some(Instant::now() + Duration::from_millis(500));
        }
        if self.da_salvare.is_some_and(|t| t <= Instant::now()) {
            self.salva();
        }
        // Mentre si gioca la finestra è in secondo piano: basta aggiornarla ogni tanto.
        let attesa = if ui.input(|i| i.focused) || vista.simulatore { 50 } else { 500 };
        ui.ctx().request_repaint_after(Duration::from_millis(attesa));
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        if self.da_salvare.is_some() {
            self.salva();
        }
    }
}

fn scorri(ui: &mut Ui, dentro: impl FnOnce(&mut Ui)) {
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        // Il posto della barra di scorrimento.
        ui.set_max_width(ui.available_width() - 14.0);
        dentro(ui);
    });
}

/// Una riga con il testo a sinistra e un interruttore a destra.
fn opzione(ui: &mut Ui, acceso: &mut bool, nome: &str, spiega: &str) -> bool {
    let mut cambiato = false;
    ui.horizontal(|ui| {
        cambiato = interruttore(ui, acceso).changed();
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(nome);
            if !spiega.is_empty() {
                ui.label(tenue(spiega));
            }
        });
    });
    cambiato
}

fn pallino(ui: &mut Ui, colore: Color32, testo: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 7.0;
        let (area, _) = ui.allocate_exact_size(Vec2::splat(9.0), Sense::hover());
        ui.painter().circle_filled(area.center(), 4.0, colore);
        ui.label(tenue(testo));
    });
}

fn riassunto_regola(r: &Regola) -> String {
    let mut parti = vec![r.effetto.nome().to_string()];
    if let Some(s) = r.quando.soglia() {
        let verso = if r.quando == Condizione::ForzaG { "sopra" } else { "sotto" };
        parti.push(format!("{verso} {:.0}{}", r.soglia, s.unita));
    }
    if r.durata >= 0.05 {
        parti.push(format!("resta {} s", format!("{:.1}", r.durata).replace('.', ",")));
    }
    if r.vibrazione != Vibrazione::No {
        parti.push("vibra".into());
    }
    parti.join("  ·  ")
}

/// I colori pronti più tre comandi con i quattro livelli veri di ogni canale.
fn scegli_colore(ui: &mut Ui, id: &str, c: &mut Colore) {
    const PRONTI: [(u8, u8, u8); 16] = [
        (3, 0, 0), (3, 1, 0), (3, 2, 0), (3, 3, 0), (2, 3, 0), (0, 3, 0), (0, 3, 1), (0, 3, 3),
        (0, 1, 3), (0, 0, 3), (1, 0, 3), (2, 0, 3), (3, 0, 3), (3, 0, 1), (3, 3, 3), (0, 0, 0),
    ];
    ui.push_id(id, |ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(6.0);
        let lato = ((ui.available_width() - 7.0 * 6.0) / 8.0).min(40.0);
        for riga in PRONTI.chunks(8) {
            ui.horizontal(|ui| {
                for &(r, g, b) in riga {
                    let questo = Colore(r, g, b);
                    let (area, risposta) = ui.allocate_exact_size(vec2(lato, 28.0), Sense::click());
                    ui.painter().rect_filled(area, 7.0, schermo(questo));
                    let bordo = match (questo == *c, risposta.hovered()) {
                        (true, _) => Stroke::new(2.0, TESTO),
                        (_, true) => Stroke::new(1.0, TESTO),
                        _ => Stroke::new(1.0, Color32::from_white_alpha(40)),
                    };
                    ui.painter().rect_stroke(area, 7.0, bordo, StrokeKind::Outside);
                    if risposta.clicked() {
                        *c = questo;
                    }
                    if questo == SPENTO {
                        risposta.on_hover_text("Spento");
                    }
                }
            });
        }
        ui.add_space(2.0);
        for (nome, i) in [("Rosso", 0), ("Verde", 1), ("Blu", 2)] {
            ui.horizontal(|ui| {
                let (area, _) = ui.allocate_exact_size(vec2(44.0, 20.0), Sense::hover());
                let carattere = TextStyle::Small.resolve(ui.style());
                ui.painter().text(area.left_center(), Align2::LEFT_CENTER, nome, carattere, TENUE);
                let largo = (ui.available_width() - 3.0 * 4.0) / 4.0;
                ui.spacing_mut().item_spacing.x = 4.0;
                for livello in 0..4u8 {
                    let (area, risposta) = ui.allocate_exact_size(vec2(largo, 20.0), Sense::click());
                    let canale = match i {
                        0 => &mut c.0,
                        1 => &mut c.1,
                        _ => &mut c.2,
                    };
                    if risposta.clicked() {
                        *canale = livello;
                    }
                    let mut solo = [0; 3];
                    solo[i] = livello;
                    let pieno = livello <= *canale;
                    let colore = if pieno && livello > 0 { schermo(Colore(solo[0], solo[1], solo[2])) } else { LATO };
                    ui.painter().rect_filled(area, 5.0, colore);
                    let bordo = if risposta.hovered() || livello == *canale { TESTO } else { LINEA };
                    ui.painter().rect_stroke(area, 5.0, Stroke::new(1.0, bordo), StrokeKind::Inside);
                    risposta.on_hover_text(["spento", "30%", "60%", "100%"][livello as usize]);
                }
            });
        }
    });
}

impl Finestra {
    fn guarda(&self) -> Vista {
        let s = self.condiviso.lock().unwrap();
        let gioco = match &s.gioco {
            Gioco::Collegato if s.frame.as_ref().is_some_and(|f| !regole::in_gioco(f)) => (VERDE, "Star Citizen, nei menu".into()),
            Gioco::Collegato => (VERDE, "Star Citizen collegato".into()),
            Gioco::Simulatore => (GIALLO, "Simulatore collegato".into()),
            Gioco::Spento => (TENUE, "In attesa di Star Citizen".into()),
            Gioco::SenzaCartella => (ROSSO, "Cartella del gioco non trovata: indicala in Impostazioni".into()),
            Gioco::SenzaPassphrase => (ROSSO, "Attiva Game Telemetry nelle opzioni del gioco".into()),
            Gioco::PassphraseSbagliata => (ROSSO, "Il gioco rifiuta la passphrase, riprovo".into()),
            Gioco::Errore(e) => (ROSSO, e.clone()),
        };
        Vista {
            attiva: s.attiva,
            in_prova: s.prova.as_ref().map(|p| p.0.quando),
            colore: s.colore.filter(|_| !s.pausa),
            gioco,
            simulatore: matches!(s.gioco, Gioco::Simulatore),
            joystick: s.joystick.clone(),
            errore_led: s.errore_led.clone(),
            frame: s.frame.clone(),
            aggiornamento: s.aggiornamento.clone(),
            pausa: s.pausa,
        }
    }

    fn salva(&mut self) {
        self.da_salvare = None;
        if let Err(e) = self.config.salva() {
            self.avviso = Some((ROSSO, format!("Impostazioni non salvate: {e}")));
        }
    }

    fn lato(&mut self, ui: &mut Ui, v: &Vista) {
        ui.label(titolo("StickPulse", 28.0));
        ui.add_space(14.0);
        let voci = [
            (Pagina::Colori, segni::PALETTE, "Colori"),
            (Pagina::Joystick, segni::JOYSTICK, "Joystick"),
            (Pagina::Dati, segni::GAUGE, "Dati dal gioco"),
            (Pagina::Info, segni::GEAR_SIX, "Impostazioni"),
        ];
        ui.spacing_mut().item_spacing.y = 4.0;
        for (pagina, segno, nome) in voci {
            let (area, r) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
            let questa = self.pagina == pagina;
            if questa || r.hovered() {
                ui.painter().rect_filled(area, 9.0, if questa { SOPRA } else { SCHEDA });
            }
            let colore = if questa { TESTO } else { TENUE };
            let y = area.center().y;
            let carattere = TextStyle::Button.resolve(ui.style());
            ui.painter().text(pos2(area.left() + 22.0, y), Align2::CENTER_CENTER, segno, egui::FontId::proportional(20.0), colore);
            ui.painter().text(pos2(area.left() + 42.0, y), Align2::LEFT_CENTER, nome, carattere, colore);
            r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, questa, nome));
            if r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                self.pagina = pagina;
            }
        }

        ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.hyperlink_to(tenue(format!("sviluppato da {AUTORE}")), PAGINA);
            ui.label(tenue(format!("Versione {VERSIONE}")));
            ui.add_space(8.0);
            match &v.aggiornamento {
                Fase::Pronto(n) => {
                    if principale(ui, format!("{}  Riavvia", segni::ARROW_CLOCKWISE)).clicked() {
                        self.riavvia(ui);
                    }
                    ui.label(tenue(format!("La {n} è pronta")).color(VERDE));
                }
                Fase::Disponibile(n) => {
                    if principale(ui, format!("{}  Scarica la {n}", segni::DOWNLOAD_SIMPLE)).clicked() {
                        self.condiviso.lock().unwrap().cerca_aggiornamento = true;
                    }
                }
                Fase::Scarico(n) => {
                    ui.label(tenue(format!("Scarico la {n}…")));
                }
                _ => {}
            }
        });
    }

    fn riavvia(&self, ui: &Ui) {
        self.condiviso.lock().unwrap().riavvia = true;
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
    }

    /// I due joystick che si illuminano e che cosa sta succedendo.
    fn testa(&mut self, ui: &mut Ui, v: &Vista) {
        ui.horizontal(|ui| {
            let (area, _) = ui.allocate_exact_size(vec2(250.0, 158.0), Sense::hover());
            let p = ui.painter_at(area.expand(30.0));
            // Il colore del profilo VIRPIL non si può leggere: i joystick restano grigi.
            let (luce, acceso) = match v.colore {
                Some(c) => (schermo(c), c != SPENTO),
                None => (Color32::from_rgb(110, 116, 124), false),
            };
            let y = area.bottom() - 6.0;
            stile::joystick(&p, pos2(area.left() + 62.0, y), 1.08, -1.0, luce, acceso);
            stile::joystick(&p, pos2(area.right() - 62.0, y), 1.08, 1.0, luce, acceso);

            ui.add_space(18.0);
            ui.vertical(|ui| {
                ui.add_space(24.0);
                ui.spacing_mut().item_spacing.y = 5.0;
                let (sopra, sotto) = match (v.in_prova, v.attiva) {
                    _ if v.pausa => ("Joystick lasciati liberi", "In pausa"),
                    (Some(c), _) => ("Prova", c.nome()),
                    (_, Some(c)) => ("Adesso", c.nome()),
                    _ => ("Adesso", "Colore standard"),
                };
                ui.label(tenue(sopra));
                ui.label(titolo(sotto, 34.0));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 18.0;
                    pallino(ui, v.gioco.0, &v.gioco.1);
                    match (&v.errore_led, v.joystick.len()) {
                        (Some(e), _) => pallino(ui, ROSSO, e),
                        _ if v.pausa => {}
                        (_, 0) => pallino(ui, GIALLO, "Nessun joystick"),
                        (_, 1) => pallino(ui, VERDE, "1 joystick"),
                        (_, n) => pallino(ui, VERDE, &format!("{n} joystick")),
                    }
                });
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let testo = if v.pausa { format!("{}  Riprendi", segni::PLAY) } else { format!("{}  Pausa", segni::PAUSE) };
                let spiega = "Rimette i colori del profilo e lascia liberi i joystick: usala prima di aprire il configuratore VIRPIL";
                if ui.button(testo).on_hover_text(spiega).clicked() {
                    self.condiviso.lock().unwrap().pausa = !v.pausa;
                }
            });
        });
        let mut chiudi = false;
        if let Some((colore, testo)) = &self.avviso {
            ui.horizontal(|ui| {
                ui.colored_label(*colore, testo);
                chiudi = ui.small_button(segni::X).clicked();
            });
        }
        if chiudi {
            self.avviso = None;
        }
    }

    fn colori(&mut self, ui: &mut Ui, v: &Vista) {
        let spazio = ui.available_size();
        let editor = 332.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 22.0;
            ui.allocate_ui_with_layout(vec2(spazio.x - editor - 22.0, spazio.y), Layout::top_down(Align::LEFT), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                scorri(ui, |ui| self.elenco(ui, v));
            });
            ui.allocate_ui_with_layout(vec2(editor, spazio.y), Layout::top_down(Align::LEFT), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ScrollArea::vertical().id_salt("editor").auto_shrink(false).show(ui, |ui| {
                    scheda(ui, |ui| {
                        ui.set_width(ui.available_width());
                        self.editor(ui, v);
                    });
                });
            });
        });
    }

    fn elenco(&mut self, ui: &mut Ui, v: &Vista) {
        ui.heading("Quando cambiano colore");
        ui.label(tenue("Se succedono più cose insieme vince quella più in alto. Trascina le righe per cambiare l'ordine."));
        ui.add_space(2.0);
        ui.spacing_mut().item_spacing.y = 5.0;

        let mut sposta = None;
        let attive: Vec<usize> = (0..self.config.regole.len()).filter(|i| self.config.regole[*i].attiva).collect();
        for (posto, &i) in attive.iter().enumerate() {
            let quando = self.config.regole[i].quando;
            let r = self.riga(ui, Some(i), posto + 1, v.attiva == Some(quando));
            r.dnd_set_drag_payload(i);
            if let Some(da) = r.dnd_hover_payload::<usize>()
                && *da != i
            {
                let y = if *da < i { r.rect.bottom() + 2.5 } else { r.rect.top() - 2.5 };
                ui.painter().hline(r.rect.x_range(), y, Stroke::new(2.0, TESTO));
            }
            if let Some(da) = r.dnd_release_payload::<usize>() {
                sposta = Some((*da, i));
            }
        }
        // In fondo, sempre: quello che si vede quando non succede niente.
        self.riga(ui, None, attive.len() + 1, v.attiva.is_none() && v.gioco.0 == VERDE);
        if let Some((da, a)) = sposta {
            let r = self.config.regole.remove(da);
            self.config.regole.insert(a, r);
        }

        ui.add_space(14.0);
        ui.heading("Altre situazioni");
        ui.label(tenue("Spente: premi per aggiungerle."));
        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(7.0);
            for r in self.config.regole.iter_mut().filter(|r| !r.attiva) {
                if ui.button(format!("{}  {}", segni::PLUS, r.quando.nome())).clicked() {
                    r.attiva = true;
                    self.scelta = Some(r.quando);
                }
            }
        });
    }

    /// Una riga dell'elenco. Senza indice è quella del colore standard.
    fn riga(&mut self, ui: &mut Ui, indice: Option<usize>, posto: usize, adesso: bool) -> egui::Response {
        let regola = indice.map(|i| self.config.regole[i].clone());
        let quando = regola.as_ref().map(|r| r.quando);
        let (_, area) = ui.allocate_space(vec2(ui.available_width(), 50.0));
        let senso = if regola.is_some() { Sense::click_and_drag() } else { Sense::click() };
        let r = ui.interact(area, ui.scope_id().with(("riga", quando)), senso);
        if r.clicked() {
            self.scelta = quando;
        }
        let scelta = self.scelta == quando;
        let fondo = if scelta || r.dragged() { SOPRA } else if r.hovered() { Color32::from_rgb(36, 38, 42) } else { SCHEDA };
        let p = ui.painter().clone();
        p.rect_filled(area, 10.0, fondo);
        if scelta {
            p.rect_stroke(area, 10.0, Stroke::new(1.0, TENUE), StrokeKind::Inside);
        }
        let y = area.center().y;
        if regola.is_some() {
            p.text(pos2(area.left() + 16.0, y), Align2::CENTER_CENTER, segni::DOTS_SIX_VERTICAL, egui::FontId::proportional(18.0), if r.hovered() { TESTO } else { LINEA });
        }
        p.text(pos2(area.left() + 38.0, y), Align2::CENTER_CENTER, posto, TextStyle::Small.resolve(ui.style()), TENUE);
        let quadro = Rect::from_center_size(pos2(area.left() + 74.0, y), vec2(38.0, 26.0));
        let (nome, sotto) = match &regola {
            Some(g) => {
                let secondo = (g.effetto != Effetto::Fisso).then(|| schermo(g.alterna));
                campione(&p, quadro, schermo(g.colore), secondo);
                (g.quando.nome(), riassunto_regola(g))
            }
            None => {
                let colore = self.config.standard.map_or(Color32::from_rgb(110, 116, 124), schermo);
                campione(&p, quadro, colore, None);
                let sotto = if self.config.standard.is_none() { "Colori del profilo VIRPIL" } else { "Colore scelto da te" };
                ("Tutto il resto del tempo", sotto.to_string())
            }
        };
        let x = area.left() + 106.0;
        p.text(pos2(x, y - 9.0), Align2::LEFT_CENTER, nome, TextStyle::Button.resolve(ui.style()), if adesso { VERDE } else { TESTO });
        p.text(pos2(x, y + 10.0), Align2::LEFT_CENTER, sotto, TextStyle::Small.resolve(ui.style()), TENUE);

        if let (Some(i), Some(g)) = (indice, regola) {
            let dove = Rect::from_center_size(pos2(area.right() - 32.0, y), vec2(38.0, 22.0));
            // Un figlio a parte, così non sposta la riga dopo.
            let mut figlio = ui.new_child(egui::UiBuilder::new().id_salt(quando).max_rect(dove));
            interruttore(&mut figlio, &mut self.config.regole[i].attiva).on_hover_text("Spegni");
            let dove = Rect::from_center_size(pos2(area.right() - 76.0, y), Vec2::splat(32.0));
            let prova = ui.interact(dove, ui.scope_id().with(("prova", quando)), Sense::click());
            if prova.hovered() {
                p.rect_filled(dove, 8.0, LINEA);
            }
            let colore = if prova.hovered() { TESTO } else { TENUE };
            p.text(dove.center(), Align2::CENTER_CENTER, segni::PLAY, egui::FontId::proportional(17.0), colore);
            if prova.on_hover_text("Prova sui joystick per 3 secondi").clicked() {
                self.prova(&g);
            }
        }
        r
    }

    fn prova(&self, r: &Regola) {
        self.condiviso.lock().unwrap().prova = Some((r.clone(), Instant::now() + DURATA_PROVA));
    }

    fn editor(&mut self, ui: &mut Ui, v: &Vista) {
        let Some(i) = self.config.regole.iter().position(|r| Some(r.quando) == self.scelta) else {
            return self.editor_standard(ui);
        };
        let r = &mut self.config.regole[i];
        ui.heading(r.quando.nome());

        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
        campione(ui.painter(), area, schermo(colore_adesso(r, self.inizio.elapsed())), None);
        ui.add_space(4.0);

        if v.joystick.iter().any(|j| j.ursa) {
            ui.label("Vibrazione");
            segmenti(ui, &mut r.vibrazione, &[(Vibrazione::No, "No"), (Vibrazione::Colpo, "Un colpo"), (Vibrazione::Impulsi, "Finché dura")]);
            if r.vibrazione != Vibrazione::No {
                ui.spacing_mut().slider_width = ui.available_width() - 74.0;
                ui.add(Slider::new(&mut r.forza, 10..=100).suffix("%"));
            }
            ui.label(tenue("Sugli Ursa Minor la luce è solo bianca: del colore conta quanto è forte."));
            ui.add_space(8.0);
        }
        scegli_colore(ui, "primo", &mut r.colore);
        ui.add_space(8.0);
        segmenti(ui, &mut r.effetto, &[(Effetto::Fisso, "Fisso"), (Effetto::Lento, "Lento"), (Effetto::Veloce, "Veloce")]);
        if r.effetto != Effetto::Fisso {
            ui.add_space(4.0);
            ui.label("Lampeggia alternandosi con");
            scegli_colore(ui, "secondo", &mut r.alterna);
        }
        ui.add_space(8.0);
        ui.spacing_mut().slider_width = ui.available_width() - 74.0;
        if let Some(s) = r.quando.soglia() {
            ui.label(if r.quando == Condizione::ForzaG { "Quando supera" } else { "Quando scende sotto" });
            ui.add(Slider::new(&mut r.soglia, 0.0..=s.massimo).max_decimals(0).suffix(s.unita));
        }
        ui.label("Quando è finita resta ancora");
        ui.add(Slider::new(&mut r.durata, 0.0..=10.0).max_decimals(1).step_by(0.1).suffix(" s"));
        ui.add_space(8.0);

        let copia = r.clone();
        ui.horizontal(|ui| {
            let testo = if v.in_prova == Some(copia.quando) { "In prova…".into() } else { format!("{}  Prova sui joystick", segni::PLAY) };
            if principale(ui, testo).clicked() {
                self.prova(&copia);
            }
            if !copia.attiva {
                if ui.add(Button::new("Attiva").min_size(vec2(0.0, 36.0))).clicked() {
                    self.config.regole[i].attiva = true;
                }
            } else {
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
            }
        });
    }

    fn editor_standard(&mut self, ui: &mut Ui) {
        ui.heading("Tutto il resto del tempo");
        ui.label(tenue("Il colore che vedi quando non succede niente, nei menu e a gioco chiuso."));
        ui.add_space(6.0);
        let mut profilo = self.config.standard.is_none();
        segmenti(ui, &mut profilo, &[(true, "Profilo VIRPIL"), (false, "Scelto da te")]);
        ui.add_space(6.0);
        if profilo {
            self.config.standard = None;
            ui.label(tenue("Restano i colori che hai impostato nel configuratore VIRPIL."));
        } else {
            scegli_colore(ui, "standard", self.config.standard.get_or_insert(Colore(0, 0, 3)));
        }
    }

    fn joystick(&mut self, ui: &mut Ui, v: &Vista) {
        ui.spacing_mut().item_spacing.y = 12.0;
        scheda(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.heading("Joystick collegati");
            if v.joystick.is_empty() {
                ui.label(if v.pausa { "In pausa i joystick sono lasciati liberi." } else { "Nessuno. Collega un VIRPIL o un WINWING Ursa Minor: compare qui da solo." });
            }
            for j in &v.joystick {
                let mut usa = !self.config.esclusi.contains(&j.pid);
                if opzione(ui, &mut usa, &j.nome, &format!("{}  ·  PID {:04X}", if j.ursa { "Luce bianca e vibrazione" } else { "LED a colori" }, j.pid)) {
                    self.config.esclusi.retain(|p| *p != j.pid);
                    if !usa {
                        self.config.esclusi.push(j.pid);
                    }
                }
            }
        });

        if v.joystick.iter().any(|j| j.ursa) {
            scheda(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.heading("Ursa Minor");
                ui.label("Luce quando non succede niente");
                ui.add(Slider::new(&mut self.config.luce_ursa, 0..=100).suffix("%"));
                ui.label(tenue("La luce della base è solo bianca: nelle situazioni cambia intensità o lampeggia. La vibrazione si sceglie in Colori, situazione per situazione."));
                if principale(ui, format!("{}  Prova luce e vibrazione", segni::PLAY)).clicked() {
                    let mut r = regole_di_partenza().swap_remove(1);
                    (r.vibrazione, r.forza) = (Vibrazione::Impulsi, 60);
                    self.prova(&r);
                }
            });
        }

        // Riguarda solo i VIRPIL.
        if !v.joystick.is_empty() && v.joystick.iter().all(|j| j.ursa) {
            return;
        }
        scheda(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.heading("LED da colorare");
            self.guidata(ui, v);
            ui.add_space(4.0);
            let trova = self.condiviso.lock().unwrap().trova.map(|t| t.0);
            Grid::new("led").num_columns(2).spacing([18.0, 12.0]).show(ui, |ui| {
                for scheda in Scheda::TUTTE {
                    ui.label(tenue(scheda.nome()));
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::splat(5.0);
                        let tutti: Vec<u8> = (1..=scheda.quanti()).collect();
                        for fila in tutti.chunks(10) {
                            ui.horizontal(|ui| {
                                for &n in fila {
                                    let led: Led = (scheda, n);
                                    let scelto = self.config.led.contains(&led);
                                    let mut b = Button::new(if scelto { forte(n.to_string()).color(LATO) } else { RichText::new(n.to_string()) }).min_size(vec2(40.0, 30.0));
                                    if scelto {
                                        b = b.fill(TESTO);
                                    }
                                    if trova == Some(led) {
                                        b = b.stroke(Stroke::new(2.0, GIALLO));
                                    }
                                    let r = ui.add(b).on_hover_text("Clic: usalo o non usarlo. Clic destro: fallo lampeggiare");
                                    if r.clicked() {
                                        self.usa_led(led, !scelto);
                                    }
                                    if r.clicked() || r.secondary_clicked() {
                                        self.fai_lampeggiare(led);
                                    }
                                }
                            });
                        }
                    });
                    ui.end_row();
                }
            });
            ui.label(tenue("In chiaro quelli usati. Ogni clic fa anche lampeggiare il LED per 3 secondi, così vedi qual è."));
        });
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
    fn guidata(&mut self, ui: &mut Ui, v: &Vista) {
        // Prima le schede dove di solito sono i LED delle impugnature.
        let ordine = [Scheda::Add, Scheda::Extra, Scheda::OnBoard, Scheda::Slave];
        let tutti: Vec<Led> = ordine.iter().flat_map(|s| (1..=s.quanti()).map(move |n| (*s, n))).collect();
        let Some(i) = self.ricerca else {
            ui.label("Non sai quali sono? La ricerca li fa lampeggiare uno alla volta e tu dici se lo vedi.");
            let b = ui.add_enabled_ui(!v.joystick.is_empty(), |ui| principale(ui, format!("{}  Cerca i miei LED", segni::MAGNIFYING_GLASS)));
            if b.inner.clicked() {
                self.ricerca = Some(0);
            }
            return;
        };
        let led = tutti[i];
        self.fai_lampeggiare(led);
        let mut avanti = false;
        ui.horizontal(|ui| {
            ui.label(titolo(format!("{} {}", led.0.nome(), led.1), 22.0));
            ui.label(tenue(format!("{} di {}", i + 1, tutti.len())));
        });
        ui.label("Vedi un LED che lampeggia bianco e viola?");
        ui.horizontal(|ui| {
            for (testo, usa) in [("Sì, usalo", true), ("No", false)] {
                let r = if usa { principale(ui, testo) } else { ui.add(Button::new(testo).min_size(vec2(64.0, 36.0))) };
                if r.clicked() {
                    self.usa_led(led, usa);
                    avanti = true;
                }
            }
            if ui.add(Button::new("Ho finito").min_size(vec2(0.0, 36.0))).clicked() {
                self.ricerca = None;
            }
        });
        if avanti {
            self.ricerca = Some(i + 1).filter(|i| *i < tutti.len());
        }
        if self.ricerca.is_none() {
            self.condiviso.lock().unwrap().trova = None;
        }
    }

    fn dati(&mut self, ui: &mut Ui, v: &Vista) {
        ui.spacing_mut().item_spacing.y = 12.0;
        let Some(f) = &v.frame else {
            scheda(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.heading("Ancora nessun dato");
                ui.label("Quando entri in gioco qui vedi in diretta che cosa manda Star Citizen.");
                ui.label("Per provare subito, apri il simulatore.");
                self.bottone_simulatore(ui);
            });
            return;
        };
        scheda(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.heading("Sta succedendo");
            ui.horizontal_wrapped(|ui| {
                let vere: Vec<_> = self.config.regole.iter().filter(|r| regole::vera(r.quando, f, r.soglia)).collect();
                if vere.is_empty() {
                    ui.label(tenue("Niente di particolare"));
                }
                for r in vere {
                    let (colore, spiega) = if r.attiva { (VERDE, "Attiva") } else { (TENUE, "Spenta: non cambia colore") };
                    Frame::new().fill(SOPRA).corner_radius(8).inner_margin(Margin::symmetric(10, 5)).show(ui, |ui| {
                        ui.colored_label(colore, r.quando.nome()).on_hover_text(spiega);
                    });
                }
            });
        });
        let (misure, letture) = valori(f);
        scheda(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.heading("Livelli");
            Grid::new("livelli").num_columns(3).spacing([18.0, 10.0]).show(ui, |ui| {
                for (nome, quanto) in misure {
                    ui.label(nome);
                    let (area, _) = ui.allocate_exact_size(vec2(320.0, 10.0), Sense::hover());
                    ui.painter().rect_filled(area, 5.0, LATO);
                    if let Some(q) = quanto {
                        let colore = if q < 0.3 { ROSSO } else if q < 0.6 { GIALLO } else { VERDE };
                        let pieno = Rect::from_min_size(area.min, vec2(area.width() * q.clamp(0.0, 1.0), area.height()));
                        ui.painter().rect_filled(pieno, 5.0, colore);
                    }
                    ui.label(quanto.map_or("non disponibile".into(), |q| format!("{:.0}%", q * 100.0)));
                    ui.end_row();
                }
            });
        });
        scheda(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.heading("Stato della nave");
            Grid::new("letture").num_columns(2).spacing([28.0, 8.0]).show(ui, |ui| {
                for (nome, valore) in letture {
                    ui.label(tenue(nome));
                    ui.label(valore.unwrap_or_else(|| "non disponibile".into()));
                    ui.end_row();
                }
            });
        });
    }

    fn bottone_simulatore(&mut self, ui: &mut Ui) {
        if ui.button(format!("{}  Apri il simulatore", segni::GAME_CONTROLLER)).clicked() {
            let esito = std::env::current_exe().and_then(|e| std::process::Command::new(e).arg(crate::SIMULATORE).spawn());
            if let Err(e) = esito {
                self.avviso = Some((ROSSO, format!("Il simulatore non si apre: {e}")));
            }
        }
    }

    fn info(&mut self, ui: &mut Ui, v: &Vista) {
        ui.spacing_mut().item_spacing.y = 12.0;
        scheda(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.heading("Avvio");
            let spiega = "Parte ridotto a icona quando accendi il PC e aspetta il gioco";
            if opzione(ui, &mut self.con_windows, "Avvia con Windows", spiega) {
                if let Err(e) = AVVIO.imposta(self.con_windows, &self.exe) {
                    self.avviso = Some((ROSSO, format!("Avvio con Windows non cambiato: {e}")));
                }
                self.con_windows = AVVIO.attivo();
            }
        });
        scheda(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.heading("Aggiornamenti");
            opzione(
                ui,
                &mut self.config.aggiorna_da_solo,
                "Aggiorna da solo",
                "Scarica le versioni nuove da GitHub senza interromperti: partono al riavvio successivo",
            );
            ui.horizontal(|ui| {
                match &v.aggiornamento {
                    Fase::Pronto(_) => {
                        if ui.button(format!("{}  Riavvia adesso", segni::ARROW_CLOCKWISE)).clicked() {
                            self.riavvia(ui);
                        }
                    }
                    f => {
                        let fermo = !matches!(f, Fase::Cerco | Fase::Scarico(_));
                        let testo = if matches!(f, Fase::Disponibile(_)) { "Scarica e installa" } else { "Controlla adesso" };
                        if ui.add_enabled(fermo, Button::new(testo)).clicked() {
                            self.condiviso.lock().unwrap().cerca_aggiornamento = true;
                        }
                    }
                }
                let (colore, testo) = match &v.aggiornamento {
                    Fase::Fermo => (TENUE, format!("Hai la {VERSIONE}")),
                    Fase::Cerco => (TENUE, "Controllo…".into()),
                    Fase::Aggiornato => (VERDE, format!("Hai l'ultima versione, la {VERSIONE}")),
                    Fase::NessunaRelease => (TENUE, format!("Hai la {VERSIONE}. Su GitHub non c'è ancora nessuna versione")),
                    Fase::Disponibile(n) => (GIALLO, format!("È uscita la {n}")),
                    Fase::Scarico(n) => (TENUE, format!("Scarico la {n}…")),
                    Fase::Pronto(n) => (VERDE, format!("La {n} è installata, manca solo il riavvio")),
                    Fase::Errore(e) => (ROSSO, e.clone()),
                };
                ui.label(RichText::new(testo).color(colore));
            });
        });

        scheda(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.heading("Collegamento a Star Citizen");
            ui.label(tenue("Di solito non serve toccare niente: basta che nel gioco sia attiva Game Telemetry (Comms, FOIP, VR & Head Tracking)."));
            Grid::new("gioco").num_columns(2).spacing([18.0, 8.0]).show(ui, |ui| {
                ui.label("Cartella StarCitizen");
                let campo = egui::TextEdit::singleline(&mut self.config.cartella_gioco);
                ui.add(campo.hint_text("trovata da sola").desired_width(430.0).margin(Margin::symmetric(10, 7)));
                ui.end_row();
                ui.label("Indirizzo");
                let campo = egui::TextEdit::singleline(&mut self.config.indirizzo);
                ui.add(campo.desired_width(180.0).margin(Margin::symmetric(10, 7)));
                ui.end_row();
            });
        });

        scheda(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.heading("Prove e ripristino");
            ui.horizontal(|ui| {
                self.bottone_simulatore(ui);
                ui.menu_button(format!("{}  Regole di partenza", segni::ARROW_COUNTER_CLOCKWISE), |ui| {
                    ui.set_min_width(260.0);
                    ui.label("Si perdono colori, ordine e soglie che hai scelto.");
                    if ui.button("Sì, rimettile").clicked() {
                        self.config.regole = regole_di_partenza();
                        self.config.standard = None;
                        ui.close();
                    }
                });
            });
        });

        scheda(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.heading("Informazioni");
            ui.label(format!("StickPulse {VERSIONE}, sviluppato da {AUTORE}"));
            ui.horizontal(|ui| {
                ui.hyperlink_to(format!("{}  Progetto su GitHub", segni::GITHUB_LOGO), PAGINA);
                ui.add_space(10.0);
                ui.hyperlink_to(format!("{}  Segnala un problema", segni::WARNING), format!("{PAGINA}/issues"));
            });
            ui.label(tenue("Legge soltanto la telemetria del gioco, che resta su questo PC. In rete contatta solo GitHub, per gli aggiornamenti."));
            ui.label(tenue(
                "Progetto gratuito, indipendente e non ufficiale: non è approvato né supportato da Roberts Space Industries, Cloud Imperium Games, VIRPIL Controls o WINWING.",
            ));
        });
    }
}

type Valore<T> = (&'static str, Option<T>);

fn valori(f: &sc::TelemetryStreamResponse) -> (Vec<Valore<f32>>, Vec<Valore<String>>) {
    use sc::{QuantumTravelState as Q, VehicleComponentDeploymentState as D, VehicleMasterMode as M, vehicle_annunciator::AnnunciatorState as S};
    let n = regole::nave(f);
    let volo = n.and_then(|n| n.flight.as_ref());
    let strum = volo.and_then(|v| v.instruments.as_ref());
    let spie = n.and_then(|n| n.annunciators.as_ref());
    let vitali = f.actor.as_ref().and_then(|a| a.vitals.as_ref());
    let parte = |g: &sc::Gauge| (g.max > 0.0).then(|| g.current / g.max);
    let spia = |s: S| match s {
        S::Unspecified => "nessun dato",
        S::Nominal => "a posto",
        S::Off => "spenta",
        S::MinorFlashing | S::MinorOn => "avviso",
        S::MajorFlashing | S::MajorOn => "allarme",
    };
    let livelli = vec![
        ("Scudi", n.and_then(|n| n.shields.as_ref()).map(|s| s.level)),
        ("Scafo", n.and_then(|n| n.health)),
        ("Boost", strum.and_then(|s| s.boost.as_ref()).map(|b| b.reserves)),
        ("Idrogeno", n.and_then(regole::idrogeno)),
        ("Carburante quantum", n.and_then(regole::carburante_quantum)),
        ("Salute pilota", vitali.and_then(|v| v.health.as_ref()).and_then(parte)),
        ("Ossigeno", vitali.and_then(|v| v.oxygen.as_ref()).and_then(parte)),
    ];
    let modo = |m: &sc::VehicleMasterModeState| {
        let nome = match m.mode() {
            M::Unspecified => "nessun dato",
            M::Navigation => "NAV",
            M::Scm => "SCM",
            M::Stealth => "Stealth",
        };
        if m.spooled { nome.to_string() } else { format!("{nome}, in arrivo") }
    };
    let quantum = |q: &sc::VehicleQuantumTravel| match q.state() {
        Q::Unspecified => "nessun dato",
        Q::Off => "spento",
        Q::Idle => "pronto",
        Q::Aligning => "allineamento",
        Q::Traveling => "in viaggio",
        Q::Cooldown => "raffreddamento",
    };
    let carrello = |s: &sc::VehicleFlightState| match s.gear() {
        D::Unspecified => "nessun dato",
        D::Retracted => "chiuso",
        D::Deploying => "si apre",
        D::Deployed => "aperto",
        D::Retracting => "si chiude",
    };
    let letture = vec![
        ("Nave", n.map(|n| n.class_name.replace('_', " "))),
        ("Modalità", n.and_then(|n| n.master_mode.as_ref()).map(modo)),
        ("Quantum", n.and_then(|n| n.quantum_travel.as_ref()).map(|q| quantum(q).into())),
        ("Carica quantum", n.and_then(|n| n.quantum_travel.as_ref()).map(|q| format!("{:.0}%", q.spool_ratio * 100.0))),
        ("Allineamento quantum", n.and_then(|n| n.quantum_travel.as_ref()).map(|q| format!("{:.0}%", q.calibration_ratio * 100.0))),
        ("Carrello", volo.and_then(|v| v.state.as_ref()).map(|s| carrello(s).into())),
        ("Velocità", strum.map(|s| format!("{:.0} m/s", s.speed))),
        ("Forza G", strum.and_then(|s| s.g_meter.as_ref()).map(|g| format!("{:.1} G", g.current))),
        ("Spia missile", spie.map(|s| spia(s.misl()).into())),
        ("Spia colpito", spie.map(|s| spia(s.hit()).into())),
        ("Spia prossimità", spie.map(|s| spia(s.prox()).into())),
    ];
    (livelli, letture)
}

#[cfg(test)]
mod prove {
    use super::*;
    use crate::Stato;
    use egui::{Event, Modifiers, PointerButton, Pos2, RawInput};

    fn finestra() -> (egui::Context, Finestra) {
        let config = Config::default();
        let ctx = egui::Context::default();
        stile::applica(&ctx);
        let f = Finestra {
            condiviso: Stato::nuovo(config.clone()),
            config,
            avviso: None,
            pagina: Pagina::Colori,
            exe: PathBuf::new(),
            con_windows: false,
            scelta: None,
            ricerca: None,
            da_salvare: None,
            inizio: Instant::now(),
        };
        (ctx, f)
    }

    fn giro(ctx: &egui::Context, eventi: Vec<Event>, disegna: impl FnMut(&mut Ui)) {
        let schermo = Rect::from_min_size(Pos2::ZERO, vec2(700.0, 1600.0));
        let mut uscita = ctx.run_ui(RawInput { screen_rect: Some(schermo), events: eventi, ..Default::default() }, disegna);
        uscita.textures_delta.clear();
    }

    #[test]
    fn trascinare_una_riga_cambia_la_priorita() {
        let attive = |f: &Finestra| f.config.regole.iter().filter(|r| r.attiva).map(|r| r.quando).collect::<Vec<_>>();
        // Le righe sono alte 50 con 5 di spazio, sotto il titolo: si va dalla seconda alla quarta e ritorno.
        for (da, a) in [(1, 3), (3, 1), (0, 4)] {
            let (ctx, mut f) = finestra();
            let v = f.guarda();
            let mut atteso = attive(&f);
            let mossa = atteso.remove(da);
            atteso.insert(a, mossa);
            let prima = std::cell::Cell::new(0.0);
            let passo = |eventi| {
                giro(&ctx, eventi, |ui| {
                    ui.heading("Quando cambiano colore");
                    ui.label(tenue("Se succedono più cose insieme vince quella più in alto. Trascina le righe per cambiare l'ordine."));
                    prima.set(ui.cursor().top());
                });
            };
            // Misura l'altezza del titolo, poi usa l'elenco vero.
            passo(vec![]);
            passo(vec![]);
            let y = |riga: usize| pos2(300.0, prima.get() + 27.0 + 55.0 * riga as f32);
            let tasto = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
            for eventi in [
                vec![],
                vec![],
                vec![Event::PointerMoved(y(da))],
                vec![tasto(y(da), true)],
                vec![Event::PointerMoved(y(da) + vec2(0.0, 12.0))],
                vec![Event::PointerMoved(y(a))],
                vec![Event::PointerMoved(y(a))],
                vec![tasto(y(a), false)],
                vec![],
            ] {
                giro(&ctx, eventi, |ui| f.elenco(ui, &v));
            }
            assert_eq!(attive(&f), atteso, "da {da} a {a}");
        }
    }

    #[test]
    fn tutte_le_pagine_si_disegnano() {
        let (ctx, mut f) = finestra();
        let j = |ursa| Joystick { pid: 1, nome: "prova".into(), ursa };
        for (ricerca, joystick) in [(None, vec![]), (Some(0), vec![j(false)]), (None, vec![j(true)]), (None, vec![j(false), j(true)])] {
            f.condiviso.lock().unwrap().joystick = joystick;
            f.config.regole.iter_mut().step_by(2).for_each(|r| r.vibrazione = Vibrazione::Impulsi);
            for frame in [None, Some(Default::default())] {
                f.ricerca = ricerca;
                f.condiviso.lock().unwrap().frame = frame;
                let v = f.guarda();
                for scelta in f.config.regole.iter().map(|r| Some(r.quando)).chain([None]).collect::<Vec<_>>() {
                    f.scelta = scelta;
                    giro(&ctx, vec![], |ui| f.colori(ui, &v));
                }
                giro(&ctx, vec![], |ui| {
                    f.testa(ui, &v);
                    f.joystick(ui, &v);
                    f.dati(ui, &v);
                    f.info(ui, &v);
                });
            }
        }
    }
}
