//! Le impostazioni dell'utente, salvate in %APPDATA%\StickPulse\config.json.
use crate::{case::Navi, openrgb::Periferica, reazioni::{Eccezione, Luce, Reazione}, vkb};
use serde::{Deserialize, Deserializer, Serialize, de::DeserializeOwned};
use std::{fs, io, io::Write, path::{Path, PathBuf}, time::Duration};

/// Un colore come lo capiscono i joystick: ogni canale va da 0 (spento) a 3 (massimo).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Colore(pub u8, pub u8, pub u8);

/// Dove ascolta il simulatore. Non la porta del gioco: lì si collegherebbero anche altri programmi.
pub const SIMULATORE: &str = "127.0.0.1:2943";

pub const SPENTO: Colore = Colore(0, 0, 0);

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Effetto {
    Fisso,
    Lento,
    Veloce,
}

impl Effetto {
    pub fn nome(self) -> &'static str {
        match self {
            Effetto::Fisso => "Fisso",
            Effetto::Lento => "Lampeggio lento",
            Effetto::Veloce => "Lampeggio veloce",
        }
    }

    /// Quante volte il colore è già cambiato. Quale si vede lo dice `Regola::al_passo`.
    pub fn passo(self, da: Duration) -> usize {
        let ogni = match self {
            Effetto::Fisso => return 0,
            Effetto::Lento => 500,
            Effetto::Veloce => 125,
        };
        (da.as_millis() / ogni) as usize
    }
}

/// Per i joystick che hanno un motore.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Vibrazione {
    #[default]
    No,
    /// Una volta sola, quando la cosa comincia.
    Colpo,
    /// A impulsi, finché dura.
    Impulsi,
}

/// A quale scheda del joystick appartiene un LED (stessi nomi di VPC_LED_Control).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Scheda {
    Add,
    OnBoard,
    Slave,
    Extra,
}

impl Scheda {
    pub const TUTTE: [Scheda; 4] = [Scheda::Add, Scheda::OnBoard, Scheda::Slave, Scheda::Extra];

    pub fn nome(self) -> &'static str {
        match self {
            Scheda::Add => "Add-board",
            Scheda::OnBoard => "On-board",
            Scheda::Slave => "Slave-board",
            Scheda::Extra => "Extra-board",
        }
    }

    pub fn quanti(self) -> u8 {
        match self {
            Scheda::Add => 4,
            Scheda::OnBoard | Scheda::Slave => 20,
            Scheda::Extra => 10,
        }
    }
}

pub type Led = (Scheda, u8);

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Condizione {
    Morto,
    Missile,
    Colpito,
    ScafoBasso,
    ScudiGiu,
    ScudiBassi,
    Avaria,
    SaluteBassa,
    OssigenoBasso,
    BoostBasso,
    CarburanteBasso,
    CarburanteQuantumBasso,
    ForzaG,
    Prossimita,
    QuantumAllinea,
    QuantumViaggio,
    QuantumRaffredda,
    CarrelloMuove,
    CarrelloGiu,
    CarrelloSu,
    AlimentazioneAccesa,
    AlimentazioneSpenta,
    MotoriAccesi,
    MotoriSpenti,
    ScudiAccesi,
    ScudiSpenti,
    ArmiAccese,
    ArmiSpente,
    RadarAcceso,
    RadarSpento,
    RaffreddamentoAcceso,
    RaffreddamentoSpento,
    LuciAccese,
    LuciSpente,
    BoostAcceso,
    Ricercato,
    ModoMissili,
    ModoMining,
    ModoSalvage,
    Torretta,
    Stealth,
    Nav,
    Scm,
    Eva,
    Armistizio,
}

/// Quello che nella nave si accende e si spegne.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sistema {
    Alimentazione,
    Motori,
    Scudi,
    Armi,
    Radar,
    Raffreddamento,
    Luci,
}

pub struct Soglia {
    pub partenza: f32,
    pub massimo: f32,
    pub unita: &'static str,
}

use Condizione::*;

impl Condizione {
    pub fn nome(self) -> &'static str {
        match self {
            Morto => "Morto o a terra",
            Missile => "Missile in arrivo",
            Colpito => "Nave colpita",
            ScafoBasso => "Scafo danneggiato",
            ScudiGiu => "Scudi a zero",
            ScudiBassi => "Scudi bassi",
            Avaria => "Avaria grave di un sistema",
            SaluteBassa => "Salute del pilota bassa",
            OssigenoBasso => "Ossigeno basso",
            BoostBasso => "Boost quasi finito",
            CarburanteBasso => "Idrogeno basso",
            CarburanteQuantumBasso => "Carburante quantum basso",
            ForzaG => "Forza G alta",
            Prossimita => "Allarme prossimità",
            QuantumAllinea => "Quantum: carica e allineamento",
            QuantumViaggio => "Quantum: in viaggio",
            QuantumRaffredda => "Quantum: raffreddamento",
            CarrelloMuove => "Carrello in movimento",
            CarrelloGiu => "Carrello abbassato",
            CarrelloSu => "Carrello alzato",
            AlimentazioneAccesa => "Alimentazione accesa",
            AlimentazioneSpenta => "Alimentazione spenta",
            MotoriAccesi => "Motori accesi",
            MotoriSpenti => "Motori spenti",
            ScudiAccesi => "Scudi accesi",
            ScudiSpenti => "Scudi spenti (anche in NAV)",
            ArmiAccese => "Armi accese",
            ArmiSpente => "Armi spente",
            RadarAcceso => "Radar acceso",
            RadarSpento => "Radar spento",
            RaffreddamentoAcceso => "Raffreddamento acceso",
            RaffreddamentoSpento => "Raffreddamento spento",
            LuciAccese => "Luci esterne accese",
            LuciSpente => "Luci esterne spente",
            BoostAcceso => "Boost acceso",
            Ricercato => "Ricercato (CrimeStat)",
            ModoMissili => "Modalità missili",
            ModoMining => "Modalità mining",
            ModoSalvage => "Modalità salvage",
            Torretta => "In torretta",
            Stealth => "Modalità Stealth",
            Nav => "Modalità NAV",
            Scm => "Modalità SCM",
            Eva => "In EVA",
            Armistizio => "Zona di armistizio",
        }
    }

    /// Le condizioni che dicono se un sistema è acceso (true) o spento.
    pub fn sistema(self) -> Option<(Sistema, bool)> {
        Some(match self {
            AlimentazioneAccesa => (Sistema::Alimentazione, true),
            AlimentazioneSpenta => (Sistema::Alimentazione, false),
            MotoriAccesi => (Sistema::Motori, true),
            MotoriSpenti => (Sistema::Motori, false),
            ScudiAccesi => (Sistema::Scudi, true),
            ScudiSpenti => (Sistema::Scudi, false),
            ArmiAccese => (Sistema::Armi, true),
            ArmiSpente => (Sistema::Armi, false),
            RadarAcceso => (Sistema::Radar, true),
            RadarSpento => (Sistema::Radar, false),
            RaffreddamentoAcceso => (Sistema::Raffreddamento, true),
            RaffreddamentoSpento => (Sistema::Raffreddamento, false),
            LuciAccese => (Sistema::Luci, true),
            LuciSpente => (Sistema::Luci, false),
            _ => return None,
        })
    }

    pub fn soglia(self) -> Option<Soglia> {
        let (partenza, massimo, unita) = match self {
            ScafoBasso | SaluteBassa => (50.0, 100.0, "%"),
            ScudiBassi | OssigenoBasso => (30.0, 100.0, "%"),
            BoostBasso | CarburanteBasso | CarburanteQuantumBasso => (15.0, 100.0, "%"),
            ForzaG => (8.0, 20.0, " G"),
            _ => return None,
        };
        Some(Soglia { partenza, massimo, unita })
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Regola {
    pub quando: Condizione,
    pub attiva: bool,
    pub colore: Colore,
    pub effetto: Effetto,
    /// Il colore con cui si alterna quando lampeggia.
    pub alterna: Colore,
    /// Quelli che vengono dopo, prima di ricominciare dal primo.
    #[serde(default, deserialize_with = "comprensibili")]
    pub altri: Vec<Colore>,
    /// Usata solo dalle condizioni che hanno una soglia.
    pub soglia: f32,
    /// Secondi per cui il colore resta dopo che la condizione è finita.
    pub durata: f32,
    #[serde(default)]
    pub vibrazione: Vibrazione,
    /// Percentuale.
    #[serde(default = "forza_di_partenza")]
    pub forza: u8,
}

impl Regola {
    /// Quanti colori può avere una situazione, contando i primi due.
    pub const MASSIMO_COLORI: usize = 6;

    /// Quelli che si vedono uno dopo l'altro: uno solo se non lampeggia.
    pub fn colori(&self) -> Vec<Colore> {
        let mut colori = vec![self.colore];
        if self.effetto != Effetto::Fisso {
            colori.push(self.alterna);
            colori.extend(&self.altri);
        }
        colori
    }

    pub fn al_passo(&self, passo: usize) -> Colore {
        let colori = self.colori();
        colori[passo % colori.len()]
    }
}

/// Un tasto di un pannello, con i suoi colori.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Tasto {
    /// Di quale pannello.
    pub pid: u16,
    pub led: Led,
    /// Quando non succede niente. None = il colore del profilo VIRPIL, o spento sui Logitech.
    #[serde(default)]
    pub riposo: Option<Colore>,
    /// In ordine di priorità. Non dipendono da quelle dei joystick.
    #[serde(default, deserialize_with = "comprensibili")]
    pub situazioni: Vec<Regola>,
}

fn forza_di_partenza() -> u8 {
    60
}

/// Salta le voci scritte male o di una versione più nuova, invece di buttare via tutto il file.
pub fn comprensibili<'de, D: Deserializer<'de>, T: DeserializeOwned>(d: D) -> Result<Vec<T>, D::Error> {
    let voci = Vec::<serde_json::Value>::deserialize(d)?;
    Ok(voci.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect())
}

/// In che ordine la strip vuole i colori.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ordine {
    Grb,
    Rgb,
    Brg,
}

/// Che cosa comanda la strip.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Controller {
    /// LED indirizzabili, con il programma in firmware/.
    Esp32,
    /// Strip analogica su un MiBoxer Wi-Fi.
    Miboxer,
}

/// Che cosa fa la strip sul MiBoxer quando StickPulse smette di usarla.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Chiusura {
    Spegni,
    ComEra,
}

/// La strip di LED.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Striscia {
    pub attiva: bool,
    pub controller: Controller,
    pub chiusura: Chiusura,
    pub quanti: u16,
    /// Percentuale.
    pub luminosita: u8,
    /// Quanta corrente può prendere tutta la strip.
    pub ampere: f32,
    pub ordine: Ordine,
    /// Il colore quando non succede niente.
    pub riposo: Colore,
    /// Il nome o l'IP della scheda nella rete di casa.
    pub indirizzo: String,
}

impl Default for Striscia {
    fn default() -> Self {
        Striscia {
            attiva: false,
            controller: Controller::Esp32,
            chiusura: Chiusura::Spegni,
            quanti: 30,
            luminosita: 50,
            ampere: 2.0,
            ordine: Ordine::Grb,
            riposo: Colore(0, 0, 1),
            indirizzo: "stickpulse-led.local".into(),
        }
    }
}

impl Striscia {
    pub fn usa(&self, c: Controller) -> bool {
        self.attiva && self.controller == c
    }
}

/// I colori scelti dall'utente per i LED di un joystick, a parte dal gioco.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Personale {
    pub pid: u16,
    pub colori: Vec<(Led, Colore)>,
}

impl Personale {
    pub fn colore(&self, led: Led) -> Option<Colore> {
        self.colori.iter().find(|c| c.0 == led).map(|c| c.1)
    }

    pub fn colora(&mut self, led: Led, colore: Option<Colore>) {
        self.colori.retain(|c| c.0 != led);
        self.colori.extend(colore.map(|c| (led, c)));
    }
}

/// Lo stesso per una periferica di OpenRGB, che ha tutti i colori e si riconosce dal nome.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct PersonalePc {
    pub nome: String,
    /// Spento si tiene da parte: riaccendendolo il disegno c'è ancora.
    pub attivo: bool,
    /// Per numero di zona, un colore per LED.
    pub zone: Vec<(u32, Vec<[u8; 3]>)>,
}

impl PersonalePc {
    /// I LED aggiunti dopo sono come l'ultimo, quelli di una zona mai colorata sono spenti.
    pub fn led(&self, zona: u32, i: usize) -> [u8; 3] {
        let colori = self.zone.iter().find(|z| z.0 == zona).map(|z| &z.1[..]).unwrap_or_default();
        colori.get(i).or(colori.last()).copied().unwrap_or_default()
    }

    pub fn colora_zona(&mut self, zona: u32, quanti: usize, colore: [u8; 3]) {
        self.zone.retain(|z| z.0 != zona);
        self.zone.push((zona, vec![colore; quanti]));
    }

    pub fn colora_led(&mut self, zona: u32, quanti: usize, i: usize, colore: [u8; 3]) {
        let mut colori: Vec<_> = (0..quanti).map(|n| self.led(zona, n)).collect();
        if let Some(c) = colori.get_mut(i) {
            *c = colore;
        }
        self.zone.retain(|z| z.0 != zona);
        self.zone.push((zona, colori));
    }
}

/// Tastiere, mouse e altre periferiche, attraverso OpenRGB.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct OpenRgb {
    pub attivo: bool,
    /// Le scelte dell'utente, per nome. Per chi manca vale `Periferica::di_partenza`.
    pub scelte: Vec<(String, bool)>,
    /// Quanti LED ci sono sui connettori che non lo sanno da soli: periferica, zona e numero.
    pub misure: Vec<(String, String, u32)>,
    #[serde(deserialize_with = "comprensibili")]
    pub personali: Vec<PersonalePc>,
    /// La luminosità in percentuale, per nome. Per chi manca è piena.
    #[serde(deserialize_with = "comprensibili")]
    pub luminosita: Vec<(String, u8)>,
}

impl OpenRgb {
    pub fn usa(&self, p: &Periferica) -> bool {
        self.scelte.iter().find(|s| s.0 == p.nome).map_or(p.di_partenza(), |s| s.1)
    }

    pub fn scegli(&mut self, p: &Periferica, usa: bool) {
        self.scelte.retain(|s| s.0 != p.nome);
        self.scelte.push((p.nome.clone(), usa));
    }

    pub fn personale(&self, nome: &str) -> Option<&PersonalePc> {
        self.personali.iter().find(|p| p.nome == nome && p.attivo)
    }

    pub fn personale_mut(&mut self, nome: &str) -> Option<&mut PersonalePc> {
        self.personali.iter_mut().find(|p| p.nome == nome && p.attivo)
    }

    pub fn usa_personale(&mut self, nome: &str, attivo: bool) {
        match self.personali.iter_mut().find(|p| p.nome == nome) {
            Some(p) => p.attivo = attivo,
            None => self.personali.push(PersonalePc { nome: nome.into(), attivo, ..Default::default() }),
        }
    }

    pub fn luminosita(&self, nome: &str) -> u8 {
        self.luminosita.iter().find(|l| l.0 == nome).map_or(100, |l| l.1.min(100))
    }

    pub fn imposta_luminosita(&mut self, nome: &str, quanta: u8) {
        self.luminosita.retain(|l| l.0 != nome);
        if quanta < 100 {
            self.luminosita.push((nome.into(), quanta));
        }
    }

    pub fn misura(&self, p: &Periferica, zona: &str) -> Option<u32> {
        self.misure.iter().find(|m| m.0 == p.nome && m.1 == zona).map(|m| m.2)
    }

    pub fn imposta_misura(&mut self, p: &Periferica, zona: &str, quanti: u32) {
        self.misure.retain(|m| !(m.0 == p.nome && m.1 == zona));
        self.misure.push((p.nome.clone(), zona.into(), quanti));
    }
}

/// Le luci Philips Hue. La chiave del bridge sta a parte, in hue.json.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Hue {
    pub attivo: bool,
    /// Gli id delle stanze e delle zone da usare.
    pub aree: Vec<String>,
    /// Percentuale.
    pub luminosita: u8,
    /// Il colore quando non succede niente, None = com'erano.
    pub riposo: Option<Colore>,
    /// L'IP del bridge, vuoto = lo cerca da solo.
    pub indirizzo: String,
}

impl Default for Hue {
    fn default() -> Self {
        Hue { attivo: false, aree: vec![], luminosita: 100, riposo: None, indirizzo: String::new() }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Config {
    /// None = i colori del profilo VIRPIL.
    pub standard: Option<Colore>,
    /// In ordine di priorità: vince la prima che è vera.
    #[serde(deserialize_with = "comprensibili")]
    pub regole: Vec<Regola>,
    pub led: Vec<Led>,
    /// PID dei joystick da lasciare stare.
    pub esclusi: Vec<u16>,
    /// PID dei dispositivi che si usano solo se scelti (Tipo::da_scegliere): pannelli e VKB.
    pub pannelli: Vec<u16>,
    #[serde(deserialize_with = "comprensibili")]
    pub tasti: Vec<Tasto>,
    #[serde(deserialize_with = "comprensibili")]
    pub personali: Vec<Personale>,
    /// Le luci che non reagiscono al gioco come le altre.
    #[serde(deserialize_with = "comprensibili")]
    pub reazioni: Vec<Reazione>,
    /// I LED da usare sui VKB (PID e numero). Per un PID che manca si usano quelli noti.
    pub led_vkb: Vec<(u16, u8)>,
    /// Il colore dei VKB quando non succede niente: non sanno tornare da soli a quelli del profilo.
    pub riposo_vkb: Colore,
    /// Quanto è accesa la luce degli Ursa Minor quando non succede niente. Percentuale.
    pub luce_ursa: u8,
    pub striscia: Striscia,
    pub openrgb: OpenRgb,
    pub hue: Hue,
    pub navi: Navi,
    pub indirizzo: String,
    /// Vuota = la cerca da solo.
    pub cartella_gioco: String,
    /// L'utente ha chiesto di tenere accesa la telemetria nello user.cfg del gioco.
    pub accendi_telemetria: bool,
    pub aggiorna_da_solo: bool,
    /// La X nasconde la finestra vicino all'orologio invece di chiudere il programma.
    pub resta_acceso: bool,
    /// Il messaggio che lo spiega si mostra una volta sola.
    pub area_spiegata: bool,
    /// L'utente ha controllato quali LED dei VIRPIL si accendono.
    pub led_visti: bool,
    /// Star Citizen si è già collegato almeno una volta.
    pub gioco_visto: bool,
    /// La versione usata l'ultima volta, per dire quando è cambiata.
    pub ultima_versione: String,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            standard: None,
            regole: regole_di_partenza(),
            led: vec![(Scheda::Add, 1), (Scheda::OnBoard, 1)],
            esclusi: vec![],
            pannelli: vec![],
            tasti: vec![],
            personali: vec![],
            reazioni: vec![],
            led_vkb: vec![],
            riposo_vkb: Colore(0, 0, 1),
            luce_ursa: 40,
            striscia: Striscia::default(),
            openrgb: OpenRgb::default(),
            hue: Hue::default(),
            navi: Navi::default(),
            indirizzo: "127.0.0.1:2942".into(),
            cartella_gioco: String::new(),
            accendi_telemetria: false,
            aggiorna_da_solo: true,
            resta_acceso: true,
            area_spiegata: false,
            led_visti: false,
            gioco_visto: false,
            ultima_versione: String::new(),
        }
    }
}

pub fn regole_di_partenza() -> Vec<Regola> {
    use Effetto::*;
    let r = |quando: Condizione, attiva, colore, effetto, durata| Regola {
        quando,
        attiva,
        colore,
        effetto,
        alterna: SPENTO,
        altri: vec![],
        soglia: quando.soglia().map_or(0.0, |s| s.partenza),
        durata,
        vibrazione: Vibrazione::No,
        forza: forza_di_partenza(),
    };
    let (rosso, arancio, giallo) = (Colore(3, 0, 0), Colore(3, 1, 0), Colore(3, 3, 0));
    let (verde, ciano, blu) = (Colore(0, 3, 0), Colore(0, 3, 3), Colore(0, 0, 3));
    let (viola, bianco) = (Colore(2, 0, 3), Colore(3, 3, 3));
    vec![
        r(Morto, true, rosso, Fisso, 3.0),
        r(Missile, true, rosso, Veloce, 0.5),
        r(Colpito, true, bianco, Fisso, 0.2),
        r(ScafoBasso, true, arancio, Lento, 0.0),
        r(ScudiGiu, true, rosso, Lento, 0.0),
        r(ScudiBassi, true, giallo, Lento, 0.0),
        r(Avaria, false, arancio, Veloce, 0.5),
        r(SaluteBassa, false, Colore(3, 0, 1), Lento, 0.0),
        r(OssigenoBasso, false, ciano, Veloce, 0.0),
        r(BoostBasso, true, giallo, Fisso, 0.3),
        r(CarburanteBasso, true, arancio, Fisso, 0.0),
        r(CarburanteQuantumBasso, false, Colore(3, 0, 3), Fisso, 0.0),
        r(ForzaG, false, giallo, Veloce, 0.3),
        r(Prossimita, false, giallo, Veloce, 0.3),
        r(QuantumAllinea, true, blu, Lento, 0.0),
        r(QuantumViaggio, true, viola, Fisso, 0.0),
        r(QuantumRaffredda, false, ciano, Lento, 0.0),
        r(CarrelloMuove, true, arancio, Veloce, 0.0),
        r(CarrelloGiu, false, verde, Fisso, 0.0),
        r(BoostAcceso, false, ciano, Fisso, 0.0),
        r(Ricercato, false, rosso, Fisso, 0.0),
        r(ModoMissili, false, rosso, Fisso, 0.0),
        r(ModoMining, false, giallo, Fisso, 0.0),
        r(ModoSalvage, false, verde, Fisso, 0.0),
        r(Torretta, false, arancio, Fisso, 0.0),
        r(Stealth, false, Colore(1, 0, 1), Fisso, 0.0),
        r(Nav, false, blu, Fisso, 0.0),
        r(Scm, false, verde, Fisso, 0.0),
        r(Eva, false, bianco, Fisso, 0.0),
        r(Armistizio, false, Colore(1, 1, 1), Fisso, 0.0),
        // In fondo: in volo valgono quasi sempre e coprirebbero quelle sotto.
        r(CarrelloSu, false, ciano, Fisso, 0.0),
        r(AlimentazioneAccesa, false, verde, Fisso, 0.0),
        r(AlimentazioneSpenta, false, rosso, Fisso, 0.0),
        r(MotoriAccesi, false, verde, Fisso, 0.0),
        r(MotoriSpenti, false, rosso, Fisso, 0.0),
        r(ScudiAccesi, false, verde, Fisso, 0.0),
        r(ScudiSpenti, false, rosso, Fisso, 0.0),
        r(ArmiAccese, false, verde, Fisso, 0.0),
        r(ArmiSpente, false, rosso, Fisso, 0.0),
        r(RadarAcceso, false, verde, Fisso, 0.0),
        r(RadarSpento, false, rosso, Fisso, 0.0),
        r(RaffreddamentoAcceso, false, verde, Fisso, 0.0),
        r(RaffreddamentoSpento, false, rosso, Fisso, 0.0),
        r(LuciAccese, false, verde, Fisso, 0.0),
        r(LuciSpente, false, rosso, Fisso, 0.0),
    ]
}

impl Config {
    fn file() -> PathBuf {
        Self::dentro("StickPulse")
    }

    /// Dove stanno le impostazioni.
    pub fn cartella() -> PathBuf {
        Self::file().with_file_name("")
    }

    fn dentro(cartella: &str) -> PathBuf {
        let base = std::env::var_os("APPDATA").map_or_else(|| PathBuf::from("."), PathBuf::from);
        base.join(cartella).join("config.json")
    }

    /// Le impostazioni salvate e, se c'è stato un problema, che cosa dire all'utente.
    pub fn carica() -> (Config, Option<String>) {
        Self::leggi(Self::file(), &Self::dentro("LuciVirpil"))
    }

    fn leggi(file: PathBuf, col_vecchio_nome: &Path) -> (Config, Option<String>) {
        // Fino alla 1.1.1 il programma si chiamava Luci VIRPIL: le scelte di allora valgono ancora.
        if !file.exists()
            && col_vecchio_nome.exists()
            && let Some(cartella) = file.parent()
        {
            let copiato = fs::create_dir_all(cartella).and_then(|()| fs::copy(col_vecchio_nome, &file));
            if let Err(e) = copiato {
                return (Config::default(), Some(format!("Impostazioni di Luci VIRPIL non copiate: {e}")));
            }
        }
        // Il Blocco note può salvarlo in un'altra codifica, o con un segno davanti.
        let testo = match fs::read(&file) {
            Ok(b) => String::from_utf8_lossy(&b).into_owned(),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return (Config::default(), None),
            Err(e) => return (Config::default(), Some(format!("Impostazioni non leggibili: {e}"))),
        };
        match serde_json::from_str::<Config>(testo.trim_start_matches('\u{FEFF}')) {
            Ok(mut c) => {
                // Chi usava già il programma prima che ci fossero i primi passi non li deve rifare.
                if !testo.contains("\"led_visti\"") {
                    (c.led_visti, c.gioco_visto) = (true, true);
                }
                c.converti_solo(&testo);
                c.sistema();
                (c, None)
            }
            Err(e) => {
                // Il file rotto si tiene da parte, così non si perde niente.
                let copia = file.with_extension("rotto.json");
                let _ = fs::rename(&file, &copia);
                let avviso = format!("Impostazioni rovinate ({e}), copia in {}", copia.display());
                (Config::default(), Some(avviso))
            }
        }
    }

    /// Nelle versioni di prova dopo la 1.4.0 chi non seguiva il gioco era segnato con "solo", luce per luce.
    fn converti_solo(&mut self, testo: &str) {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(testo.trim_start_matches('\u{FEFF}')) else { return };
        let elenco = |v: &serde_json::Value| v.as_array().cloned().unwrap_or_default();
        let mut luci = vec![(Some(Luce::Strip), v["striscia"].clone()), (Some(Luce::Hue), v["hue"].clone())];
        luci.extend(elenco(&v["personali"]).into_iter().map(|p| (p["pid"].as_u64().map(|n| Luce::Joystick(n as u16)), p)));
        luci.extend(elenco(&v["openrgb"]["personali"]).into_iter().map(|p| (p["nome"].as_str().map(|n| Luce::Pc(n.into())), p)));
        for (luce, vecchia) in luci {
            if let Some(luce) = luce.filter(|_| vecchia["solo"] == true) {
                let mia = self.reazione(&luce);
                self.imposta_reazione(Reazione { segue: false, ..mia });
            }
        }
    }

    /// Aggiunge le condizioni nuove e corregge i valori impossibili di un file modificato a mano.
    pub fn sistema(&mut self) {
        let mut viste = vec![];
        self.regole.retain(|r| {
            let nuova = !viste.contains(&r.quando);
            viste.push(r.quando);
            nuova
        });
        for r in regole_di_partenza() {
            if !viste.contains(&r.quando) {
                self.regole.push(r);
            }
        }
        let mut luci = vec![];
        self.reazioni.retain(|r| {
            let nuova = !luci.contains(&r.luce);
            luci.push(r.luce.clone());
            nuova
        });
        self.led.retain(|(s, n)| (1..=s.quanti()).contains(n));
        self.tasti.retain(|t| (1..=t.led.0.quanti()).contains(&t.led.1));
        let regole = self.regole.iter_mut().chain(self.tasti.iter_mut().flat_map(|t| &mut t.situazioni));
        let mut colori: Vec<&mut Colore> = vec![];
        for r in regole {
            r.altri.truncate(Regola::MASSIMO_COLORI - 2);
            colori.extend([&mut r.colore, &mut r.alterna]);
            colori.extend(&mut r.altri);
        }
        colori.extend([&mut self.riposo_vkb, &mut self.striscia.riposo]);
        colori.extend(&mut self.standard);
        colori.extend(&mut self.hue.riposo);
        colori.extend(self.navi.colori.iter_mut().map(|c| &mut c.1));
        colori.extend(self.personali.iter_mut().flat_map(|p| &mut p.colori).map(|c| &mut c.1));
        colori.extend(self.reazioni.iter_mut().flat_map(|r| &mut r.eccezioni).filter_map(|e| match &mut e.1 {
            Eccezione::Colore(c) => Some(c),
            Eccezione::Ignora => None,
        }));
        for c in colori {
            *c = Colore(c.0.min(3), c.1.min(3), c.2.min(3));
        }
        for c in self.tasti.iter_mut().filter_map(|t| t.riposo.as_mut()) {
            *c = Colore(c.0.min(3), c.1.min(3), c.2.min(3));
        }
    }

    pub fn personale(&self, pid: u16) -> Option<&Personale> {
        self.personali.iter().find(|p| p.pid == pid)
    }

    pub fn personale_mut(&mut self, pid: u16) -> &mut Personale {
        let i = self.personali.iter().position(|p| p.pid == pid).unwrap_or_else(|| {
            self.personali.push(Personale { pid, ..Default::default() });
            self.personali.len() - 1
        });
        &mut self.personali[i]
    }

    /// Il colore di un LED quando non succede niente: il suo, o quello di tutti.
    pub fn a_riposo(&self, pid: u16, led: Led) -> Option<Colore> {
        self.personale(pid).and_then(|p| p.colore(led)).or(self.standard)
    }

    /// I LED da usare su un VKB, al massimo quattro.
    pub fn luci_vkb(&self, pid: u16) -> Vec<u8> {
        let mut scelti: Vec<u8> = vec![];
        for (_, led) in self.led_vkb.iter().filter(|(p, _)| *p == pid) {
            if !scelti.contains(led) {
                scelti.push(*led);
            }
        }
        if scelti.is_empty() {
            scelti.extend(vkb::LUCI.map(|l| l.0));
        }
        scelti.truncate(vkb::MASSIMO);
        scelti
    }

    /// L'ultimo non si può togliere: per non usarne nessuno si lascia stare il joystick (`scegli_uso`).
    pub fn usa_led_vkb(&mut self, pid: u16, led: u8, usa: bool) {
        let mut scelti = self.luci_vkb(pid);
        scelti.retain(|l| *l != led);
        if usa && scelti.len() < vkb::MASSIMO {
            scelti.push(led);
        }
        if !scelti.is_empty() {
            self.led_vkb.retain(|(p, _)| *p != pid);
            self.led_vkb.extend(scelti.into_iter().map(|l| (pid, l)));
        }
    }

    /// Se StickPulse può comandare questo dispositivo.
    pub fn usa(&self, pid: u16, da_scegliere: bool) -> bool {
        if da_scegliere { self.pannelli.contains(&pid) } else { !self.esclusi.contains(&pid) }
    }

    pub fn scegli_uso(&mut self, pid: u16, da_scegliere: bool, usa: bool) {
        let elenco = if da_scegliere { &mut self.pannelli } else { &mut self.esclusi };
        elenco.retain(|p| *p != pid);
        if usa == da_scegliere {
            elenco.push(pid);
        }
    }

    pub fn salva(&self) -> io::Result<()> {
        let file = Self::file();
        if let Some(cartella) = file.parent() {
            fs::create_dir_all(cartella)?;
        }
        let provvisorio = file.with_extension("tmp");
        let mut f = fs::File::create(&provvisorio)?;
        f.write_all(serde_json::to_string_pretty(self)?.as_bytes())?;
        // Senza questo, se va via la corrente può restare un file vuoto.
        f.sync_all()?;
        drop(f);
        fs::rename(provvisorio, file)
    }
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn le_scelte_seguono_il_nome_nuovo() {
        let base = std::env::temp_dir().join(format!("stickpulse-nome-{}", std::process::id()));
        let (nuovo, vecchio) = (base.join("StickPulse").join("config.json"), base.join("LuciVirpil").join("config.json"));
        assert_eq!(Config::leggi(nuovo.clone(), &vecchio).0, Config::default());
        assert!(!nuovo.exists());
        fs::create_dir_all(vecchio.parent().unwrap()).unwrap();
        let mie = |luce_ursa| Config { luce_ursa, ..Default::default() };
        fs::write(&vecchio, serde_json::to_string(&mie(77)).unwrap()).unwrap();
        assert_eq!(Config::leggi(nuovo.clone(), &vecchio), (mie(77), None));
        // Dalla seconda volta conta solo il file nuovo.
        fs::write(&nuovo, serde_json::to_string(&mie(5)).unwrap()).unwrap();
        assert_eq!(Config::leggi(nuovo, &vecchio), (mie(5), None));
        assert!(vecchio.exists());
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn i_pannelli_si_usano_solo_se_scelti() {
        let mut c = Config::default();
        assert_eq!((c.usa(1, false), c.usa(2, true)), (true, false));
        for usa in [true, false, false, true, true] {
            c.scegli_uso(1, false, usa);
            c.scegli_uso(2, true, usa);
            assert_eq!((c.usa(1, false), c.usa(2, true)), (usa, usa));
        }
        assert_eq!((&c.esclusi[..], &c.pannelli[..]), (&[][..], &[2][..]));
    }

    /// Un file salvato prima della vibrazione deve tenere tutte le scelte.
    #[test]
    fn si_leggono_le_impostazioni_vecchie() {
        let vecchio = r#"{"standard":null,"regole":[{"quando":"Missile","attiva":true,"colore":[3,0,1],"effetto":"Veloce",
            "alterna":[0,0,0],"soglia":0.0,"durata":0.5}],"led":[["Add",2]],"esclusi":[17297]}"#;
        let mut c: Config = serde_json::from_str(vecchio).unwrap();
        c.sistema();
        assert_eq!((c.regole[0].quando, c.regole[0].colore), (Missile, Colore(3, 0, 1)));
        assert_eq!((c.regole[0].vibrazione, c.regole[0].forza), (Vibrazione::No, 60));
        assert_eq!(c.regole[0].colori(), [Colore(3, 0, 1), SPENTO]);
        assert_eq!((c.regole.len(), &c.led[..], &c.esclusi[..]), (45, &[(Scheda::Add, 2)][..], &[17297][..]));
    }

    #[test]
    fn le_periferiche_si_scelgono_per_nome() {
        // Un file di quando OpenRGB e Hue non c'erano.
        let mut c: Config = serde_json::from_str(r#"{"luce_ursa":77}"#).unwrap();
        assert_eq!((c.luce_ursa, &c.openrgb, &c.hue), (77, &OpenRgb::default(), &Hue::default()));
        assert!(!c.openrgb.attivo && !c.hue.attivo);
        let [tastiera, ram] = [("Tastiera", 5), ("RAM", 1)].map(|(nome, tipo)| Periferica { nome: nome.into(), tipo, ..Default::default() });
        assert_eq!((c.openrgb.usa(&tastiera), c.openrgb.usa(&ram)), (true, false));
        for usa in [false, true, true] {
            c.openrgb.scegli(&tastiera, usa);
            c.openrgb.scegli(&ram, usa);
            assert_eq!((c.openrgb.usa(&tastiera), c.openrgb.usa(&ram), c.openrgb.scelte.len()), (usa, usa, 2));
        }
    }

    /// Una voce sbagliata non deve far perdere tutte le altre.
    #[test]
    fn un_file_modificato_a_mano_si_salva() {
        let file = std::env::temp_dir().join(format!("stickpulse-mano-{}.json", std::process::id()));
        let testo = r#"{"regole":[
            {"quando":"DelFuturo","attiva":true,"colore":[3,0,1],"effetto":"Veloce","alterna":[0,0,0],"soglia":0.0,"durata":0.5},
            {"quando":"Missile","attiva":false,"colore":[9,0,1],"effetto":"Lento","alterna":[0,0,4],"altri":[[0,7,0],"boh",[1,1,1],[1,1,1],[1,1,1],[1,1,1]],"soglia":0.0,"durata":0.5}],
            "tasti":[{"pid":7},{"pid":8,"led":["OnBoard",2],"riposo":[0,200,0],"situazioni":[{"quando":"Boh"}]}],"luce_ursa":77}"#;
        // Con il segno che il Blocco note mette davanti.
        fs::write(&file, format!("\u{FEFF}{testo}")).unwrap();
        let (c, avviso) = Config::leggi(file.clone(), &file);
        assert_eq!((avviso, c.luce_ursa, c.regole.len()), (None, 77, 45));
        assert_eq!((c.regole[0].quando, c.regole[0].colore, c.regole[0].alterna), (Missile, Colore(3, 0, 1), Colore(0, 0, 3)));
        assert_eq!(c.regole[0].altri, [Colore(0, 3, 0), Colore(1, 1, 1), Colore(1, 1, 1), Colore(1, 1, 1)]);
        assert_eq!(c.tasti, [Tasto { pid: 8, led: (Scheda::OnBoard, 2), riposo: Some(Colore(0, 3, 0)), situazioni: vec![] }]);
        // Quello che non si legge proprio si tiene da parte.
        fs::write(&file, b"\xFF\xFE{").unwrap();
        let (c, avviso) = Config::leggi(file.clone(), &file);
        assert!(c == Config::default() && avviso.is_some() && !file.exists());
        fs::remove_file(file.with_extension("rotto.json")).unwrap();
    }

    #[test]
    fn chi_non_seguiva_il_gioco_continua_a_non_seguirlo() {
        let testo = r#"{"hue":{"solo":true},"striscia":{"solo":false},"personali":[{"pid":7,"solo":true}],
            "openrgb":{"personali":[{"nome":"A","solo":true},{"nome":"B","solo":false}]}}"#;
        let mut c: Config = serde_json::from_str(testo).unwrap();
        c.converti_solo(testo);
        let luci = [Luce::Hue, Luce::Strip, Luce::Joystick(7), Luce::Pc("A".into()), Luce::Pc("B".into())];
        assert_eq!(luci.map(|l| c.reazione(&l).segue), [false, true, false, false, true]);
    }

    #[test]
    fn le_reazioni_scritte_a_mano_si_sistemano() {
        let testo = r#"{"reazioni":[
            {"luce":{"Joystick":7},"lampeggia":false,"eccezioni":[["Missile",{"Colore":[9,0,1]}],["Boh","Ignora"],["Nav","Ignora"]]},
            {"luce":"DelFuturo","segue":false},
            {"luce":{"Joystick":7},"segue":false},
            {"luce":{"Pc":"Dissipatore"},"segue":false}]}"#;
        let mut c: Config = serde_json::from_str(testo).unwrap();
        c.sistema();
        let eccezioni = vec![(Missile, Eccezione::Colore(Colore(3, 0, 1))), (Nav, Eccezione::Ignora)];
        let attese = [
            Reazione { lampeggia: false, eccezioni, ..Reazione::di_partenza(Luce::Joystick(7)) },
            Reazione { segue: false, ..Reazione::di_partenza(Luce::Pc("Dissipatore".into())) },
        ];
        assert_eq!(c.reazioni, attese);
    }

    #[test]
    fn i_led_dei_vkb_si_scelgono() {
        let mut c = Config::default();
        assert_eq!(c.luci_vkb(7), [10, 11, 0]);
        for (led, usa, attesi) in [
            // Togliendone uno restano gli altri di partenza.
            (11, false, &[10, 0][..]),
            (11, false, &[10, 0]),
            (12, true, &[10, 0, 12]),
            (13, true, &[10, 0, 12, 13]),
            // Mai più di quattro.
            (14, true, &[10, 0, 12, 13]),
            (13, false, &[10, 0, 12]),
            (10, false, &[0, 12]),
            (12, false, &[0]),
            // L'ultimo resta.
            (0, false, &[0]),
        ] {
            c.usa_led_vkb(7, led, usa);
            assert_eq!(c.luci_vkb(7), attesi, "{led} {usa}");
        }
        assert_eq!((c.luci_vkb(8), &c.led_vkb[..]), (vec![10, 11, 0], &[(7, 0)][..]));
        c.led_vkb = [1, 1, 2, 3, 4, 5].map(|l| (8, l)).to_vec();
        assert_eq!(c.luci_vkb(8), [1, 2, 3, 4]);
    }

    #[test]
    fn i_primi_passi_sono_solo_per_chi_e_nuovo() {
        let cartella = std::env::temp_dir().join(format!("stickpulse-passi-{}", std::process::id()));
        fs::create_dir_all(&cartella).unwrap();
        let (file, manca) = (cartella.join("config.json"), cartella.join("manca.json"));
        assert!(!Config::leggi(file.clone(), &manca).0.led_visti);
        fs::write(&file, r#"{"ultima_versione":"1.2.0"}"#).unwrap();
        let c = Config::leggi(file.clone(), &manca).0;
        assert!(c.led_visti && c.gioco_visto);
        // Chi li ha lasciati a metà li ritrova.
        fs::write(&file, serde_json::to_string(&Config::default()).unwrap()).unwrap();
        assert!(!Config::leggi(file, &manca).0.led_visti);
        let _ = fs::remove_dir_all(cartella);
    }
}
