#![windows_subsystem = "windows"]

mod aggiornamento;
mod avvio;
mod config;
mod finestra;
mod led;
mod regole;
mod simulatore;
mod stile;
mod telemetria;
mod ursa;

/// I tipi generati dallo schema ufficiale di Star Citizen.
#[allow(clippy::all, dead_code)]
mod sc {
    tonic::include_proto!("sc.game.telemetry.v1");
}

use config::{Colore, Condizione, Config, Led, Regola};
use std::{
    sync::{Arc, Mutex},
    time::Instant,
};

pub enum Gioco {
    Spento,
    Collegato,
    /// Al posto del gioco c'è il programma simulatore.
    Simulatore,
    SenzaCartella,
    SenzaPassphrase,
    PassphraseSbagliata,
    Errore(String),
}

/// L'argomento con cui lo stesso exe diventa il simulatore.
pub const SIMULATORE: &str = "--simulatore";

#[derive(Clone)]
pub struct Joystick {
    pid: u16,
    nome: String,
    /// Ursa Minor: luce solo bianca, ma vibra. Altrimenti è un VIRPIL.
    ursa: bool,
}

/// Quello che i tre thread (finestra, LED, telemetria) si scambiano.
pub struct Stato {
    config: Config,
    gioco: Gioco,
    frame: Option<sc::TelemetryStreamResponse>,
    motore: regole::Motore,
    joystick: Vec<Joystick>,
    errore_led: Option<String>,
    /// La condizione che sta comandando i colori.
    attiva: Option<Condizione>,
    /// Il colore di adesso, None = profilo VIRPIL.
    colore: Option<Colore>,
    prova: Option<(Regola, Instant)>,
    trova: Option<(Led, Instant)>,
    aggiornamento: aggiornamento::Fase,
    /// Chiesto dalla finestra: controlla (o scarica) adesso.
    cerca_aggiornamento: bool,
    pausa: bool,
    /// Uscendo, riapri il programma.
    riavvia: bool,
    esci: bool,
}

pub type Condiviso = Arc<Mutex<Stato>>;

impl Stato {
    fn nuovo(config: Config) -> Condiviso {
        Arc::new(Mutex::new(Stato {
            config,
            gioco: Gioco::Spento,
            frame: None,
            motore: Default::default(),
            joystick: vec![],
            errore_led: None,
            attiva: None,
            colore: None,
            prova: None,
            trova: None,
            aggiornamento: aggiornamento::Fase::Fermo,
            cerca_aggiornamento: false,
            pausa: false,
            riavvia: false,
            esci: false,
        }))
    }
}

fn main() -> eframe::Result {
    if std::env::args().any(|a| a == SIMULATORE) {
        return simulatore::apri();
    }
    // Si legge subito: dopo un aggiornamento il file di questo processo cambia nome.
    let exe = std::env::current_exe().unwrap_or_default();

    // Due copie aperte si contenderebbero i LED. Il nome è quello di quando si chiamava Luci VIRPIL,
    // così non si apre insieme a una versione vecchia.
    let blocco = std::fs::File::create(std::env::temp_dir().join("luci-virpil.lock"));
    if blocco.as_ref().is_ok_and(|f| f.try_lock().is_err()) {
        return Ok(());
    }

    avvio::AVVIO.segui(&exe);
    let ridotto = std::env::args().any(|a| a == avvio::RIDOTTO);
    let (config, avviso) = Config::carica();
    let condiviso = Stato::nuovo(config.clone());
    telemetria::avvia(condiviso.clone());
    aggiornamento::avvia(condiviso.clone(), exe.clone());
    let thread_led = led::avvia(condiviso.clone());
    let esito = finestra::apri(condiviso.clone(), config, avviso, exe.clone(), ridotto);

    // Prima di chiudere si rimettono i colori del profilo.
    let riavvia = condiviso.lock().is_ok_and(|mut s| {
        s.esci = true;
        s.riavvia
    });
    let _ = thread_led.join();
    drop(blocco);
    if riavvia {
        let _ = std::process::Command::new(exe).spawn();
    }
    esito
}
