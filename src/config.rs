//! Le impostazioni dell'utente, salvate in %APPDATA%\StickPulse\config.json.
use serde::{Deserialize, Serialize};
use std::{fs, io, path::{Path, PathBuf}, time::Duration};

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

    /// Se a questo punto si vede il primo dei due colori.
    pub fn prima_meta(self, da: Duration) -> bool {
        let mezzo = match self {
            Effetto::Fisso => return true,
            Effetto::Lento => 500,
            Effetto::Veloce => 125,
        };
        (da.as_millis() / mezzo).is_multiple_of(2)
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

fn forza_di_partenza() -> u8 {
    60
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Config {
    /// None = i colori del profilo VIRPIL.
    pub standard: Option<Colore>,
    /// In ordine di priorità: vince la prima che è vera.
    pub regole: Vec<Regola>,
    pub led: Vec<Led>,
    /// PID dei joystick da lasciare stare.
    pub esclusi: Vec<u16>,
    /// Quanto è accesa la luce degli Ursa Minor quando non succede niente. Percentuale.
    pub luce_ursa: u8,
    pub indirizzo: String,
    /// Vuota = la cerca da solo.
    pub cartella_gioco: String,
    pub aggiorna_da_solo: bool,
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
            luce_ursa: 40,
            indirizzo: "127.0.0.1:2942".into(),
            cartella_gioco: String::new(),
            aggiorna_da_solo: true,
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
    ]
}

impl Config {
    fn file() -> PathBuf {
        Self::dentro("StickPulse")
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
        let testo = match fs::read_to_string(&file) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return (Config::default(), None),
            Err(e) => return (Config::default(), Some(format!("Impostazioni non leggibili: {e}"))),
        };
        match serde_json::from_str::<Config>(&testo) {
            Ok(mut c) => {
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
        self.led.retain(|(s, n)| (1..=s.quanti()).contains(n));
    }

    pub fn salva(&self) -> io::Result<()> {
        let file = Self::file();
        if let Some(cartella) = file.parent() {
            fs::create_dir_all(cartella)?;
        }
        let provvisorio = file.with_extension("tmp");
        fs::write(&provvisorio, serde_json::to_string_pretty(self)?)?;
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

    /// Un file salvato prima della vibrazione deve tenere tutte le scelte.
    #[test]
    fn si_leggono_le_impostazioni_vecchie() {
        let vecchio = r#"{"standard":null,"regole":[{"quando":"Missile","attiva":true,"colore":[3,0,1],"effetto":"Veloce",
            "alterna":[0,0,0],"soglia":0.0,"durata":0.5}],"led":[["Add",2]],"esclusi":[17297]}"#;
        let mut c: Config = serde_json::from_str(vecchio).unwrap();
        c.sistema();
        assert_eq!((c.regole[0].quando, c.regole[0].colore), (Missile, Colore(3, 0, 1)));
        assert_eq!((c.regole[0].vibrazione, c.regole[0].forza), (Vibrazione::No, 60));
        assert_eq!((c.regole.len(), &c.led[..], &c.esclusi[..]), (30, &[(Scheda::Add, 2)][..], &[17297][..]));
    }
}
