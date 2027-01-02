//! Che cosa sta succedendo, detto in parole semplici: luci di ogni dispositivo, primi passi, problemi.
use super::{AltraLuce, Pagina};
use crate::{
    Condiviso, Gioco, Joystick, Tipo,
    aggiornamento::Fase,
    config::{Colore, Condizione, Config, Controller, Led, Regola, SPENTO, Scheda},
    disegni::Disegno,
    gioco::{RIGHE, Telemetria},
    hue,
    logitech::Logitech,
    miboxer, openrgb,
    reazioni::Luce,
    regole, sc,
    stile::*,
    striscia::{self, Linea},
};
use eframe::egui::Color32;

/// Una fotografia di quello che stanno facendo gli altri thread, presa a ogni giro.
pub struct Vista {
    pub attiva: Option<Condizione>,
    pub in_prova: Option<Regola>,
    /// La prova riguarda le luci in sé, non una situazione.
    pub prova_grezza: bool,
    /// A che punto è il lampeggio.
    pub passo: usize,
    pub gioco: Gioco,
    pub telemetria: Telemetria,
    pub joystick: Vec<Joystick>,
    pub wifi: Linea,
    pub usb: Linea,
    pub miboxer: Linea,
    pub scheda: Option<striscia::Scheda>,
    pub openrgb: openrgb::Collegamento,
    pub programma_openrgb: openrgb::programma::Fase,
    pub hue: hue::Collegamento,
    pub errore_led: Option<String>,
    pub frame: Option<sc::TelemetryStreamResponse>,
    pub aggiornamento: Fase,
    pub trova: Option<Led>,
    pub pausa: bool,
}

impl Vista {
    pub fn guarda(condiviso: &Condiviso) -> Vista {
        let s = condiviso.lock().unwrap();
        let mut joystick = s.joystick.clone();
        // Prima i joystick, il sinistro a sinistra come sulla scrivania, poi i pannelli.
        joystick.sort_by_key(|j| (j.tipo.a_tasti(), lato(&j.nome) != Some(false)));
        Vista {
            attiva: s.attiva,
            in_prova: s.prova.as_ref().map(|p| p.0.clone()),
            prova_grezza: s.prova.is_some() && s.prova_grezza,
            passo: s.passo,
            gioco: s.gioco.clone(),
            telemetria: s.telemetria.clone(),
            joystick,
            wifi: s.collegamenti.wifi.clone(),
            usb: s.collegamenti.usb.clone(),
            miboxer: s.collegamenti.miboxer.clone(),
            scheda: s.collegamenti.scheda,
            openrgb: s.openrgb.clone(),
            programma_openrgb: s.programma_openrgb.clone(),
            hue: s.hue.clone(),
            errore_led: s.errore_led.clone(),
            frame: s.frame.clone(),
            aggiornamento: s.aggiornamento.clone(),
            trova: s.trova.map(|t| t.0),
            pausa: s.pausa,
        }
    }

    /// La situazione in prova o, se non ce n'è, quella in corso.
    fn regola<'a>(&'a self, c: &'a Config) -> Option<&'a Regola> {
        self.in_prova.as_ref().or_else(|| c.regole.iter().find(|r| Some(r.quando) == self.attiva))
    }

    /// Il colore che il gioco dà a una luce, None = quello che mostra quando non succede niente.
    pub fn evento_per(&self, c: &Config, luce: &Luce) -> Option<Colore> {
        self.evento_a(c, luce, self.passo)
    }

    /// Il colore della nave, se questa luce lo prende.
    fn della_nave(&self, c: &Config, luce: &Luce) -> Option<Colore> {
        c.colore_nave(luce, self.in_gioco().filter(|_| !self.pausa))
    }

    /// Quello che decide il gioco: la situazione o, se non succede niente, la nave.
    pub fn colore_per(&self, c: &Config, luce: &Luce) -> Option<Colore> {
        self.evento_per(c, luce).or_else(|| self.della_nave(c, luce))
    }

    fn evento_a(&self, c: &Config, luce: &Luce, passo: usize) -> Option<Colore> {
        let regola = self.regola(c).filter(|_| !self.pausa)?;
        c.reagisci(luce, regola, passo, self.prova_grezza)
    }

    pub fn collegato(&self) -> bool {
        matches!(self.gioco, Gioco::Collegato | Gioco::Simulatore)
    }

    /// I dati del gioco, solo quando si sta giocando.
    pub fn in_gioco(&self) -> Option<&sc::TelemetryStreamResponse> {
        self.frame.as_ref().filter(|f| self.collegato() && regole::in_gioco(f))
    }

    pub fn strip_collegata(&self, c: &Config) -> bool {
        match c.striscia.controller {
            Controller::Esp32 => self.scheda.is_some(),
            Controller::Miboxer => self.miboxer.dove.is_some(),
        }
    }

    /// Il titolo grande in alto.
    pub fn titolo(&self) -> String {
        if self.pausa {
            return "In pausa".into();
        }
        if self.trova.is_some() {
            return "Ricerca dei LED".into();
        }
        if self.prova_grezza {
            return "Prova delle luci".into();
        }
        if let Some(r) = &self.in_prova {
            return format!("Prova: {}", r.quando.nome());
        }
        match (&self.gioco, self.attiva) {
            (_, Some(c)) => c.nome().into(),
            _ if self.in_gioco().is_some() => "Tutto tranquillo".into(),
            (Gioco::Collegato | Gioco::Simulatore, _) => "Nei menu".into(),
            (Gioco::Spento, _) => "In attesa di Star Citizen".into(),
            _ => "Star Citizen non collegato".into(),
        }
    }

    /// La riga sotto al titolo.
    pub fn sottotitolo(&self, c: &Config, pagina: Pagina) -> (Color32, String) {
        if self.pausa {
            return (GIALLO, "Dispositivi e strip sono liberi per altri programmi".into());
        }
        let usati = self.joystick.iter().filter(|j| usa(c, j)).count();
        let quanti = match usati {
            0 => "nessun dispositivo in uso".to_string(),
            1 => "1 dispositivo in uso".into(),
            n => format!("{n} dispositivi in uso"),
        };
        match self.gioco {
            Gioco::Collegato => (VERDE, format!("Star Citizen collegato, {quanti}")),
            Gioco::Simulatore => (GIALLO, format!("Simulatore collegato, {quanti}")),
            Gioco::Spento => (TENUE, maiuscola(&quanti)),
            _ if pagina == Pagina::Inizio => (ROSSO, "Qui sotto trovi come rimediare".into()),
            _ => (ROSSO, "Guarda in Inizio come rimediare".into()),
        }
    }
}

fn maiuscola(testo: &str) -> String {
    let mut c = testo.chars();
    c.next().map_or(String::new(), |p| p.to_uppercase().chain(c).collect())
}

pub fn usa(c: &Config, j: &Joystick) -> bool {
    c.usa(j.pid, j.tipo.da_scegliere())
}

/// Il colore che si vede adesso su un dispositivo, None = non lo decide StickPulse.
pub fn luce(c: &Config, v: &Vista, j: &Joystick) -> Option<Color32> {
    if v.pausa || !usa(c, j) {
        return None;
    }
    let mia = Luce::Joystick(j.pid);
    let evento = v.evento_per(c, &mia);
    match j.tipo {
        Tipo::Virpil if v.trova.is_some() => Some(Color32::WHITE),
        Tipo::Virpil => v.colore_per(c, &mia).or_else(|| c.led.iter().find_map(|l| c.a_riposo(j.pid, *l))).map(schermo),
        Tipo::Vkb => {
            let riposo = || c.luci_vkb(j.pid).iter().find_map(|n| c.a_riposo(j.pid, (Scheda::OnBoard, *n)));
            Some(schermo(v.colore_per(c, &mia).or_else(riposo).unwrap_or(c.riposo_vkb)))
        }
        Tipo::Ursa => {
            let forza = |c: Colore| c.0.max(c.1).max(c.2).min(3) as f32 / 3.0;
            let quanto = match (v.evento_a(c, &mia, 0), evento) {
                // Due colori ugualmente forti sulla luce bianca sono acceso e spento.
                (Some(primo), Some(e)) if e != primo && forza(e) == forza(primo) => 0.0,
                (_, Some(e)) => forza(e),
                _ => c.luce_ursa as f32 / 100.0,
            };
            Some(Color32::from_rgb(10, 11, 12).lerp_to_gamma(Color32::WHITE, quanto))
        }
        Tipo::PannelloVirpil | Tipo::Logitech(_) => c.tasti.iter().filter(|t| t.pid == j.pid).find_map(|t| {
            let vale = |r: &&Regola| match &v.in_prova {
                Some(p) => p.quando == r.quando,
                None => v.in_gioco().is_some_and(|f| regole::vera(r.quando, f, r.soglia)),
            };
            let colore = t.situazioni.iter().find(vale).map(|r| r.colore).or(t.riposo)?;
            (colore != SPENTO).then(|| schermo(j.tipo.logitech().map_or(colore, |l| l.adatta(colore))))
        }),
    }
}

/// Il colore della strip, None = spenta o non collegata.
pub fn luce_strip(c: &Config, v: &Vista) -> Option<Color32> {
    let accesa = c.striscia.attiva && !v.pausa && v.strip_collegata(c);
    accesa.then(|| schermo(v.colore_per(c, &Luce::Strip).unwrap_or(c.striscia.riposo)))
}

/// Il colore di una luce qualsiasi, None = non lo decide StickPulse.
pub fn luce_di(c: &Config, v: &Vista, quale: &Luce) -> Option<Color32> {
    let riposo = match quale {
        Luce::Joystick(pid) => return v.joystick.iter().find(|j| j.pid == *pid).and_then(|j| luce(c, v, j)),
        Luce::Strip => return luce_strip(c, v),
        Luce::Hue => v.hue.dove.as_ref().map(|_| c.hue.riposo)?,
        // Con un colore per LED non ce n'è uno solo da mostrare.
        Luce::Pc(nome) => c.standard.filter(|_| c.openrgb.personale(nome).is_none()),
    };
    v.colore_per(c, quale).or(riposo).filter(|_| !v.pausa).map(schermo)
}

/// Che cosa mostra un dispositivo, in parole.
pub fn mostra(c: &Config, v: &Vista, j: &Joystick) -> String {
    if !usa(c, j) {
        let vkb = "Spento. Se lo accendi perde i colori del profilo finché non lo ricolleghi";
        return if j.tipo == Tipo::Vkb { vkb } else { "Spento: StickPulse non lo tocca" }.into();
    }
    if v.pausa {
        return "In pausa, libero per altri programmi".into();
    }
    if j.tipo.a_tasti() {
        return match c.tasti.iter().filter(|t| t.pid == j.pid).count() {
            0 => "Nessuna luce scelta: aprilo per cominciare".into(),
            1 => "1 luce scelta".into(),
            n => format!("{n} luci scelte"),
        };
    }
    if v.trova.is_some() && j.tipo == Tipo::Virpil {
        return "Un LED lampeggia".into();
    }
    if v.prova_grezza {
        return "In prova".into();
    }
    if v.evento_per(c, &Luce::Joystick(j.pid)).is_some()
        && let Some(r) = v.regola(c)
    {
        return r.quando.nome().into();
    }
    if j.tipo != Tipo::Ursa && v.della_nave(c, &Luce::Joystick(j.pid)).is_some() {
        return "Colore della nave".into();
    }
    match j.tipo {
        Tipo::Virpil | Tipo::Vkb if c.personale(j.pid).is_some_and(|p| !p.colori.is_empty()) => "I tuoi colori".into(),
        Tipo::Vkb => "Colore di riposo".into(),
        Tipo::Ursa => format!("Luce al {}%", c.luce_ursa),
        _ if c.standard.is_some() => "Colore scelto da te".into(),
        _ => "Colori del profilo VIRPIL".into(),
    }
}

/// Se il nome del prodotto dice da che lato va.
fn lato(nome: &str) -> Option<bool> {
    parole(nome).find_map(|p| match p.to_lowercase().as_str() {
        "right" | "r" => Some(true),
        "left" | "l" => Some(false),
        _ => None,
    })
}

pub fn disegno(j: &Joystick) -> Disegno {
    let destro = lato(&j.nome).unwrap_or(true);
    match j.tipo {
        Tipo::Virpil => Disegno::Virpil { destro },
        Tipo::Ursa => Disegno::Ursa { destro },
        Tipo::Vkb => Disegno::Vkb { destro },
        Tipo::PannelloVirpil => Disegno::Pannello,
        Tipo::Logitech(Logitech::Switch) => Disegno::SwitchPanel,
        Tipo::Logitech(Logitech::Multi) => Disegno::MultiPanel,
    }
}

/// Le parole del nome. Qualcuno scrive il lato attaccato: "L-VPC".
fn parole(nome: &str) -> impl Iterator<Item = &str> {
    nome.split_whitespace().flat_map(|p| match p.split_once('-') {
        Some((l, resto)) if ["l", "r", "left", "right"].contains(&l.to_lowercase().as_str()) => vec![l, resto],
        _ => vec![p],
    })
}

/// Da "RIGHT VPC Stick MT-50CM3" a "VIRPIL MT-50CM3 destro".
pub fn nome_umano(tipo: Tipo, nome: &str) -> String {
    if let Some(l) = tipo.logitech() {
        return if l == Logitech::Switch { "Logitech Switch Panel" } else { "Logitech Multi Panel" }.into();
    }
    // Le parole che nel nome dato dal costruttore non aiutano.
    const SUPERFLUE: [&str; 24] = [
        "right", "left", "r", "l", "vpc", "virpil", "controls", "stick", "joystick", "control", "panel", "throttle", "winctrl", "winwing", "ursa",
        "minor", "vkb", "vkbsim", "vkb-sim", "sim", "©", "(c)", "alex", "oz",
    ];
    let manetta = nome.to_lowercase().contains("throttle");
    let resto: Vec<&str> = parole(nome)
        .filter(|p| !SUPERFLUE.contains(&p.to_lowercase().as_str()))
        // L'anno, che alcuni VKB hanno nel nome.
        .filter(|p| !(tipo == Tipo::Vkb && p.len() == 4 && p.starts_with("20") && p.parse::<u16>().is_ok()))
        .map(|p| p.trim_start_matches('#'))
        .collect();
    let marca = match tipo {
        Tipo::PannelloVirpil => "Pannello VIRPIL",
        Tipo::Virpil if manetta => "Manetta VIRPIL",
        Tipo::Ursa => "Ursa Minor",
        Tipo::Vkb => "VKB",
        _ => "VIRPIL",
    };
    let lato = lato(nome).filter(|_| tipo != Tipo::PannelloVirpil).map(|d| if d { "destro" } else { "sinistro" });
    [&[marca][..], &resto, lato.as_slice()].concat().join(" ")
}

/// Dove porta un bottone che risolve qualcosa.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Azione {
    Vai(Pagina),
    Luci(AltraLuce),
    Apri(u16),
    CercaLed,
    /// La telemetria, nello user.cfg del gioco.
    Accendi,
}

pub struct Passo {
    pub fatto: bool,
    pub titolo: &'static str,
    pub spiega: String,
    pub bottone: Option<(&'static str, Azione)>,
}

pub struct Problema {
    pub testo: String,
    pub rimedio: String,
    /// Il messaggio tecnico, per chi deve segnalarlo.
    pub dettaglio: Option<String>,
    pub bottone: Option<(&'static str, Azione)>,
}

/// I primi passi, nell'ordine in cui si fanno.
pub fn passi(c: &Config, v: &Vista) -> [Passo; 3] {
    let usati: Vec<&Joystick> = v.joystick.iter().filter(|j| usa(c, j)).collect();
    let fatto = |titolo, spiega: String| Passo { fatto: true, titolo, spiega, bottone: None };
    let manca = |titolo, spiega: &str, bottone| Passo { fatto: false, titolo, spiega: spiega.into(), bottone };

    let titolo = "Collega un dispositivo";
    let dispositivo = match (usati.first(), v.joystick.first()) {
        (Some(j), _) if usati.len() == 1 => fatto(titolo, nome_umano(j.tipo, &j.nome)),
        (Some(_), _) => fatto(titolo, format!("{} in uso", usati.len())),
        (_, Some(j)) => manca(
            titolo,
            &format!("{} è collegato ma spento in StickPulse: accendilo.", nome_umano(j.tipo, &j.nome)),
            Some(("Apri dispositivo", Azione::Apri(j.pid))),
        ),
        _ if c.striscia.attiva => fatto(titolo, "Strip LED".into()),
        _ if c.openrgb.attivo => fatto(titolo, "Tastiera, mouse e PC".into()),
        _ if c.hue.attivo => fatto(titolo, "Philips Hue".into()),
        _ => manca(titolo, "Attacca il joystick o il pannello al PC: viene trovato da solo.", Some(("Vedi quali funzionano", Azione::Vai(Pagina::Dispositivi)))),
    };

    let titolo = "Scegli le luci";
    let virpil = usati.iter().any(|j| j.tipo == Tipo::Virpil);
    let pannello = usati.iter().find(|j| j.tipo.a_tasti());
    // Con un joystick già pronto i pannelli sono un di più.
    let solo_pannelli = usati.iter().all(|j| j.tipo.a_tasti());
    let luci = if !dispositivo.fatto {
        manca(titolo, "Dopo aver collegato un dispositivo.", None)
    } else if virpil && (!c.led_visti || c.led.is_empty()) {
        manca(titolo, "I LED lampeggiano uno alla volta e tu dici quali vedi.", Some(("Cerca i LED", Azione::CercaLed)))
    } else if let Some(p) = pannello.filter(|p| solo_pannelli && !c.tasti.iter().any(|t| t.pid == p.pid)) {
        manca(titolo, "Scegli quali tasti del pannello devono colorarsi.", Some(("Scegli i tasti", Azione::Apri(p.pid))))
    } else {
        fatto(titolo, "Pronte".into())
    };

    let titolo = "Accendi la telemetria del gioco";
    let gioco = match problema_gioco(&v.gioco).or_else(|| problema_telemetria(c, v)) {
        // Se una volta ha funzionato è un problema di adesso, non un passo da rifare.
        Some(p) if !c.gioco_visto => Passo { fatto: false, titolo, spiega: p.rimedio, bottone: p.bottone },
        _ if c.gioco_visto || v.gioco == Gioco::Collegato => fatto(titolo, "Star Citizen si collega da solo".into()),
        _ if v.telemetria.versioni.is_empty() => manca(
            titolo,
            "Non trovo Star Citizen su questo PC: indica dov'è la cartella StarCitizen.",
            Some(("Indica la cartella", Azione::Vai(Pagina::Impostazioni))),
        ),
        _ => manca(titolo, "Apri Star Citizen e attiva Game Telemetry in Opzioni, Comms, FOIP, VR & Head Tracking. Poi entra in gioco.", None),
    };
    [dispositivo, luci, gioco]
}

fn problema_gioco(g: &Gioco) -> Option<Problema> {
    let p = |testo: &str, rimedio: &str, dettaglio, bottone| {
        Some(Problema { testo: testo.into(), rimedio: rimedio.into(), dettaglio, bottone })
    };
    let cartella = Some(("Indica la cartella", Azione::Vai(Pagina::Impostazioni)));
    match g {
        Gioco::Spento | Gioco::Collegato | Gioco::Simulatore => None,
        Gioco::SenzaCartella => p(
            "Non trovo la cartella di Star Citizen",
            "Indica dov'è la cartella StarCitizen: serve per collegarsi al gioco.",
            None,
            cartella,
        ),
        Gioco::SenzaPassphrase => p(
            "Game Telemetry non è attiva",
            "In Star Citizen apri Opzioni, Comms, FOIP, VR & Head Tracking e attiva Game Telemetry.",
            None,
            None,
        ),
        Gioco::PassphraseSbagliata => p(
            "Star Citizen rifiuta il collegamento",
            "Spegni e riaccendi Game Telemetry nelle opzioni del gioco. StickPulse riprova da solo.",
            None,
            None,
        ),
        Gioco::Errore(e) => p(
            "Il collegamento con Star Citizen si è interrotto",
            "StickPulse riprova da solo. Se non passa, riavvia il gioco.",
            Some(e.clone()),
            None,
        ),
    }
}

/// Perché il gioco non può mandare dati, prima ancora di collegarsi.
fn problema_telemetria(c: &Config, v: &Vista) -> Option<Problema> {
    let t = &v.telemetria;
    if v.gioco != Gioco::Spento {
        return None;
    }
    if let Some(e) = t.errore.as_ref().filter(|_| c.accendi_telemetria && t.spenta()) {
        return Some(Problema {
            testo: "Non riesco ad accendere la telemetria del gioco".into(),
            rimedio: format!("Aggiungi a mano queste due righe al file user.cfg, nella cartella del gioco: {} = 1 e {} = 1", RIGHE[0], RIGHE[1]),
            dettaglio: Some(e.clone()),
            bottone: None,
        });
    }
    if t.da_riaprire {
        return Some(Problema {
            testo: "Riapri Star Citizen".into(),
            rimedio: "La telemetria è accesa, ma il gioco se ne accorge solo quando parte: chiudilo e riaprilo.".into(),
            dettaglio: None,
            bottone: None,
        });
    }
    (!c.accendi_telemetria && t.spenta()).then(|| Problema {
        testo: "La telemetria del gioco è spenta".into(),
        rimedio: "Senza, Star Citizen non manda dati. StickPulse può accenderla da solo: aggiunge due righe al file user.cfg del gioco.".into(),
        dettaglio: None,
        bottone: Some(("Accendila", Azione::Accendi)),
    })
}

/// Quello che non va adesso e come si rimedia, dal più importante.
pub fn problemi(c: &Config, v: &Vista) -> Vec<Problema> {
    if v.pausa {
        return vec![];
    }
    // Finché ci sono i primi passi, del gioco parlano loro.
    // La telemetria spenta è un problema solo se il gioco è aperto e non si fa sentire.
    let muto = || problema_telemetria(c, v).filter(|_| v.telemetria.aperto || v.telemetria.da_riaprire);
    let mut p: Vec<Problema> = problema_gioco(&v.gioco).or_else(muto).filter(|_| c.gioco_visto).into_iter().collect();
    if let Some(e) = &v.errore_led {
        p.push(Problema {
            testo: "Un dispositivo non risponde".into(),
            rimedio: "Chiudi gli altri programmi che lo usano, per esempio il suo configuratore. Se non basta, scollegalo e ricollegalo.".into(),
            dettaglio: Some(e.clone()),
            bottone: None,
        });
    }
    if c.striscia.attiva && !v.strip_collegata(c) {
        let miboxer = c.striscia.controller == Controller::Miboxer;
        let rimedio = if miboxer && !miboxer::chiave_presente() {
            "Manca la chiave del controller MiBoxer: si legge una volta sola."
        } else if miboxer {
            "Controlla che il controller sia acceso e nella stessa rete del PC, e chiudi Smart Life sul telefono."
        } else {
            "Controlla che la scheda sia accesa. Se è la prima volta collega il cavo USB."
        };
        p.push(Problema {
            testo: "La strip LED non è collegata".into(),
            rimedio: rimedio.into(),
            dettaglio: None,
            bottone: Some(("Apri Strip LED", Azione::Luci(AltraLuce::Strip))),
        });
    }
    use openrgb::programma::Fase as Programma;
    let (rimedio, dettaglio) = match &v.programma_openrgb {
        // Ci sta già pensando StickPulse.
        Programma::Cerco | Programma::Avvio | Programma::Scarico => ("", None),
        Programma::Manca => ("Serve OpenRGB: StickPulse lo scarica e lo usa da solo.", None),
        Programma::SenzaServer => ("OpenRGB è già aperto: chiudilo, e ci pensa StickPulse.", None),
        Programma::SenzaVisualC => ("Manca Microsoft Visual C++, che serve a OpenRGB.", None),
        Programma::Errore(e) => ("OpenRGB non funziona: prova a scaricarlo di nuovo.", Some(e.clone())),
    };
    if c.openrgb.attivo && !v.openrgb.aperto && !rimedio.is_empty() {
        p.push(Problema {
            testo: "Tastiera, mouse e PC non sono collegati".into(),
            rimedio: rimedio.into(),
            dettaglio,
            bottone: Some(("Apri la scheda", Azione::Luci(AltraLuce::OpenRgb))),
        });
    }
    if c.hue.attivo && v.hue.dove.is_none() {
        let rimedio = if v.hue.associato {
            "Controlla che il bridge sia acceso e nella stessa rete del PC."
        } else {
            "Il bridge va collegato una volta, premendo il suo pulsante."
        };
        p.push(Problema {
            testo: "Le luci Philips Hue non sono collegate".into(),
            rimedio: rimedio.into(),
            dettaglio: v.hue.errore.clone(),
            bottone: Some(("Apri Philips Hue", Azione::Luci(AltraLuce::Hue))),
        });
    }
    p
}
