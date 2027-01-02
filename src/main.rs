#![windows_subsystem = "windows"]

mod aggiornamento;
#[cfg(debug_assertions)]
mod anteprima;
mod area;
mod arresto;
mod avvio;
mod case;
mod config;
mod disegni;
mod finestra;
mod gioco;
mod hue;
mod led;
mod logitech;
mod miboxer;
mod openrgb;
mod processi;
mod reazioni;
mod regole;
mod simulatore;
mod stile;
mod striscia;
mod telemetria;
mod ursa;
mod vkb;

/// I tipi generati dallo schema ufficiale di Star Citizen.
#[allow(clippy::all, dead_code)]
mod sc {
    tonic::include_proto!("sc.game.telemetry.v1");
}

use config::{Colore, Condizione, Config, Led, Regola};
use reazioni::Luce;
use std::{
    sync::{Arc, Mutex},
    time::Instant,
};

#[derive(Clone, PartialEq)]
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
    tipo: Tipo,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tipo {
    Virpil,
    PannelloVirpil,
    /// Luce solo bianca, ma vibra.
    Ursa,
    Logitech(logitech::Logitech),
    /// I suoi LED non tornano al profilo finché non lo si ricollega.
    Vkb,
}

impl Tipo {
    /// Si usa solo se scelto: di solito ha colori suoi, o non si può riportarlo com'era.
    pub fn da_scegliere(self) -> bool {
        matches!(self, Tipo::PannelloVirpil | Tipo::Logitech(_) | Tipo::Vkb)
    }

    /// Ha i colori tasto per tasto, invece di seguire le regole dei joystick.
    pub fn a_tasti(self) -> bool {
        matches!(self, Tipo::PannelloVirpil | Tipo::Logitech(_))
    }

    pub fn logitech(self) -> Option<logitech::Logitech> {
        if let Tipo::Logitech(l) = self { Some(l) } else { None }
    }
}

/// Quello che i thread (finestra, LED, strip, telemetria) si scambiano.
pub struct Stato {
    config: Config,
    gioco: Gioco,
    /// Com'è messa negli user.cfg del gioco.
    telemetria: gioco::Telemetria,
    frame: Option<sc::TelemetryStreamResponse>,
    motore: regole::Motore,
    joystick: Vec<Joystick>,
    errore_led: Option<String>,
    /// La condizione che sta comandando i colori.
    attiva: Option<Condizione>,
    /// Il colore di adesso, None = profilo VIRPIL.
    colore: Option<Colore>,
    /// Il colore della regola in corso, None = non succede niente.
    evento: Option<Colore>,
    collegamenti: striscia::Collegamenti,
    openrgb: openrgb::Collegamento,
    /// L'OpenRGB che accendiamo noi, quando non si è collegati.
    programma_openrgb: openrgb::programma::Fase,
    hue: hue::Collegamento,
    prova: Option<(Regola, Instant)>,
    /// La prova riguarda la luce in sé (per esempio i colori della strip): le scelte in `reazioni` non contano.
    prova_grezza: bool,
    /// A che punto è il lampeggio in corso.
    passo: usize,
    trova: Option<(Led, Instant)>,
    /// Il tasto di un pannello (PID) da far lampeggiare.
    trova_tasto: Option<(u16, Led, Instant)>,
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
    /// Il colore del gioco per questa luce, None = quello che mostra quando non succede niente.
    fn evento_per(&self, luce: &Luce) -> Option<Colore> {
        if self.pausa {
            return None;
        }
        let regola = match &self.prova {
            Some((r, _)) => r,
            None => self.config.regole.iter().find(|r| Some(r.quando) == self.attiva)?,
        };
        self.config.reagisci(luce, regola, self.passo, self.grezza())
    }

    /// Lo stesso, o il colore della nave quando non succede niente.
    fn colore_per(&self, luce: &Luce) -> Option<Colore> {
        let nave = || self.config.colore_nave(luce, self.frame.as_ref().filter(|_| !self.pausa));
        self.evento_per(luce).or_else(nave)
    }

    /// Se si sta provando una luce in sé.
    fn grezza(&self) -> bool {
        self.prova.is_some() && self.prova_grezza
    }

    /// Come se ci fosse una situazione con questo colore fisso.
    #[cfg(test)]
    fn fingi(&mut self, colore: Option<Colore>) {
        let r = config::regole_di_partenza().remove(0);
        let fine = Instant::now() + std::time::Duration::from_secs(3600);
        self.prova = colore.map(|colore| (Regola { colore, effetto: config::Effetto::Fisso, ..r }, fine));
    }

    fn nuovo(config: Config) -> Condiviso {
        Arc::new(Mutex::new(Stato {
            config,
            gioco: Gioco::Spento,
            telemetria: Default::default(),
            frame: None,
            motore: Default::default(),
            joystick: vec![],
            errore_led: None,
            attiva: None,
            colore: None,
            evento: None,
            collegamenti: Default::default(),
            openrgb: Default::default(),
            programma_openrgb: Default::default(),
            hue: Default::default(),
            prova: None,
            prova_grezza: false,
            passo: 0,
            trova: None,
            trova_tasto: None,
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
    #[cfg(debug_assertions)]
    if let Some(pagina) = std::env::args().skip_while(|a| a != "--anteprima").nth(1) {
        return anteprima::apri(&pagina);
    }
    // Si legge subito: dopo un aggiornamento il file di questo processo cambia nome.
    let exe = std::env::current_exe().unwrap_or_default();

    // Due copie aperte si contenderebbero i LED. Il nome è quello di quando si chiamava Luci VIRPIL,
    // così non si apre insieme a una versione vecchia.
    let blocco = std::fs::File::create(std::env::temp_dir().join("luci-virpil.lock"));
    let ridotto = std::env::args().any(|a| a == avvio::RIDOTTO);
    if blocco.as_ref().is_ok_and(|f| f.try_lock().is_err()) {
        // Magari la finestra è nascosta vicino all'orologio: chi riapre il programma la vuole vedere.
        if !ridotto {
            arresto::riapri_l_altra();
        }
        return Ok(());
    }

    avvio::AVVIO.segui(&exe);
    let (config, avviso) = Config::carica();
    let condiviso = Stato::nuovo(config.clone());
    gioco::avvia(condiviso.clone());
    telemetria::avvia(condiviso.clone());
    aggiornamento::avvia(condiviso.clone(), exe.clone());
    striscia::avvia(condiviso.clone());
    let thread_miboxer = miboxer::avvia(condiviso.clone());
    let thread_openrgb = openrgb::avvia(condiviso.clone());
    let thread_hue = hue::avvia(condiviso.clone());
    arresto::avvia(condiviso.clone());
    let thread_led = led::avvia(condiviso.clone());
    let esito = finestra::apri(condiviso.clone(), config, avviso, exe.clone(), ridotto, |_| ());

    // Prima di chiudere si rimettono i colori del profilo.
    let riavvia = condiviso.lock().is_ok_and(|mut s| {
        s.esci = true;
        s.riavvia
    });
    let _ = thread_led.join();
    let _ = thread_miboxer.join();
    let _ = thread_openrgb.join();
    let _ = thread_hue.join();
    drop(blocco);
    if riavvia {
        let _ = std::process::Command::new(exe).spawn();
    }
    esito
}
