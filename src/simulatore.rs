//! Un finto Star Citizen con i pulsanti, per provare StickPulse senza giocare.
//! Ascolta su una porta sua (config::SIMULATORE), così altri programmi che leggono il gioco non lo vedono.
//! È lo stesso exe, aperto con --simulatore.
use crate::{
    case::CASE,
    config::{self, Condizione, Condizione::*, SIMULATORE, Sistema},
    regole, sc,
    stile::{self, GIALLO, ROSSO, VERDE},
};
use eframe::egui::{
    self, Align, Button, CollapsingHeader, CornerRadius, Layout, Rect, RichText, ScrollArea, Sense,
    Slider, Stroke, Ui, ViewportBuilder, pos2, vec2,
};
use egui_phosphor::regular as icone;
use sc::{
    ActorLocomotionState as Movimento, ActorOperatorMode as Operatore, QuantumTravelState as Quantum,
    TelemetryStreamResponse as Frame, VehicleComponentDeploymentState as Carrello, VehicleMasterMode as Modo,
    game_event::GameEventType, game_telemetry_service_server as server, vehicle_annunciator::AnnunciatorState as Spia,
};
use std::{
    pin::Pin,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use tokio_stream::{Stream, StreamExt, wrappers::IntervalStream};
use tonic::{Request, Response, Status};

const PASSO: Duration = Duration::from_millis(50);
/// Un colpo si riconosce dal calo tra un frame e l'altro: arriva dopo qualche frame e dura questo tempo.
const COLPO: Duration = Duration::from_millis(300);

#[derive(Clone, Copy, PartialEq, Debug)]
enum Dove {
    Nave,
    Piedi,
    Torretta,
    Menu,
}

/// La situazione finta. Le percentuali vanno da 0 a 100.
#[derive(Clone)]
struct Scena {
    dove: Dove,
    scudi: f32,
    scafo: f32,
    boost: f32,
    idrogeno: f32,
    carburante_quantum: f32,
    forza_g: f32,
    salute: f32,
    ossigeno: f32,
    motori: bool,
    /// Gli altri sistemi della nave che sono spenti.
    spenti: Vec<Sistema>,
    missile: bool,
    prossimita: bool,
    avaria: bool,
    boost_acceso: bool,
    ricercato: bool,
    armistizio: bool,
    eva: bool,
    modo: Modo,
    quantum: Quantum,
    carrello: Carrello,
    operatore: Operatore,
    /// Quando arriva il colpo.
    colpo: Option<Instant>,
    /// Fino a quando si ripete l'evento di morte (il gioco lo ripete per qualche frame).
    morte: Option<Instant>,
}

impl Default for Scena {
    fn default() -> Self {
        Scena {
            dove: Dove::Nave,
            scudi: 100.0,
            scafo: 100.0,
            boost: 100.0,
            idrogeno: 100.0,
            carburante_quantum: 100.0,
            forza_g: 1.0,
            salute: 100.0,
            ossigeno: 100.0,
            motori: true,
            spenti: vec![Sistema::Luci],
            missile: false,
            prossimita: false,
            avaria: false,
            boost_acceso: false,
            ricercato: false,
            armistizio: false,
            eva: false,
            modo: Modo::Scm,
            quantum: Quantum::Idle,
            carrello: Carrello::Retracted,
            operatore: Operatore::Flight,
            colpo: None,
            morte: None,
        }
    }
}

impl Scena {
    fn acceso(&self, s: Sistema) -> bool {
        !self.spenti.contains(&s)
    }

    fn accendi(&mut self, s: Sistema, acceso: bool) {
        self.spenti.retain(|x| *x != s);
        if !acceso {
            self.spenti.push(s);
        }
    }

    /// Fa succedere una cosa, lasciando com'è tutto il resto.
    fn succede(&mut self, c: Condizione, ora: Instant) {
        // Quasi tutto succede ai comandi della nave.
        self.dove = match c {
            Torretta => Dove::Torretta,
            Eva => Dove::Piedi,
            Morto | SaluteBassa | OssigenoBasso | Ricercato | Armistizio if self.dove != Dove::Menu => self.dove,
            _ => Dove::Nave,
        };
        self.eva = c == Eva || self.eva && self.dove == Dove::Piedi;
        if matches!(c, Colpito | ScudiGiu | ScudiBassi | ScudiAccesi) {
            self.modo = Modo::Scm;
            self.accendi(Sistema::Scudi, true);
        }
        if matches!(c, BoostBasso | CarburanteBasso | CarburanteQuantumBasso) {
            self.motori = true;
        }
        match c.sistema() {
            Some((Sistema::Motori, acceso)) => self.motori = acceso,
            Some((s, acceso)) => self.accendi(s, acceso),
            None => {}
        }
        match c {
            Morto => {
                self.salute = 0.0;
                self.morte = Some(ora + PASSO * 3);
            }
            Missile => self.missile = true,
            Colpito => self.colpo = Some(ora + PASSO * 3),
            ScafoBasso => self.scafo = 5.0,
            ScudiGiu => self.scudi = 0.0,
            ScudiBassi => self.scudi = 5.0,
            Avaria => self.avaria = true,
            SaluteBassa => self.salute = 5.0,
            OssigenoBasso => self.ossigeno = 5.0,
            BoostBasso => self.boost = 5.0,
            CarburanteBasso => self.idrogeno = 5.0,
            CarburanteQuantumBasso => self.carburante_quantum = 5.0,
            ForzaG => self.forza_g = 25.0,
            Prossimita => self.prossimita = true,
            QuantumAllinea => self.quantum = Quantum::Aligning,
            QuantumViaggio => self.quantum = Quantum::Traveling,
            QuantumRaffredda => self.quantum = Quantum::Cooldown,
            CarrelloMuove => self.carrello = Carrello::Deploying,
            CarrelloGiu => self.carrello = Carrello::Deployed,
            CarrelloSu => self.carrello = Carrello::Retracted,
            BoostAcceso => self.boost_acceso = true,
            Ricercato => self.ricercato = true,
            ModoMissili => self.operatore = Operatore::Missile,
            ModoMining => self.operatore = Operatore::Mining,
            ModoSalvage => self.operatore = Operatore::Salvage,
            Stealth => self.modo = Modo::Stealth,
            Nav => self.modo = Modo::Navigation,
            Scm => self.modo = Modo::Scm,
            Armistizio => self.armistizio = true,
            _ => {}
        }
    }

    /// Quello che si legge nella nave: in NAV gli scudi li spegne il gioco.
    fn funziona(&self, s: Sistema) -> bool {
        match s {
            Sistema::Motori => self.motori,
            Sistema::Scudi if self.modo == Modo::Navigation => false,
            _ => self.acceso(s),
        }
    }

    /// Il frame che manderebbe il gioco. Come nel gioco, le parti che non c'entrano mancano.
    fn frame(&self, ora: Instant) -> Frame {
        let dura = |t: Option<Instant>| t.is_some_and(|t| t > ora);
        let stato = if self.dove == Dove::Menu { sc::GameState::FrontEnd } else { sc::GameState::InGame };
        let mut f = Frame {
            game: Some(sc::GameFrame { state: stato as i32, ..Default::default() }),
            ..Default::default()
        };
        if self.dove == Dove::Menu {
            return f;
        }
        if dura(self.morte) {
            let evento = sc::GameEvent { r#type: GameEventType::ActorDead as i32 };
            f.events = Some(sc::EventsFrame { events: vec![evento] });
        }
        let movimento = match self.dove {
            Dove::Piedi if self.eva => Movimento::Eva,
            Dove::Piedi => Movimento::OnFoot,
            _ => Movimento::Seated,
        };
        let livello = |v: f32| Some(sc::Gauge { current: v, max: 100.0 });
        f.actor = Some(sc::ActorFrame {
            vitals: Some(sc::ActorVitals {
                health: livello(self.salute),
                oxygen: livello(self.ossigeno),
                heart_rate: 70.0,
                ..Default::default()
            }),
            state: Some(sc::ActorState {
                locomotion: movimento as i32,
                operator_mode: (self.dove == Dove::Nave).then_some(self.operatore as i32),
                location: Some(sc::ActorLocation { armistice_zone: self.armistizio, ..Default::default() }),
                crime_stat: self.ricercato.into(),
                ..Default::default()
            }),
            environment: None,
        });
        f.turret = (self.dove == Dove::Torretta).then(Default::default);
        if self.dove != Dove::Nave {
            return f;
        }

        // Un colpo toglie un po' di scudi, o di scafo se gli scudi sono quasi finiti.
        let nav = self.modo == Modo::Navigation;
        let (mut scudi, mut scafo) = (if nav { 0.0 } else { self.scudi }, self.scafo);
        if self.colpo.is_some_and(|t| ora >= t && ora < t + COLPO) {
            let bersaglio = if scudi > 10.0 { &mut scudi } else { &mut scafo };
            *bersaglio = (*bersaglio - 10.0).max(0.0);
        }
        let spia = |accesa: bool| if accesa { Spia::MajorFlashing as i32 } else { Spia::Nominal as i32 };
        f.vehicle = Some(sc::VehicleFrame {
            state: Some(sc::VehicleState {
                name: "Simulatore".into(),
                class_name: "Simulatore".into(),
                r#type: sc::VehicleType::Spaceship as i32,
                lights_enabled: self.acceso(Sistema::Luci),
                health: Some(scafo / 100.0),
                shields: Some(sc::VehicleShields { level: scudi / 100.0, faces: vec![] }),
                power: Some(sc::VehiclePowerState {
                    powerplants: self.acceso(Sistema::Alimentazione),
                    engines: self.motori,
                    weapons: self.acceso(Sistema::Armi),
                    coolers: self.acceso(Sistema::Raffreddamento),
                    sensors: self.acceso(Sistema::Radar),
                    shield_generators: !nav && self.acceso(Sistema::Scudi),
                    ..Default::default()
                }),
                master_mode: Some(sc::VehicleMasterModeState { mode: self.modo as i32, spooled: true }),
                quantum_travel: Some(match self.quantum {
                    // Come il gioco: mentre si allinea lo stato resta "pronto" e salgono le percentuali.
                    Quantum::Aligning => sc::VehicleQuantumTravel {
                        state: Quantum::Idle as i32,
                        spool_ratio: 1.0,
                        calibration_ratio: 0.5,
                        ..Default::default()
                    },
                    q => sc::VehicleQuantumTravel { state: q as i32, ..Default::default() },
                }),
                annunciators: Some(sc::VehicleAnnunciator {
                    pwr: spia(self.avaria),
                    misl: spia(self.missile),
                    prox: spia(self.prossimita),
                    hit: spia(false),
                    ..Default::default()
                }),
                flight: Some(sc::VehicleFlight {
                    state: Some(sc::VehicleFlightState { gear: Some(self.carrello as i32), ..Default::default() }),
                    settings: None,
                    instruments: Some(sc::VehicleFlightInstruments {
                        speed: 200.0,
                        // Come il gioco: a motori spenti il carburante non arriva.
                        hydrogen_fuel: if self.motori { self.idrogeno / 100.0 } else { 0.0 },
                        quantum_fuel: self.motori.then_some(self.carburante_quantum / 100.0),
                        g_meter: Some(sc::Gauge { current: self.forza_g, max: self.forza_g }),
                        boost: Some(sc::VehicleThrusterBoost {
                            engaged: self.boost_acceso,
                            reserves: self.boost / 100.0,
                            ..Default::default()
                        }),
                        ..Default::default()
                    }),
                }),
                ..Default::default()
            }),
        });
        f
    }
}

/// Un combattimento con tutte le cose accese di partenza: secondi, che cosa si legge, che cosa cambia.
type Atto = (f32, &'static str, fn(&mut Scena, Instant));
const COPIONE: [Atto; 13] = [
    (2.0, "Volo tranquillo", |s, _| *s = Scena::default()),
    (2.0, "Il carrello rientra", |s, _| s.carrello = Carrello::Retracting),
    (3.0, "Volo tranquillo", |s, _| s.carrello = Carrello::Retracted),
    (1.0, "Primo colpo", |s, t| s.succede(Colpito, t)),
    (1.0, "Secondo colpo", |s, t| s.succede(Colpito, t)),
    (3.0, "Scudi bassi", |s, t| s.succede(ScudiBassi, t)),
    (3.0, "Missile in arrivo", |s, t| s.succede(Missile, t)),
    (3.0, "Missile evitato, scudi a zero", |s, _| (s.missile, s.scudi) = (false, 0.0)),
    (3.0, "Scafo danneggiato", |s, t| s.succede(ScafoBasso, t)),
    (3.0, "Fuga: allineamento quantum", |s, _| *s = Scena { quantum: Quantum::Aligning, ..Default::default() }),
    (4.0, "Viaggio quantum", |s, _| s.quantum = Quantum::Traveling),
    (4.0, "Morto", |s, t| (*s = Scena::default(), s.succede(Morto, t)).1),
    (0.0, "", |s, _| *s = Scena::default()),
];

/// I pulsanti della finestra. I sistemi della nave non ci sono: hanno i loro interruttori.
const GRUPPI: [(&str, &[Condizione]); 7] = [
    ("Pericoli", &[Missile, Colpito, Prossimita, Avaria]),
    ("Scudi e scafo", &[ScudiBassi, ScudiGiu, ScafoBasso]),
    ("Volo e carrello", &[CarrelloSu, CarrelloMuove, CarrelloGiu, BoostAcceso, BoostBasso, ForzaG]),
    ("Quantum", &[QuantumAllinea, QuantumViaggio, QuantumRaffredda]),
    ("Carburante", &[CarburanteBasso, CarburanteQuantumBasso]),
    ("Modalità", &[Scm, Nav, Stealth, ModoMissili, ModoMining, ModoSalvage, Torretta]),
    ("Personaggio", &[Morto, SaluteBassa, OssigenoBasso, Eva, Ricercato, Armistizio]),
];

/// Ogni sistema con la condizione che lo accende e quella che lo spegne.
const SISTEMI: [(Sistema, &str, Condizione, Condizione); 7] = [
    (Sistema::Alimentazione, "Alimentazione", AlimentazioneAccesa, AlimentazioneSpenta),
    (Sistema::Motori, "Motori", MotoriAccesi, MotoriSpenti),
    (Sistema::Scudi, "Scudi", ScudiAccesi, ScudiSpenti),
    (Sistema::Armi, "Armi", ArmiAccese, ArmiSpente),
    (Sistema::Radar, "Radar", RadarAcceso, RadarSpento),
    (Sistema::Raffreddamento, "Raffreddamento", RaffreddamentoAcceso, RaffreddamentoSpento),
    (Sistema::Luci, "Luci esterne", LuciAccese, LuciSpente),
];

#[derive(Default)]
struct Mondo {
    scena: Scena,
    /// La sigla della casa che ha fatto la nave, vuota = nessuna.
    casa: &'static str,
    /// Ultimo frame mandato a qualcuno.
    mandato: Option<Instant>,
    errore: Option<String>,
}

struct Servizio(Arc<Mutex<Mondo>>);

#[tonic::async_trait]
impl server::GameTelemetryService for Servizio {
    type TelemetryStreamStream = Pin<Box<dyn Stream<Item = Result<Frame, Status>> + Send>>;

    async fn telemetry_stream(
        &self,
        _: Request<sc::TelemetryStreamRequest>,
    ) -> Result<Response<Self::TelemetryStreamStream>, Status> {
        let mondo = self.0.clone();
        let mut sequence = 0;
        let flusso = IntervalStream::new(tokio::time::interval(PASSO)).map(move |_| {
            let mut m = mondo.lock().unwrap();
            let ora = Instant::now();
            m.mandato = Some(ora);
            sequence += 1;
            let mut f = m.scena.frame(ora);
            if let Some(n) = f.vehicle.as_mut().and_then(|v| v.state.as_mut()).filter(|_| !m.casa.is_empty()) {
                n.class_name = format!("{}_Simulatore", m.casa);
            }
            f.header = Some(sc::FrameHeader { sequence, game_time_unix_ms: 0 });
            Ok(f)
        });
        Ok(Response::new(Box::pin(flusso)))
    }

    async fn trigger_game_action(
        &self,
        _: Request<sc::TriggerGameActionRequest>,
    ) -> Result<Response<sc::TriggerGameActionResponse>, Status> {
        Err(Status::unimplemented("simulatore"))
    }

    async fn list_triggerable_actions(
        &self,
        _: Request<sc::ListTriggerableActionsRequest>,
    ) -> Result<Response<sc::ListTriggerableActionsResponse>, Status> {
        Ok(Response::new(Default::default()))
    }
}

fn servi(mondo: Arc<Mutex<Mondo>>) {
    thread::spawn(move || {
        let servizio = server::GameTelemetryServiceServer::new(Servizio(mondo.clone()));
        let esito = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string());
        let esito = esito.and_then(|rt| {
            let indirizzo = SIMULATORE.parse().expect("indirizzo fisso");
            rt.block_on(tonic::transport::Server::builder().add_service(servizio).serve(indirizzo))
                .map_err(|e| format!("{e:?}"))
        });
        if let Err(e) = esito {
            mondo.lock().unwrap().errore = Some(format!("Porta {SIMULATORE} non disponibile (simulatore già aperto?): {e}"));
        }
    });
}

struct Finestra {
    mondo: Arc<Mutex<Mondo>>,
    insieme: bool,
    /// A che punto è il combattimento automatico e quando cambia.
    copione: Option<(usize, Instant)>,
}

impl eframe::App for Finestra {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let mondo = self.mondo.clone();
        let mut m = mondo.lock().unwrap();
        self.avanza(&mut m.scena, Instant::now());
        let testata = egui::Frame::new().fill(stile::LATO).inner_margin(egui::Margin::symmetric(22, 14));
        egui::Panel::top("testata").frame(testata).show_separator_line(false).show(ui, |ui| self.testata(ui, &mut m));
        let bordo = egui::Frame::new().fill(stile::FONDO);
        egui::CentralPanel::default().frame(bordo).show(ui, |ui| {
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                egui::Frame::new().inner_margin(egui::Margin::symmetric(22, 18)).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 12.0;
                    stile::scheda(ui, |ui| self.combattimento(ui, &mut m.scena));
                    stile::scheda(ui, |ui| self.situazioni(ui, &mut m.scena));
                    stile::scheda(ui, |ui| casa(ui, &mut m.casa));
                    stile::scheda(ui, |ui| Self::a_mano(ui, &mut m.scena));
                });
            });
        });
        ui.ctx().request_repaint_after(Duration::from_millis(50));
    }
}

impl Finestra {
    /// Il combattimento automatico va avanti da solo.
    fn avanza(&mut self, scena: &mut Scena, ora: Instant) {
        let Some((i, fine)) = self.copione else { return };
        if ora < fine {
            return;
        }
        self.copione = None;
        if let Some((secondi, _, cambia)) = COPIONE.get(i + 1) {
            cambia(scena, ora);
            if *secondi > 0.0 {
                self.copione = Some((i + 1, ora + Duration::from_secs_f32(*secondi)));
            }
        }
    }

    fn testata(&mut self, ui: &mut Ui, m: &mut Mondo) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(stile::titolo("Simulatore", 26.0));
                let collegato = m.mandato.is_some_and(|t| t.elapsed() < Duration::from_secs(1));
                let (colore, testo) = match &m.errore {
                    Some(_) => (ROSSO, "Il simulatore non parte: forse ce n'è già uno aperto"),
                    None if collegato => (VERDE, "StickPulse è collegato"),
                    None => (GIALLO, "In attesa di StickPulse: aprilo, si collega da solo"),
                };
                let riga = ui.horizontal(|ui| {
                    let (area, _) = ui.allocate_exact_size(vec2(9.0, 18.0), Sense::hover());
                    ui.painter().circle_filled(area.center(), 4.5, colore);
                    ui.label(testo);
                });
                if let Some(e) = &m.errore {
                    riga.response.on_hover_text(e);
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let testo = format!("{}  Tutto normale", icone::ARROW_COUNTER_CLOCKWISE);
                if ui.add(Button::new(testo).min_size(vec2(0.0, 36.0))).on_hover_text("Torna a un volo tranquillo").clicked() {
                    (m.scena, self.copione) = (Scena::default(), None);
                }
            });
        });
    }

    fn combattimento(&mut self, ui: &mut Ui, scena: &mut Scena) {
        let ora = Instant::now();
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.set_width(ui.available_width() - 110.0);
                ui.label(stile::titolo("Combattimento automatico", 20.0));
                match self.copione {
                    Some((i, _)) => ui.label(stile::forte(COPIONE[i].1).color(VERDE)),
                    None => ui.label(stile::tenue("Mezzo minuto con scudi, missile, fuga e morte: guarda i colori che hai scelto.")),
                };
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.copione.is_some() {
                    if ui.add(Button::new(format!("{}  Ferma", icone::STOP)).min_size(vec2(0.0, 36.0))).clicked() {
                        (*scena, self.copione) = (Scena::default(), None);
                    }
                } else if stile::principale(ui, format!("{}  Avvia", icone::PLAY)).clicked() {
                    COPIONE[0].2(scena, ora);
                    self.copione = Some((0, ora + Duration::from_secs_f32(COPIONE[0].0)));
                }
            });
        });
        avanzamento(ui, self.copione, ora);
    }

    fn situazioni(&mut self, ui: &mut Ui, scena: &mut Scena) {
        ui.spacing_mut().item_spacing.y = 9.0;
        ui.horizontal(|ui| {
            ui.label(stile::titolo("Fai succedere", 20.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let spiega = "Spento: ogni pulsante parte da un volo normale. Acceso: si aggiunge a quello che c'è già.";
                stile::interruttore(ui, &mut self.insieme).on_hover_text(spiega);
                ui.label("Più cose insieme").on_hover_text(spiega);
            });
        });
        ui.label(stile::tenue("In verde quello che sta succedendo. Se il colore non cambia, la situazione manca nella pagina Colori."));

        let ora = Instant::now();
        let frame = scena.frame(ora);
        let soglie = config::regole_di_partenza();
        for (nome, condizioni) in GRUPPI {
            gruppo(ui, nome, |ui| {
                for c in condizioni {
                    let vera = match c {
                        Colpito => scena.colpo.is_some_and(|t| ora < t + COLPO),
                        _ => soglie.iter().any(|r| r.quando == *c && regole::vera(*c, &frame, r.soglia)),
                    };
                    if situazione(ui, &nome_corto(*c), vera).clicked() {
                        self.premuto(scena, *c, vera, ora);
                    }
                }
            });
        }
        gruppo(ui, "Sistemi della nave", |ui| {
            for (sistema, nome, accende, spegne) in SISTEMI {
                let mut acceso = scena.funziona(sistema);
                if sistema_della_nave(ui, nome, &mut acceso) {
                    self.copione = None;
                    scena.succede(if acceso { accende } else { spegne }, ora);
                }
            }
        });
    }

    fn premuto(&mut self, scena: &mut Scena, c: Condizione, vera: bool, ora: Instant) {
        self.copione = None;
        let spegni = vera && !matches!(c, Colpito | Scm | CarrelloSu);
        if !self.insieme || spegni {
            *scena = Scena::default();
        }
        if !spegni {
            scena.succede(c, ora);
        }
    }

    fn a_mano(ui: &mut Ui, s: &mut Scena) {
        CollapsingHeader::new(stile::titolo("Regola a mano", 20.0)).show_unindented(ui, |ui| {
            ui.label(stile::tenue("Per provare le soglie: abbassa piano un valore e guarda quando cambia il colore."));
            stile::segmenti(ui, &mut s.dove, &[
                (Dove::Nave, "In nave"),
                (Dove::Piedi, "A piedi"),
                (Dove::Torretta, "In torretta"),
                (Dove::Menu, "Nel menu"),
            ]);
            ui.columns(2, |ui| {
                for (i, (nome, valore, massimo, unita)) in [
                    ("Scudi", &mut s.scudi, 100.0, "%"),
                    ("Scafo", &mut s.scafo, 100.0, "%"),
                    ("Boost", &mut s.boost, 100.0, "%"),
                    ("Forza G", &mut s.forza_g, 25.0, " g"),
                    ("Idrogeno", &mut s.idrogeno, 100.0, "%"),
                    ("Quantum", &mut s.carburante_quantum, 100.0, "%"),
                    ("Salute", &mut s.salute, 100.0, "%"),
                    ("Ossigeno", &mut s.ossigeno, 100.0, "%"),
                ]
                .into_iter()
                .enumerate()
                {
                    ui[i % 2].horizontal(|ui| {
                        colonna(ui, 66.0, |ui| ui.label(nome));
                        ui.spacing_mut().slider_width = (ui.available_width() - 74.0).max(40.0);
                        ui.add(Slider::new(valore, 0.0..=massimo).max_decimals(0).suffix(unita));
                    });
                }
            });
        });
    }
}

/// Chi ha costruito la nave in cui si è seduti.
fn casa(ui: &mut Ui, scelta: &mut &'static str) {
    ui.label(stile::titolo("Di chi è la nave", 20.0));
    ui.label(stile::tenue("Per provare la pagina Navi. Premi di nuovo la stessa per una nave senza casa."));
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        for c in &CASE {
            if situazione(ui, c.nome, *scelta == c.sigla).clicked() {
                *scelta = if *scelta == c.sigla { "" } else { c.sigla };
            }
        }
    });
}

/// Uno spazio di larghezza fissa, col contenuto a sinistra.
fn colonna<R>(ui: &mut Ui, larga: f32, dentro: impl FnOnce(&mut Ui) -> R) -> R {
    ui.allocate_ui_with_layout(vec2(larga, 32.0), Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_width(larga);
        dentro(ui)
    }).inner
}

/// Una riga: il nome a sinistra e i pulsanti accanto, che vanno a capo se serve.
fn gruppo(ui: &mut Ui, nome: &str, pulsanti: impl FnOnce(&mut Ui)) {
    let (linea, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(linea, 0.0, stile::LINEA);
    ui.horizontal_top(|ui| {
        colonna(ui, 126.0, |ui| ui.label(stile::forte(nome)));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            pulsanti(ui);
        });
    });
}

/// Il nome senza la parola che è già scritta accanto al gruppo.
fn nome_corto(c: Condizione) -> String {
    let nome = c.nome().trim_start_matches("Quantum: ").trim_start_matches("Modalità ");
    let mut lettere = nome.chars();
    lettere.next().map_or(String::new(), |prima| prima.to_uppercase().chain(lettere).collect())
}

/// Il pulsante di una situazione, verde se sta succedendo.
fn situazione(ui: &mut Ui, nome: &str, vera: bool) -> egui::Response {
    let mut bottone = Button::new(RichText::new(nome).size(14.0)).min_size(vec2(0.0, 32.0)).selected(vera);
    if vera {
        bottone = bottone.fill(stile::SCHEDA.lerp_to_gamma(VERDE, 0.28)).stroke(Stroke::new(1.0, VERDE));
    }
    ui.add(bottone)
}

/// L'interruttore di un sistema col suo nome. Dice se è stato premuto.
fn sistema_della_nave(ui: &mut Ui, nome: &str, acceso: &mut bool) -> bool {
    // Tutti larghi uguali, così restano in colonna anche andando a capo.
    colonna(ui, 152.0, |ui| {
        let premuto = stile::interruttore(ui, acceso).clicked();
        ui.label(RichText::new(nome).size(14.0).color(if *acceso { stile::TESTO } else { stile::TENUE }));
        premuto
    })
}

/// Le scene del combattimento, larghe quanto durano, con quelle passate già piene.
fn avanzamento(ui: &mut Ui, copione: Option<(usize, Instant)>, ora: Instant) {
    const STACCO: f32 = 3.0;
    let scene = &COPIONE[..COPIONE.len() - 1];
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
    let secondi: f32 = scene.iter().map(|a| a.0).sum();
    let passo = (area.width() - STACCO * (scene.len() - 1) as f32) / secondi;
    let mut x = area.left();
    for (i, (dura, ..)) in scene.iter().enumerate() {
        let pezzo = Rect::from_min_size(pos2(x, area.top()), vec2(dura * passo, area.height()));
        let fatto = match copione {
            Some((adesso, _)) if i < adesso => 1.0,
            Some((adesso, fine)) if i == adesso => 1.0 - (fine.saturating_duration_since(ora).as_secs_f32() / dura).min(1.0),
            _ => 0.0,
        };
        let tondo = CornerRadius::same(3);
        ui.painter().rect_filled(pezzo, tondo, stile::SOPRA);
        if fatto > 0.0 {
            let pieno = Rect::from_min_size(pezzo.min, vec2(pezzo.width() * fatto, pezzo.height()));
            ui.painter().rect_filled(pieno, tondo, VERDE);
        }
        x += pezzo.width() + STACCO;
    }
}

pub fn apri() -> eframe::Result {
    let mondo = Arc::new(Mutex::new(Mondo::default()));
    servi(mondo.clone());
    let opzioni = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size([800.0, 860.0])
            .with_min_inner_size([600.0, 420.0])
            .with_icon(stile::icona()),
        ..Default::default()
    };
    eframe::run_native(
        "Simulatore Star Citizen per StickPulse",
        opzioni,
        Box::new(|cc| {
            stile::applica(&cc.egui_ctx);
            Ok(Box::new(Finestra { mondo, insieme: false, copione: None }))
        }),
    )
}

#[cfg(test)]
mod prove {
    use super::*;

    /// Ogni pulsante deve far scattare la sua regola in StickPulse, partendo da qualunque altra situazione.
    #[test]
    fn ogni_pulsante_fa_succedere_la_sua_cosa() {
        let regole = config::regole_di_partenza();
        for prima in &regole {
            for r in &regole {
                let (mut motore, t) = (regole::Motore::default(), Instant::now());
                let mut s = Scena::default();
                s.succede(prima.quando, t);
                let poi = t + Duration::from_secs(1);
                motore.processa(&s.frame(poi), poi);
                s.succede(r.quando, poi);
                motore.processa(&s.frame(poi), poi);
                let poi = poi + PASSO * 4;
                let f = s.frame(poi);
                motore.processa(&f, poi);
                let sola = [config::Regola { attiva: true, ..r.clone() }];
                assert_eq!(motore.scegli(&f, &sola, poi), Some(0), "{:?} dopo {:?}", r.quando, prima.quando);
            }
        }
    }

    /// Una condizione nuova deve avere un pulsante, e uno solo.
    #[test]
    fn ogni_condizione_ha_il_suo_pulsante() {
        let gruppi = GRUPPI.iter().flat_map(|(_, c)| c.iter().copied());
        let mut tutte: Vec<Condizione> = gruppi.chain(SISTEMI.iter().flat_map(|s| [s.2, s.3])).collect();
        for (sistema, nome, accende, spegne) in SISTEMI {
            assert!(accende.sistema() == Some((sistema, true)) && spegne.sistema() == Some((sistema, false)), "{nome}");
        }
        for r in config::regole_di_partenza() {
            let prima = tutte.len();
            tutte.retain(|c| *c != r.quando);
            assert_eq!(prima - tutte.len(), 1, "{:?}", r.quando);
        }
        assert!(tutte.is_empty());
    }

    #[test]
    fn il_volo_normale_e_il_menu_non_accendono_niente() {
        let t = Instant::now();
        for motori in [true, false] {
            let f = Scena { motori, ..Default::default() }.frame(t);
            // In volo normale si è in SCM, col carrello su, e ogni sistema è acceso o spento.
            assert!(regole::vera(CarrelloSu, &f, 0.0));
            for r in config::regole_di_partenza().iter().filter(|r| !matches!(r.quando, Scm | CarrelloSu) && r.quando.sistema().is_none()) {
                assert!(!regole::vera(r.quando, &f, r.soglia), "{:?}, motori {motori}", r.quando);
            }
        }
        assert!(!regole::in_gioco(&Scena { dove: Dove::Menu, ..Default::default() }.frame(t)));
    }
}
