//! Un finto Star Citizen con i pulsanti, per provare Luci VIRPIL senza giocare.
//! Ascolta su una porta sua (config::SIMULATORE), così altri programmi che leggono il gioco non lo vedono.
//! È lo stesso exe, aperto con --simulatore.
use crate::{
    config::{self, Condizione, Condizione::*, SIMULATORE},
    regole, sc,
    stile::{self, GIALLO, ROSSO, VERDE},
};
use eframe::egui::{self, Button, Color32, RichText, ScrollArea, Slider, Ui, Vec2, ViewportBuilder};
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
        if matches!(c, Colpito | ScudiGiu | ScudiBassi) {
            self.modo = Modo::Scm;
        }
        if matches!(c, BoostBasso | CarburanteBasso | CarburanteQuantumBasso) {
            self.motori = true;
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
            BoostAcceso => self.boost_acceso = true,
            Ricercato => self.ricercato = true,
            ModoMissili => self.operatore = Operatore::Missile,
            ModoMining => self.operatore = Operatore::Mining,
            ModoSalvage => self.operatore = Operatore::Salvage,
            Stealth => self.modo = Modo::Stealth,
            Nav => self.modo = Modo::Navigation,
            Scm => self.modo = Modo::Scm,
            Armistizio => self.armistizio = true,
            Torretta | Eva => {}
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
                health: Some(scafo / 100.0),
                shields: Some(sc::VehicleShields { level: scudi / 100.0, faces: vec![] }),
                power: Some(sc::VehiclePowerState {
                    powerplants: true,
                    engines: self.motori,
                    weapons: true,
                    coolers: true,
                    shield_generators: !nav,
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

#[derive(Default)]
struct Mondo {
    scena: Scena,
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
        let bordo = egui::Frame::new().fill(stile::FONDO).inner_margin(22);
        egui::CentralPanel::default().frame(bordo).show(ui, |ui| {
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| self.contenuto(ui));
        });
        ui.ctx().request_repaint_after(Duration::from_millis(50));
    }
}

impl Finestra {
    fn contenuto(&mut self, ui: &mut Ui) {
        let mondo = self.mondo.clone();
        let mut m = mondo.lock().unwrap();
        let ora = Instant::now();

        match (&m.errore, m.mandato) {
            (Some(e), _) => ui.colored_label(ROSSO, e),
            (_, Some(t)) if ora - t < Duration::from_secs(1) => ui.colored_label(VERDE, "Luci VIRPIL collegato"),
            _ => ui.colored_label(GIALLO, "In attesa di Luci VIRPIL: aprilo, si collega da solo in pochi secondi"),
        };
        ui.add_space(8.0);

        // Il combattimento automatico va avanti da solo.
        if let Some((i, fine)) = self.copione
            && ora >= fine
        {
            self.copione = None;
            if let Some((secondi, _, cambia)) = COPIONE.get(i + 1) {
                cambia(&mut m.scena, ora);
                if *secondi > 0.0 {
                    self.copione = Some((i + 1, ora + Duration::from_secs_f32(*secondi)));
                }
            }
        }

        ui.horizontal(|ui| {
            let grande = |t: &str| Button::new(t).min_size(Vec2::new(0.0, 36.0));
            if ui.add(grande("Tutto normale")).clicked() {
                (m.scena, self.copione) = (Scena::default(), None);
            }
            if self.copione.is_some() {
                if ui.add(grande("Ferma")).clicked() {
                    (m.scena, self.copione) = (Scena::default(), None);
                }
            } else if stile::principale(ui, "Combattimento automatico").clicked() {
                COPIONE[0].2(&mut m.scena, ora);
                self.copione = Some((0, ora + Duration::from_secs_f32(COPIONE[0].0)));
            }
            if let Some((i, _)) = self.copione {
                ui.label(RichText::new(COPIONE[i].1).size(15.0).color(VERDE));
            }
        });
        ui.add_space(10.0);

        ui.horizontal(|ui| {
            ui.heading("Fai succedere");
            ui.checkbox(&mut self.insieme, "più cose insieme").on_hover_text("Senza spunta, ogni pulsante parte da un volo normale");
        });
        ui.label(stile::tenue("In verde quello che sta succedendo: premilo di nuovo per tornare al volo normale."));
        ui.label(stile::tenue("Le situazioni spente in Luci VIRPIL non cambiano colore."));
        ui.add_space(4.0);
        let f = m.scena.frame(ora);
        let colonne = 3;
        ui.columns(colonne, |ui| {
            for (i, r) in config::regole_di_partenza().iter().enumerate() {
                let c = r.quando;
                let vera = match c {
                    Colpito => m.scena.colpo.is_some_and(|t| ora < t + COLPO),
                    _ => regole::vera(c, &f, r.soglia),
                };
                let testo = if vera { RichText::new(c.nome()).color(Color32::BLACK) } else { RichText::new(c.nome()) };
                let mut bottone = Button::new(testo).min_size(Vec2::new(0.0, 26.0));
                if vera {
                    bottone = bottone.fill(VERDE);
                }
                let colonna = &mut ui[i % colonne];
                let larga = Vec2::new(colonna.available_width(), 26.0);
                if colonna.add_sized(larga, bottone).clicked() {
                    self.copione = None;
                    let spegni = vera && !matches!(c, Colpito | Scm);
                    if !self.insieme || spegni {
                        m.scena = Scena::default();
                    }
                    if !spegni {
                        m.scena.succede(c, ora);
                    }
                }
            }
        });
        ui.add_space(12.0);

        ui.heading("Regola a mano");
        ui.label(stile::tenue("Per provare le soglie: abbassa piano un valore e guarda quando cambia il colore."));
        ui.horizontal(|ui| {
            ui.label("Dove sei");
            for (d, nome) in [(Dove::Nave, "in nave"), (Dove::Piedi, "a piedi"), (Dove::Torretta, "in torretta"), (Dove::Menu, "nel menu")] {
                ui.radio_value(&mut m.scena.dove, d, nome);
            }
        });
        let s = &mut m.scena;
        ui.checkbox(&mut s.motori, "Motori accesi");
        ui.columns(2, |ui| {
            for (i, (nome, valore, massimo)) in [
                ("Scudi", &mut s.scudi, 100.0),
                ("Scafo", &mut s.scafo, 100.0),
                ("Boost", &mut s.boost, 100.0),
                ("Idrogeno", &mut s.idrogeno, 100.0),
                ("Quantum", &mut s.carburante_quantum, 100.0),
                ("Forza G", &mut s.forza_g, 25.0),
                ("Salute", &mut s.salute, 100.0),
                ("Ossigeno", &mut s.ossigeno, 100.0),
            ]
            .into_iter()
            .enumerate()
            {
                ui[i % 2].add(Slider::new(valore, 0.0..=massimo).max_decimals(0).text(nome));
            }
        });
    }
}

pub fn apri() -> eframe::Result {
    let mondo = Arc::new(Mutex::new(Mondo::default()));
    servi(mondo.clone());
    let opzioni = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size([740.0, 860.0])
            .with_min_inner_size([600.0, 400.0])
            .with_icon(stile::icona()),
        ..Default::default()
    };
    eframe::run_native(
        "Simulatore Star Citizen per Luci VIRPIL",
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

    /// Ogni pulsante deve far scattare la sua regola in Luci VIRPIL, partendo da qualunque altra situazione.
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

    #[test]
    fn il_volo_normale_e_il_menu_non_accendono_niente() {
        let t = Instant::now();
        for motori in [true, false] {
            let f = Scena { motori, ..Default::default() }.frame(t);
            for r in config::regole_di_partenza().iter().filter(|r| r.quando != Scm) {
                assert!(!regole::vera(r.quando, &f, r.soglia), "{:?}, motori {motori}", r.quando);
            }
        }
        assert!(!regole::in_gioco(&Scena { dove: Dove::Menu, ..Default::default() }.frame(t)));
    }
}
