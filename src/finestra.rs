//! L'interfaccia: tutto quello che si cambia vale subito e si salva da solo.
//! Qui c'è lo scheletro; ogni pagina ha il suo file.
mod aggiungi;
mod colori;
mod dati;
mod dispositivi;
mod hue;
mod impostazioni;
mod inizio;
mod luci;
mod navi;
mod openrgb;
mod personali;
mod pezzi;
#[cfg(test)]
mod prove;
mod stato;
mod striscia;
mod tasti;
mod testa;

#[cfg(debug_assertions)]
pub use aggiungi::Per;

use crate::{
    Condiviso, Gioco, Joystick,
    aggiornamento::VERSIONE,
    area, arresto,
    avvio::AVVIO,
    config::{Condizione, Config, Led, Regola},
    stile::{self, *},
};
use aggiungi::Aggiunta;
use eframe::egui::{
    self, Align, Align2, Area, Button, CentralPanel, Color32, CornerRadius, Frame, Id, Layout, Margin, Order, Panel, Sense, Ui, UiBuilder, ViewportBuilder, vec2,
};
use egui_phosphor::regular as segni;
use stato::Vista;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

const DURATA_PROVA: Duration = Duration::from_secs(3);
/// Quanto resta il messaggio con cui si torna indietro.
const RIPENSARCI: Duration = Duration::from_secs(10);

#[derive(PartialEq, Clone, Copy, Debug)]
pub enum Pagina {
    Inizio,
    Colori,
    Dispositivi,
    Striscia,
    Navi,
    Dati,
    Impostazioni,
}

/// Le schede della pagina Altre luci.
#[derive(PartialEq, Clone, Copy, Debug)]
pub enum AltraLuce {
    Strip,
    OpenRgb,
    Hue,
}

/// L'ultima cosa tolta, finché si può rimettere.
struct Annulla {
    testo: String,
    prima: Config,
    /// Le impostazioni subito dopo: se cambia altro non si torna più indietro.
    dopo: Option<Config>,
    scade: Instant,
}

pub struct Finestra {
    condiviso: Condiviso,
    config: Config,
    pub avviso: Option<(Color32, String)>,
    annulla: Option<Annulla>,
    pub pagina: Pagina,
    pub altra_luce: AltraLuce,
    exe: PathBuf,
    con_windows: bool,
    /// In Colori: falso = le situazioni, vero = le luci.
    pub per_luci: bool,
    /// Aperti i colori diversi per luce: restano aperti passando da una situazione all'altra.
    pub diversi: bool,
    /// La regola aperta nell'editor, None = il colore standard.
    pub scelta: Option<Condizione>,
    /// Quello scelto da un'altra pagina va fatto vedere, anche se è più in basso.
    pub in_vista: bool,
    /// Il dispositivo aperto (PID).
    pub aperto: Option<u16>,
    /// A che punto è la ricerca guidata dei LED.
    pub ricerca: Option<usize>,
    /// Il tasto di pannello aperto (PID e LED) e la sua situazione aperta.
    pub tasto: Option<(u16, Led)>,
    pub situazione: Option<Condizione>,
    /// La casa di cui si sta scegliendo il colore, per sigla.
    pub casa: Option<&'static str>,
    /// Il numero di LED che si sta provando su un VKB.
    led_a_mano: u8,
    /// Il LED di cui si sta scegliendo il colore, None = tutti insieme.
    led_personale: Option<Led>,
    /// Il colore con cui si dipingono tastiera e PC.
    pennello: [u8; 3],
    /// La finestrella che aggiunge una situazione.
    aggiunta: Option<Aggiunta>,
    /// In pausa i dispositivi sono liberi e non si vedono più: si ricordano gli ultimi.
    ultimi: Vec<Joystick>,
    /// Nome e password del Wi-Fi mentre si scrivono: vanno alla scheda e non si salvano.
    rete: (String, String),
    /// Quando salvare: si aspetta un attimo, per non scrivere a ogni passo di un cursore.
    da_salvare: Option<Instant>,
    inizio: Instant,
}

impl Finestra {
    fn nuova(condiviso: Condiviso, config: Config, exe: PathBuf) -> Finestra {
        Finestra {
            condiviso,
            scelta: config.regole.iter().find(|r| r.attiva).map(|r| r.quando),
            config,
            avviso: None,
            annulla: None,
            pagina: Pagina::Inizio,
            altra_luce: AltraLuce::Strip,
            exe,
            con_windows: false,
            per_luci: false,
            diversi: false,
            in_vista: false,
            aperto: None,
            ricerca: None,
            tasto: None,
            situazione: None,
            casa: None,
            led_a_mano: 1,
            led_personale: None,
            pennello: [0, 0, 255],
            aggiunta: None,
            ultimi: vec![],
            rete: Default::default(),
            da_salvare: None,
            inizio: Instant::now(),
        }
    }
}

/// Dopo un aggiornamento dice che cosa è cambiato.
fn benvenuto(config: &mut Config) -> Option<String> {
    let prima = std::mem::replace(&mut config.ultima_versione, VERSIONE.into());
    if prima.is_empty() || prima == VERSIONE {
        return None;
    }
    let rinominato = ["1.0.", "1.1."].iter().any(|v| prima.starts_with(v));
    let nome = if rinominato { ". Luci VIRPIL adesso si chiama StickPulse" } else { "" };
    Some(format!("Aggiornato alla versione {VERSIONE}{nome}"))
}

/// `prepara` serve all'anteprima, per aprire la finestra in un punto preciso.
pub fn apri(
    condiviso: Condiviso,
    mut config: Config,
    errore: Option<String>,
    exe: PathBuf,
    ridotto: bool,
    prepara: impl FnOnce(&mut Finestra) + 'static,
) -> eframe::Result {
    let opzioni = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size([1160.0, 800.0])
            .with_min_inner_size([900.0, 600.0])
            .with_active(!ridotto)
            .with_icon(stile::icona()),
        ..Default::default()
    };
    #[cfg(debug_assertions)]
    let opzioni = foto::fuori_dallo_schermo(opzioni);
    let prima = config.clone();
    let novita = benvenuto(&mut config);
    eframe::run_native(
        "StickPulse",
        opzioni,
        Box::new(move |cc| {
            stile::applica(&cc.egui_ctx);
            arresto::chiudi_anche_ridotta(cc);
            area::segui(cc, config.area_spiegata);
            area::accendi(config.resta_acceso);
            if ridotto && !area::parti_nascosta() {
                cc.egui_ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            }
            let mut f = Finestra::nuova(condiviso, config, exe);
            f.con_windows = AVVIO.attivo();
            f.avviso = errore.map(|e| (ROSSO, e)).or(novita.map(|n| (VERDE, n)));
            f.da_salvare = (f.config != prima).then(Instant::now);
            prepara(&mut f);
            Ok(Box::new(f))
        }),
    )
}

impl eframe::App for Finestra {
    /// Gira anche a finestra nascosta, quando `ui` è ferma.
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        area::nascondi_all_avvio();
        #[cfg(debug_assertions)]
        foto::scatta(ctx, self.inizio.elapsed());
        if area::spiegata() && !self.config.area_spiegata {
            self.config.area_spiegata = true;
            self.da_salvare = Some(Instant::now());
        }
        // Nascosta non si ridisegna più: quello che c'è da salvare si salva subito.
        let nascosta = ctx.input(|i| i.viewport().visible() == Some(false));
        if self.da_salvare.is_some_and(|t| nascosta || t <= Instant::now()) {
            self.salva();
        }
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let prima = self.config.clone();
        let mut vista = Vista::guarda(&self.condiviso);
        if vista.pausa {
            vista.joystick = self.ultimi.clone();
        } else {
            self.ultimi = vista.joystick.clone();
        }
        if vista.gioco == Gioco::Collegato {
            self.config.gioco_visto = true;
        }

        self.disegna(ui, &vista);

        if self.pagina != Pagina::Dispositivi {
            self.ricerca = None;
        }
        if self.config != prima {
            self.condiviso.lock().unwrap().config = self.config.clone();
            self.da_salvare = Some(Instant::now() + Duration::from_millis(500));
            area::accendi(self.config.resta_acceso);
        }
        // Mentre si gioca la finestra è in secondo piano: basta aggiornarla ogni tanto.
        let attesa = if ui.input(|i| i.focused) || vista.gioco == Gioco::Simulatore { 50 } else { 500 };
        ui.ctx().request_repaint_after(Duration::from_millis(attesa));
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        area::accendi(false);
        if self.da_salvare.is_some() {
            self.salva();
        }
    }
}

impl Finestra {
    fn disegna(&mut self, ui: &mut Ui, v: &Vista) {
        let lato = Frame::new().fill(LATO).inner_margin(Margin::symmetric(8, 16));
        Panel::left("lato").exact_size(108.0).resizable(false).show_separator_line(false).frame(lato).show(ui, |ui| self.lato(ui, v));
        // La plancia gira intorno alla pagina: di lato i comandi, in alto le luci.
        let testa = Frame::new().fill(LATO).inner_margin(Margin { left: 24, right: 12, top: 10, bottom: 10 });
        Panel::top("testa").resizable(false).show_separator_line(false).frame(testa).show(ui, |ui| self.testa(ui, v));
        CentralPanel::default().frame(Frame::new().fill(LATO)).show(ui, |ui| {
            let curva = CornerRadius { nw: 18, ..Default::default() };
            let dentro = Frame::new().fill(FONDO).corner_radius(curva).inner_margin(Margin { left: 24, right: 12, top: 20, bottom: 0 });
            dentro.show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                self.avvisi(ui);
                match self.pagina {
                    Pagina::Inizio => pezzi::pagina(ui, "inizio", |ui| self.inizio(ui, v)),
                    Pagina::Colori => self.colori(ui, v),
                    Pagina::Dispositivi => pezzi::pagina(ui, "dispositivi", |ui| self.dispositivi(ui, v)),
                    Pagina::Striscia => pezzi::pagina(ui, "altre-luci", |ui| self.altre_luci(ui, v)),
                    Pagina::Navi => pezzi::pagina(ui, "navi", |ui| self.navi(ui, v)),
                    Pagina::Dati => pezzi::pagina(ui, "dati", |ui| self.dati(ui, v)),
                    Pagina::Impostazioni => pezzi::pagina(ui, "impostazioni", |ui| self.impostazioni(ui, v)),
                }
            });
        });
        self.aggiungi(ui);
        self.ripensaci(ui);
    }

    fn salva(&mut self) {
        self.da_salvare = None;
        if let Err(e) = self.config.salva() {
            self.avviso = Some((ROSSO, format!("Impostazioni non salvate: {e}")));
        }
    }

    /// Una situazione come la si vedrebbe nel gioco, con le scelte di ogni luce.
    fn prova(&self, r: &Regola) {
        self.avvia_prova(r, false);
    }

    /// Le luci in sé, per sapere se funzionano: si accendono anche quelle che non seguono il gioco.
    fn prova_luci(&self, r: &Regola) {
        self.avvia_prova(r, true);
    }

    fn avvia_prova(&self, r: &Regola, grezza: bool) {
        let mut s = self.condiviso.lock().unwrap();
        (s.prova, s.prova_grezza) = (Some((r.clone(), Instant::now() + DURATA_PROVA)), grezza);
    }

    fn avvisi(&mut self, ui: &mut Ui) {
        let Some((colore, testo)) = &self.avviso else { return };
        let mut chiudi = false;
        let area = pezzi::colonna(ui.available_rect_before_wrap());
        ui.scope_builder(UiBuilder::new().max_rect(area), |ui| {
            Frame::new().fill(SCHEDA).corner_radius(12).inner_margin(Margin::symmetric(16, 8)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (area, _) = ui.allocate_exact_size(vec2(10.0, 32.0), Sense::hover());
                    ui.painter().circle_filled(area.center(), 4.0, *colore);
                    let largo = ui.available_width() - 48.0;
                    ui.add_sized(vec2(largo, 20.0), |ui: &mut Ui| {
                        ui.with_layout(Layout::top_down(Align::LEFT), |ui| ui.label(testo)).response
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        chiudi = ui.button(segni::X).on_hover_text("Chiudi").clicked();
                    });
                });
            });
        });
        ui.add_space(8.0);
        if chiudi {
            self.avviso = None;
        }
    }

    /// Da chiamare prima di togliere qualcosa: per qualche secondo si può tornare indietro.
    pub fn ricorda(&mut self, testo: String) {
        self.annulla = Some(Annulla { testo, prima: self.config.clone(), dopo: None, scade: Instant::now() + RIPENSARCI });
    }

    fn ripensaci(&mut self, ui: &mut Ui) {
        let Some(mut a) = self.annulla.take() else { return };
        let dopo = a.dopo.get_or_insert_with(|| self.config.clone());
        if *dopo != self.config || a.scade < Instant::now() {
            return;
        }
        let mut annulla = false;
        Area::new(Id::unique("annulla")).order(Order::Foreground).anchor(Align2::CENTER_BOTTOM, vec2(54.0, -20.0)).show(ui.ctx(), |ui| {
            Frame::new().fill(TESTO).corner_radius(12).inner_margin(Margin::symmetric(16, 8)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(&a.testo).color(LATO));
                    ui.add_space(12.0);
                    annulla = ui.add(Button::new("Annulla").fill(SCHEDA)).clicked();
                });
            });
        });
        if annulla {
            self.config = a.prima;
        } else {
            self.annulla = Some(a);
        }
    }
}

/// Per l'anteprima: con STICKPULSE_FOTO=file.png la finestra si apre fuori dallo schermo, si fotografa e si chiude.
#[cfg(debug_assertions)]
mod foto {
    use super::*;

    fn file() -> Option<std::ffi::OsString> {
        std::env::var_os("STICKPULSE_FOTO")
    }

    pub fn fuori_dallo_schermo(mut o: eframe::NativeOptions) -> eframe::NativeOptions {
        if file().is_some() {
            let alta = std::env::var("STICKPULSE_ALTA").ok().and_then(|a| a.parse().ok()).unwrap_or(800.0);
            o.viewport = o.viewport.with_position([-9000.0, 0.0]).with_active(false).with_taskbar(false).with_inner_size([1160.0, alta]);
        }
        o
    }

    pub fn scatta(ctx: &egui::Context, da: Duration) {
        let Some(file) = file() else { return };
        ctx.request_repaint_after(Duration::from_millis(100));
        if da < Duration::from_secs(1) {
            return;
        }
        ctx.request_screenshot(move |f| {
            use eframe::icon_data::IconDataExt;
            let rgba = f.pixels().iter().flat_map(|c| c.to_array()).collect();
            let foto = egui::IconData { rgba, width: f.resolution()[0] as u32, height: f.resolution()[1] as u32 };
            std::fs::write(file, foto.to_png_bytes().expect("png")).expect("foto");
            std::process::exit(0);
        });
    }
}

#[cfg(debug_assertions)]
impl Finestra {
    /// Per l'anteprima: come dopo aver premuto Pausa con i dispositivi già visti.
    pub fn metti_in_pausa(&mut self) {
        self.ultimi = Vista::guarda(&self.condiviso).joystick;
        let mut s = self.condiviso.lock().unwrap();
        s.pausa = true;
        s.joystick.clear();
    }
}
