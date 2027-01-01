//! Le luci Philips Hue, comandate nella rete di casa attraverso il loro bridge (API CLIP v2).
//!
//! Il bridge dà una chiave solo a chi gliela chiede mentre qualcuno preme il suo pulsante: si fa una volta sola e
//! la chiave resta in %APPDATA%\StickPulse\hue.json. Le Hue non reggono i lampeggi (circa un cambio al secondo per stanza),
//! quindi ogni situazione mostra il suo colore fisso, e quando finisce le luci tornano com'erano.
use crate::{
    Condiviso,
    config::{Colore, Config, SPENTO, Striscia},
    miboxer, reazioni, striscia,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs, io,
    net::{IpAddr, Ipv4Addr, UdpSocket},
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};
use ureq::{
    Agent,
    tls::{TlsConfig, TlsProvider},
};

const PASSO: Duration = Duration::from_millis(50);
/// Più spesso di così il bridge scarta i comandi alle stanze.
const TRA_CAMBI: Duration = Duration::from_secs(1);
/// Tra due situazioni vicine non si rimettono le luci com'erano.
const CALMA: Duration = Duration::from_millis(1500);
/// Il bridge accetta circa dieci comandi al secondo per le singole luci.
const TRA_LUCI: Duration = Duration::from_millis(60);
/// Ogni tanto si rilegge l'elenco delle stanze: dice anche se il bridge c'è ancora.
const CONTROLLO: Duration = Duration::from_secs(10);
/// Oltre questo tempo, uscendo, si lascia perdere.
const USCITA: Duration = Duration::from_secs(3);

/// Una stanza o una zona del bridge.
#[derive(Clone, PartialEq, Debug)]
pub struct Area {
    pub id: String,
    pub nome: String,
}

/// La parte di `Stato` che riguarda le Hue.
#[derive(Clone, Default)]
pub struct Collegamento {
    /// L'indirizzo del bridge, quando risponde e ci riconosce.
    pub dove: Option<String>,
    pub errore: Option<String>,
    /// C'è una chiave salvata. Se manca va premuto il pulsante sul bridge.
    pub associato: bool,
    pub aree: Vec<Area>,
    /// Chiesto dalla finestra: fino a quest'ora si aspetta che l'utente prema il pulsante sul bridge.
    pub abbina: Option<Instant>,
}

/// Quello che resta in hue.json.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
struct Accesso {
    ip: Ipv4Addr,
    /// Il numero di serie del bridge, per ritrovarlo se cambia indirizzo.
    id: String,
    chiave: String,
}

#[derive(PartialEq, Debug)]
enum Guasto {
    /// Il bridge non accetta più la nostra chiave.
    Rifiutata,
    Rete(String),
}

/// Dove stanno la chiave e il bridge. Nelle prove sono un file provvisorio e un server finto.
struct Casa {
    file: PathBuf,
    finto: Option<String>,
    agente: Agent,
}

impl Casa {
    fn nuova(file: PathBuf, finto: Option<String>) -> Casa {
        // Il certificato del bridge è firmato da lui stesso e intestato al suo numero di serie: Windows non può verificarlo.
        // Questo agente parla solo con l'indirizzo del bridge, nella rete di casa.
        let tls = TlsConfig::builder().provider(TlsProvider::NativeTls).disable_verification(true).build();
        let agente = Agent::config_builder()
            .tls_config(tls)
            .http_status_as_error(false)
            .max_redirects(0)
            .proxy(None)
            .timeout_connect(Some(Duration::from_secs(1)))
            .timeout_global(Some(Duration::from_secs(2)))
            .build()
            .into();
        Casa { file, finto, agente }
    }

    fn base(&self, ip: Ipv4Addr) -> String {
        self.finto.clone().unwrap_or_else(|| format!("https://{ip}"))
    }

    fn leggi(&self) -> Option<Accesso> {
        serde_json::from_slice(&fs::read(&self.file).ok()?).ok()
    }

    fn salva(&self, a: &Accesso) -> io::Result<()> {
        if let Some(cartella) = self.file.parent() {
            fs::create_dir_all(cartella)?;
        }
        let provvisorio = self.file.with_extension("tmp");
        fs::write(&provvisorio, serde_json::to_string_pretty(a)?)?;
        fs::rename(provvisorio, &self.file)
    }

    /// Il numero di serie, se a quell'indirizzo c'è davvero un bridge. Per leggerlo non serve la chiave.
    fn chi_e(&self, ip: Ipv4Addr) -> Option<String> {
        let mut r = self.agente.get(format!("{}/api/config", self.base(ip))).call().ok()?;
        let v: Value = serde_json::from_slice(&r.body_mut().read_to_vec().ok()?).ok()?;
        v["bridgeid"].as_str().filter(|i| !i.is_empty()).map(str::to_uppercase)
    }

    /// Il bridge scritto a mano o quello che risponde nella rete di casa. Con `id` va bene solo quello.
    fn cerca(&self, a_mano: &str, id: Option<&str>) -> Result<(Ipv4Addr, String), String> {
        let giusto = |ip: Ipv4Addr| self.chi_e(ip).filter(|i| id.is_none_or(|id| id == i)).map(|i| (ip, i));
        if !a_mano.is_empty() {
            let ip = a_mano.parse().map_err(|_| format!("{a_mano} non è un indirizzo IP"))?;
            return giusto(ip).ok_or(format!("A {ip} non risponde nessun bridge Hue"));
        }
        let vicini = if self.finto.is_some() { vec![Ipv4Addr::LOCALHOST] } else { chiama().unwrap_or_default() };
        vicini.into_iter().find_map(giusto).ok_or("Bridge Hue non trovato: è acceso e nella stessa rete?".into())
    }

    /// Chiede la chiave. None = il pulsante non è ancora stato premuto.
    fn chiedi_chiave(&self, ip: Ipv4Addr) -> Result<Option<String>, String> {
        let dati = json!({ "devicetype": "stickpulse#pc", "generateclientkey": true }).to_string();
        let r = self.agente.post(format!("{}/api", self.base(ip))).header("Content-Type", "application/json").send(&dati);
        let testo = r.and_then(|mut r| r.body_mut().read_to_vec()).map_err(|e| format!("{ip}: {e}"))?;
        let v: Value = serde_json::from_slice(&testo).unwrap_or_default();
        if let Some(chiave) = v[0]["success"]["username"].as_str() {
            return Ok(Some(chiave.into()));
        }
        match (v[0]["error"]["type"].as_i64(), v[0]["error"]["description"].as_str()) {
            (Some(101), _) => Ok(None),
            (_, Some(d)) => Err(format!("Il bridge rifiuta: {d}")),
            _ => Err("Il bridge ha dato una risposta che non si capisce".into()),
        }
    }
}

/// "Chi è un bridge Hue?", in mDNS. Il bit più alto della classe chiede di rispondere solo a noi.
fn domanda() -> Vec<u8> {
    let mut p = vec![0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    for parte in ["_hue", "_tcp", "local"] {
        p.push(parte.len() as u8);
        p.extend(parte.as_bytes());
    }
    p.extend([0, 0, 12, 0x80, 1]);
    p
}

fn e_una_risposta(p: &[u8]) -> bool {
    p.len() > 12 && p[2] & 0x80 != 0 && p.windows(5).any(|w| w.eq_ignore_ascii_case(b"\x04_hue"))
}

/// Gli indirizzi di chi risponde. Resta tutto nella rete di casa.
fn chiama() -> io::Result<Vec<Ipv4Addr>> {
    let s = UdpSocket::bind((miboxer::mio_ip().unwrap_or(Ipv4Addr::UNSPECIFIED), 0))?;
    s.set_read_timeout(Some(Duration::from_millis(100)))?;
    let mut trovati = vec![];
    let mut b = [0; 4096];
    for _ in 0..2 {
        s.send_to(&domanda(), (Ipv4Addr::new(224, 0, 0, 251), 5353))?;
        let inizio = Instant::now();
        while inizio.elapsed() < Duration::from_millis(700) {
            if let Ok((n, da)) = s.recv_from(&mut b)
                && let IpAddr::V4(ip) = da.ip()
                && ip.is_private()
                && e_una_risposta(&b[..n])
                && !trovati.contains(&ip)
            {
                trovati.push(ip);
            }
        }
        if !trovati.is_empty() {
            break;
        }
    }
    Ok(trovati)
}

/// Una stanza o una zona con quello che serve per comandarla.
struct Stanza {
    area: Area,
    /// Il servizio che comanda tutte le sue luci insieme.
    gruppo: String,
    /// Le stanze elencano i dispositivi, le zone le luci.
    membri: Vec<String>,
}

/// Una luce com'era prima della situazione.
#[derive(Clone, PartialEq, Debug)]
struct Luce {
    id: String,
    accesa: bool,
    /// Luminosità, e tinta del bianco o colore.
    aspetto: Value,
}

impl Luce {
    fn da(v: &Value) -> Option<Luce> {
        let mut aspetto = json!({});
        if v["dimming"]["brightness"].is_number() {
            aspetto["dimming"] = json!({ "brightness": v["dimming"]["brightness"] });
        }
        let mirek = &v["color_temperature"]["mirek"];
        if mirek.is_number() && v["color_temperature"]["mirek_valid"] != false {
            aspetto["color_temperature"] = json!({ "mirek": mirek });
        } else if v["color"]["xy"].is_object() {
            aspetto["color"] = json!({ "xy": v["color"]["xy"] });
        }
        Some(Luce { id: v["id"].as_str()?.into(), accesa: v["on"]["on"].as_bool()?, aspetto })
    }
}

/// Il comando per una stanza intera.
fn comando(c: Colore, luminosita: u8) -> Value {
    if c == SPENTO {
        return json!({ "on": { "on": false } });
    }
    let [r, g, b] = striscia::rgb(&Striscia { luminosita: 100, ..Default::default() }, c).map(|v| v as f64 / 255.0);
    let (x, y) = xy(r, g, b);
    let quanto = (r.max(g).max(b) * luminosita.min(100) as f64).max(1.0);
    json!({
        "on": { "on": true },
        "dimming": { "brightness": quanto },
        "color": { "xy": { "x": x, "y": y } },
        "dynamics": { "duration": 0 },
    })
}

/// Il punto del colore nello spazio CIE, quello che usano le Hue. Fuori da quello che una luce sa fare ci pensa il bridge.
fn xy(r: f64, g: f64, b: f64) -> (f64, f64) {
    let x = 0.4124 * r + 0.3576 * g + 0.1805 * b;
    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let z = 0.0193 * r + 0.1192 * g + 0.9505 * b;
    let tondo = |v: f64| (v / (x + y + z) * 10000.0).round() / 10000.0;
    (tondo(x), tondo(y))
}

struct Ponte<'a> {
    agente: &'a Agent,
    base: String,
    chiave: &'a str,
}

impl Ponte<'_> {
    fn esito(r: Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Result<(u16, Vec<u8>), Guasto> {
        let mut r = r.map_err(|e| Guasto::Rete(e.to_string()))?;
        let stato = r.status().as_u16();
        if matches!(stato, 401 | 403) {
            return Err(Guasto::Rifiutata);
        }
        let dati = r.body_mut().read_to_vec().map_err(|e| Guasto::Rete(e.to_string()))?;
        Ok((stato, dati))
    }

    fn leggi(&self, tipo: &str) -> Result<Vec<Value>, Guasto> {
        let url = format!("{}/clip/v2/resource/{tipo}", self.base);
        let (stato, dati) = Self::esito(self.agente.get(url).header("hue-application-key", self.chiave).call())?;
        match serde_json::from_slice::<Value>(&dati).map(|mut v| v["data"].take()) {
            Ok(Value::Array(a)) if stato == 200 => Ok(a),
            _ => Err(Guasto::Rete(format!("il bridge non dà l'elenco ({stato})"))),
        }
    }

    /// Falso se il bridge è troppo occupato e conviene riprovare. Gli altri rifiuti (una luce staccata) non si possono rimediare.
    fn comanda(&self, tipo: &str, id: &str, dati: &Value) -> Result<bool, Guasto> {
        let r = self
            .agente
            .put(format!("{}/clip/v2/resource/{tipo}/{id}", self.base))
            .header("hue-application-key", self.chiave)
            .header("Content-Type", "application/json")
            .send(dati.to_string());
        Self::esito(r).map(|(stato, _)| stato != 429 && stato < 500)
    }

    fn stanze(&self) -> Result<Vec<Stanza>, Guasto> {
        let mut stanze = vec![];
        for v in [self.leggi("room")?, self.leggi("zone")?].concat() {
            let voci = |campo: &str| v[campo].as_array().cloned().unwrap_or_default();
            let gruppo = voci("services").into_iter().find(|s| s["rtype"] == "grouped_light");
            if let (Some(id), Some(gruppo)) = (v["id"].as_str(), gruppo.as_ref().and_then(|g| g["rid"].as_str())) {
                stanze.push(Stanza {
                    area: Area { id: id.into(), nome: v["metadata"]["name"].as_str().unwrap_or("Senza nome").into() },
                    gruppo: gruppo.into(),
                    membri: voci("children").iter().filter_map(|c| c["rid"].as_str().map(String::from)).collect(),
                });
            }
        }
        Ok(stanze)
    }

    /// Come sono adesso le luci di queste stanze.
    fn fotografa(&self, stanze: &[&Stanza]) -> Result<Vec<Luce>, Guasto> {
        let dentro = |v: &Value| {
            let e = |id: &Value| id.as_str().is_some_and(|id| stanze.iter().any(|s| s.membri.iter().any(|m| m == id)));
            e(&v["id"]) || e(&v["owner"]["rid"])
        };
        Ok(self.leggi("light")?.iter().filter(|v| dentro(v)).filter_map(Luce::da).collect())
    }

    fn rimetti(&self, luci: &[Luce], entro: Option<Instant>) -> Result<(), Guasto> {
        for l in luci {
            let mut aspetto = l.aspetto.clone();
            if l.accesa {
                aspetto["on"] = json!({ "on": true });
            }
            let mut comandi = vec![aspetto];
            if !l.accesa {
                // Prima il colore, così alla prossima accensione non è quello della situazione.
                comandi.push(json!({ "on": { "on": false } }));
            }
            for c in comandi {
                for _ in 0..3 {
                    if entro.is_some_and(|e| Instant::now() > e) {
                        return Ok(());
                    }
                    let fatto = self.comanda("light", &l.id, &c)?;
                    thread::sleep(TRA_LUCI);
                    if fatto {
                        break;
                    }
                }
            }
        }
        Ok(())
    }
}

/// Le luci che stiamo usando.
struct Preso {
    prima: Vec<Luce>,
    aree: Vec<String>,
    /// Quello che mostrano: colore e luminosità.
    mostra: Option<(Colore, u8)>,
}

struct Voluto {
    /// Le Hue si usano e il programma non si sta chiudendo.
    attivo: bool,
    esci: bool,
    pausa: bool,
    aree: Vec<String>,
    luminosita: u8,
    colore: Option<Colore>,
}

fn voluto(condiviso: &Condiviso) -> Voluto {
    let s = condiviso.lock().unwrap();
    let c = &s.config.hue;
    let attivo = c.attivo && !s.esci;
    Voluto {
        attivo,
        esci: s.esci,
        pausa: s.pausa,
        aree: c.aree.clone(),
        luminosita: c.luminosita,
        colore: s.colore_per(&reazioni::Luce::Hue).or(c.riposo).filter(|_| attivo && !s.pausa),
    }
}

/// Mostra le situazioni finché le Hue si usano e il bridge risponde. `preso` resta fuori: se cade la rete si rimette tutto dopo.
fn parla(condiviso: &Condiviso, ponte: &Ponte, ip: Ipv4Addr, preso: &mut Option<Preso>) -> Result<(), Guasto> {
    let pubblica = |stanze: &[Stanza]| {
        let aree = stanze.iter().map(|s| s.area.clone()).collect();
        let mut s = condiviso.lock().unwrap();
        s.hue = Collegamento { dove: Some(ip.to_string()), associato: true, aree, ..Default::default() };
    };
    let mut stanze = ponte.stanze()?;
    pubblica(&stanze);
    let mut controllato = Instant::now();
    let mut cambiato: Option<Instant> = None;
    let mut calmo: Option<Instant> = None;
    loop {
        let v = voluto(condiviso);
        let ora = Instant::now();
        if v.colore.is_some() {
            calmo = None;
        }
        let da_calmo = if v.colore.is_none() { ora - *calmo.get_or_insert(ora) } else { Duration::ZERO };
        if let Some(p) = &preso
            && (!v.attivo || v.pausa || p.aree != v.aree || da_calmo >= CALMA)
        {
            ponte.rimetti(&p.prima, v.esci.then(|| ora + USCITA))?;
            *preso = None;
            cambiato = Some(Instant::now());
        }
        if !v.attivo {
            return Ok(());
        }
        let scelte: Vec<&Stanza> = stanze.iter().filter(|s| v.aree.contains(&s.area.id)).collect();
        if let Some(colore) = v.colore
            && !scelte.is_empty()
            && cambiato.is_none_or(|t| t.elapsed() >= TRA_CAMBI)
        {
            if preso.is_none() {
                *preso = Some(Preso { prima: ponte.fotografa(&scelte)?, aree: v.aree.clone(), mostra: None });
            }
            let mostra = Some((colore, v.luminosita));
            if let Some(p) = preso.as_mut().filter(|p| p.mostra != mostra) {
                let dati = comando(colore, v.luminosita);
                let mut tutte = true;
                for s in &scelte {
                    tutte &= ponte.comanda("grouped_light", &s.gruppo, &dati)?;
                }
                p.mostra = mostra.filter(|_| tutte);
                cambiato = Some(Instant::now());
            }
        }
        if preso.is_none() && controllato.elapsed() >= CONTROLLO {
            stanze = ponte.stanze()?;
            pubblica(&stanze);
            controllato = Instant::now();
        }
        thread::sleep(PASSO);
    }
}

static FINITO: AtomicBool = AtomicBool::new(false);

/// Vero quando le luci sono già tornate com'erano.
pub fn finito() -> bool {
    FINITO.load(Ordering::Acquire)
}

pub fn avvia(condiviso: Condiviso) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        lavora(&condiviso, &Casa::nuova(Config::cartella().join("hue.json"), None));
        FINITO.store(true, Ordering::Release);
    })
}

/// Aspetta, ma senza far aspettare chi vuole uscire o smettere.
fn dormi(condiviso: &Condiviso, quanto: Duration) {
    let inizio = Instant::now();
    while inizio.elapsed() < quanto && voluto(condiviso).attivo {
        thread::sleep(PASSO);
    }
}

fn lavora(condiviso: &Condiviso, casa: &Casa) {
    let mut preso = None;
    // La chiave che il bridge ha rifiutato: si riprova solo con una nuova.
    let mut rifiutata: Option<String> = None;
    let mut trovato: Option<(Ipv4Addr, String)> = None;
    loop {
        let v = voluto(condiviso);
        if v.esci {
            return;
        }
        if !v.attivo {
            condiviso.lock().unwrap().hue = Collegamento::default();
            (preso, trovato) = (None, None);
            thread::sleep(Duration::from_millis(100));
            continue;
        }
        let Some(accesso) = casa.leggi().filter(|a| Some(&a.chiave) != rifiutata.as_ref()) else {
            abbina(condiviso, casa, &mut trovato);
            continue;
        };
        let ponte = Ponte { agente: &casa.agente, base: casa.base(accesso.ip), chiave: &accesso.chiave };
        match parla(condiviso, &ponte, accesso.ip, &mut preso) {
            Ok(()) => {}
            Err(Guasto::Rifiutata) => {
                (preso, rifiutata) = (None, Some(accesso.chiave));
                let errore = Some("Il bridge non riconosce più StickPulse: collegalo di nuovo".into());
                condiviso.lock().unwrap().hue = Collegamento { errore, ..Default::default() };
            }
            Err(Guasto::Rete(e)) => {
                if voluto(condiviso).esci {
                    return;
                }
                let errore = Some(format!("{}: {e}", accesso.ip));
                condiviso.lock().unwrap().hue = Collegamento { errore, associato: true, ..Default::default() };
                // Il router può avergli dato un altro indirizzo.
                let a_mano = condiviso.lock().unwrap().config.hue.indirizzo.trim().to_string();
                if let Ok((ip, id)) = casa.cerca(&a_mano, Some(&accesso.id))
                    && ip != accesso.ip
                {
                    let _ = casa.salva(&Accesso { ip, id, ..accesso });
                } else {
                    dormi(condiviso, Duration::from_secs(3));
                }
            }
        }
    }
}

/// Un tentativo di farsi dare la chiave, se l'utente l'ha chiesto.
fn abbina(condiviso: &Condiviso, casa: &Casa, trovato: &mut Option<(Ipv4Addr, String)>) {
    let (fino_a, a_mano) = {
        let mut s = condiviso.lock().unwrap();
        let h = &mut s.hue;
        (h.associato, h.dove) = (false, None);
        h.aree.clear();
        if h.abbina.is_some_and(|t| t <= Instant::now()) {
            h.abbina = None;
            h.errore.get_or_insert("Il pulsante del bridge non è stato premuto in tempo".into());
        }
        (h.abbina, s.config.hue.indirizzo.trim().to_string())
    };
    if fino_a.is_none() {
        *trovato = None;
        thread::sleep(Duration::from_millis(100));
        return;
    }
    let esito = (|| {
        if trovato.is_none() {
            *trovato = Some(casa.cerca(&a_mano, None)?);
        }
        let Some((ip, id)) = trovato.clone() else { return Ok(false) };
        let Some(chiave) = casa.chiedi_chiave(ip)? else { return Ok(false) };
        casa.salva(&Accesso { ip, id, chiave }).map_err(|e| format!("Chiave del bridge non salvata: {e}"))?;
        Ok::<_, String>(true)
    })();
    {
        let mut s = condiviso.lock().unwrap();
        if esito == Ok(true) {
            s.hue.abbina = None;
        }
        s.hue.errore = esito.as_ref().err().cloned();
    }
    if esito.is_err() {
        *trovato = None;
    }
    if esito != Ok(true) {
        dormi(condiviso, Duration::from_secs(1));
    }
}

#[cfg(test)]
mod prove {
    use super::*;
    use crate::{
        Stato,
        config::{Condizione, Effetto, regole_di_partenza},
        reazioni::Reazione,
    };
    use std::{
        io::{Read, Write},
        net::TcpListener,
        sync::{Arc, Mutex, mpsc},
    };

    #[test]
    fn i_colori_diventano_punti() {
        assert_eq!(xy(1.0, 0.0, 0.0), (0.6401, 0.33));
        assert_eq!(xy(0.0, 0.0, 1.0), (0.15, 0.06));
        let (x, y) = xy(1.0, 1.0, 1.0);
        assert!((x - 0.3127).abs() < 0.001 && (y - 0.329).abs() < 0.001);
        assert_eq!(comando(SPENTO, 100), json!({ "on": { "on": false } }));
        assert_eq!(comando(Colore(3, 0, 0), 40)["dimming"]["brightness"], 40.0);
        assert_eq!(comando(Colore(1, 0, 0), 0)["dimming"]["brightness"], 1.0);
    }

    #[test]
    fn la_domanda_e_la_risposta_mdns() {
        let d = domanda();
        assert_eq!(&d[4..6], [0, 1]);
        assert_eq!(&d[12..], b"\x04_hue\x04_tcp\x05local\x00\x00\x0c\x80\x01");
        assert!(!e_una_risposta(&d));
        let mut r = d;
        (r[2], r[7]) = (0x84, 1);
        assert!(e_una_risposta(&r));
        assert!(!e_una_risposta(&r[..12]) && !e_una_risposta(b"\0\0\x84\0\0\0\0\0\0\0\0\0\x05_http\x04_tcp"));
    }

    #[test]
    fn di_una_luce_si_ricorda_quello_che_serve() {
        let mut v = json!({ "id": "a", "on": { "on": true }, "dimming": { "brightness": 50.5, "min_dim_level": 2 },
            "color": { "xy": { "x": 0.4, "y": 0.4 }, "gamut_type": "C" }, "color_temperature": { "mirek": 300, "mirek_valid": true } });
        let bianca = json!({ "dimming": { "brightness": 50.5 }, "color_temperature": { "mirek": 300 } });
        assert_eq!(Luce::da(&v).unwrap(), Luce { id: "a".into(), accesa: true, aspetto: bianca });
        v["color_temperature"] = json!({ "mirek": null, "mirek_valid": false });
        assert_eq!(Luce::da(&v).unwrap().aspetto["color"], json!({ "xy": { "x": 0.4, "y": 0.4 } }));
        // Una presa: solo accesa o spenta.
        assert_eq!(Luce::da(&json!({ "id": "p", "on": { "on": false } })).unwrap().aspetto, json!({}));
    }

    type Comandi = mpsc::Receiver<(String, Value)>;

    /// Un bridge finto: una stanza con due luci (una spenta), una zona con una luce altrui. I PUT arrivano dal canale.
    /// Il pulsante si preme dopo due richieste; `chiavi` sono quelle che accetta.
    fn bridge(chiavi: Arc<Mutex<Vec<&'static str>>>) -> (String, Comandi) {
        let ascolto = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", ascolto.local_addr().unwrap());
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let mut richieste = 0;
            for c in ascolto.incoming() {
                let mut c = c.unwrap();
                let (mut b, mut pezzo) = (vec![], [0; 4096]);
                let (testa, dati) = loop {
                    let n = c.read(&mut pezzo).unwrap();
                    b.extend(&pezzo[..n]);
                    let testo = String::from_utf8_lossy(&b).to_string();
                    if let Some((testa, dati)) = testo.split_once("\r\n\r\n") {
                        let lungo = testa.lines().find_map(|r| r.to_lowercase().strip_prefix("content-length: ")?.parse().ok());
                        if dati.len() >= lungo.unwrap_or(0) {
                            break (testa.to_string(), dati.to_string());
                        }
                    }
                    if n == 0 {
                        break (String::new(), String::new());
                    }
                };
                let mut riga = testa.split(' ');
                let (metodo, dove) = (riga.next().unwrap_or(""), riga.next().unwrap_or(""));
                let chiave = testa.lines().find_map(|r| r.strip_prefix("hue-application-key: "));
                let valida = chiave.is_some_and(|k| chiavi.lock().unwrap().contains(&k));
                let gruppo = |g: &str| json!([{ "rid": g, "rtype": "grouped_light" }]);
                let (stato, corpo) = match (metodo, dove) {
                    ("GET", "/api/config") => (200, json!({ "bridgeid": "ecb5" })),
                    ("POST", "/api") => {
                        richieste += 1;
                        assert_eq!(serde_json::from_str::<Value>(&dati).unwrap()["devicetype"], "stickpulse#pc");
                        match richieste {
                            1 | 2 => (200, json!([{ "error": { "type": 101, "description": "link button not pressed" } }])),
                            _ => (200, json!([{ "success": { "username": "buona", "clientkey": "x" } }])),
                        }
                    }
                    _ if !valida => (403, json!({})),
                    ("GET", "/clip/v2/resource/room") => (200, json!({ "data": [{ "id": "stanza", "metadata": { "name": "Studio" },
                        "children": [{ "rid": "d1", "rtype": "device" }, { "rid": "d2", "rtype": "device" }], "services": gruppo("g1") }] })),
                    ("GET", "/clip/v2/resource/zone") => (200, json!({ "data": [{ "id": "zona", "metadata": { "name": "TV" },
                        "children": [{ "rid": "l3", "rtype": "light" }], "services": gruppo("g2") }] })),
                    ("GET", "/clip/v2/resource/light") => (200, json!({ "data": [
                        { "id": "l1", "owner": { "rid": "d1" }, "on": { "on": true }, "dimming": { "brightness": 70 }, "color_temperature": { "mirek": 366, "mirek_valid": true } },
                        { "id": "l2", "owner": { "rid": "d2" }, "on": { "on": false }, "dimming": { "brightness": 20 }, "color": { "xy": { "x": 0.2, "y": 0.3 } } },
                        { "id": "l3", "owner": { "rid": "d3" }, "on": { "on": true }, "dimming": { "brightness": 10 } }] })),
                    ("PUT", _) => {
                        let _ = tx.send((dove.rsplit("resource/").next().unwrap().into(), serde_json::from_str(&dati).unwrap()));
                        (200, json!({ "data": [], "errors": [] }))
                    }
                    _ => (404, json!({})),
                };
                let corpo = corpo.to_string();
                let _ = write!(c, "HTTP/1.1 {stato} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{corpo}", corpo.len());
            }
        });
        (base, rx)
    }

    fn casa(nome: &str, base: String) -> Casa {
        let cartella = std::env::temp_dir().join(format!("stickpulse-hue-{nome}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&cartella);
        Casa::nuova(cartella.join("hue.json"), Some(base))
    }

    fn acceso(aree: &[&str]) -> Condiviso {
        let mut config = Config::default();
        (config.hue.attivo, config.hue.aree) = (true, aree.iter().map(|a| a.to_string()).collect());
        Stato::nuovo(config)
    }

    fn aspetta(stato: &Condiviso, che: impl Fn(&Collegamento) -> bool) {
        let inizio = Instant::now();
        while !che(&stato.lock().unwrap().hue) {
            assert!(inizio.elapsed() < Duration::from_secs(10), "{:?}", stato.lock().unwrap().hue.errore);
            thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn si_abbina_quando_si_preme_il_pulsante() {
        let chiavi = Arc::new(Mutex::new(vec!["buona"]));
        let (base, _rx) = bridge(chiavi.clone());
        let casa = casa("abbina", base);
        let file = casa.file.clone();
        let stato = acceso(&[]);
        let s = stato.clone();
        let lavoro = thread::spawn(move || lavora(&s, &casa));
        thread::sleep(Duration::from_millis(300));
        // Finché l'utente non lo chiede non si fa niente.
        assert!(!file.exists() && !stato.lock().unwrap().hue.associato);
        stato.lock().unwrap().hue.abbina = Some(Instant::now() + Duration::from_secs(20));
        aspetta(&stato, |h| h.dove.is_some());
        {
            let s = stato.lock().unwrap();
            let nomi: Vec<&str> = s.hue.aree.iter().map(|a| a.nome.as_str()).collect();
            assert!(s.hue.associato && s.hue.abbina.is_none() && s.hue.errore.is_none());
            assert_eq!(nomi, ["Studio", "TV"]);
        }
        let salvato: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        assert_eq!(salvato, json!({ "ip": "127.0.0.1", "id": "ECB5", "chiave": "buona" }));
        stato.lock().unwrap().esci = true;
        lavoro.join().unwrap();
        fs::remove_dir_all(file.parent().unwrap()).unwrap();
    }

    #[test]
    fn una_chiave_rifiutata_si_puo_rifare() {
        let (base, _rx) = bridge(Arc::new(Mutex::new(vec!["buona"])));
        let casa = casa("rifiutata", base);
        let file = casa.file.clone();
        casa.salva(&Accesso { ip: Ipv4Addr::LOCALHOST, id: "ECB5".into(), chiave: "vecchia".into() }).unwrap();
        let stato = acceso(&[]);
        let s = stato.clone();
        let lavoro = thread::spawn(move || lavora(&s, &casa));
        aspetta(&stato, |h| h.errore.as_ref().is_some_and(|e| e.contains("non riconosce")) && !h.associato);
        stato.lock().unwrap().hue.abbina = Some(Instant::now() + Duration::from_secs(20));
        aspetta(&stato, |h| h.associato);
        stato.lock().unwrap().esci = true;
        lavoro.join().unwrap();
        fs::remove_dir_all(file.parent().unwrap()).unwrap();
    }

    #[test]
    fn colora_la_stanza_e_poi_la_rimette() {
        let (base, rx) = bridge(Arc::new(Mutex::new(vec!["buona"])));
        let casa = casa("colora", base);
        let file = casa.file.clone();
        casa.salva(&Accesso { ip: Ipv4Addr::LOCALHOST, id: "ECB5".into(), chiave: "buona".into() }).unwrap();
        let stato = acceso(&["stanza"]);
        let s = stato.clone();
        let lavoro = thread::spawn(move || lavora(&s, &casa));
        aspetta(&stato, |h| h.dove.is_some());
        assert!(rx.recv_timeout(Duration::from_millis(200)).is_err());

        let prossimo = || rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let regola = |quando, colore, effetto| {
            let r = regole_di_partenza().into_iter().find(|r| r.quando == quando).unwrap();
            crate::config::Regola { colore, effetto, alterna: Colore(0, 0, 3), attiva: true, ..r }
        };
        {
            let mut s = stato.lock().unwrap();
            s.config.regole = vec![
                regola(Condizione::Missile, Colore(3, 0, 0), Effetto::Veloce),
                // Spento e poi blu: di fisso resta il blu.
                regola(Condizione::Morto, SPENTO, Effetto::Lento),
            ];
            s.attiva = Some(Condizione::Missile);
        }
        let inizio = Instant::now();
        assert_eq!(prossimo(), ("grouped_light/g1".into(), comando(Colore(3, 0, 0), 100)));
        assert!(inizio.elapsed() < Duration::from_millis(700));
        let primo = Instant::now();
        stato.lock().unwrap().attiva = Some(Condizione::Morto);
        assert_eq!(prossimo().1, comando(Colore(0, 0, 3), 100));
        assert!(primo.elapsed() >= Duration::from_millis(850), "{:?}", primo.elapsed());

        // Quando finisce tornano com'erano, e quella spenta si rispegne.
        let com_era = [
            ("light/l1", json!({ "dimming": { "brightness": 70 }, "color_temperature": { "mirek": 366 }, "on": { "on": true } })),
            ("light/l2", json!({ "dimming": { "brightness": 20 }, "color": { "xy": { "x": 0.2, "y": 0.3 } } })),
            ("light/l2", json!({ "on": { "on": false } })),
        ];
        let rimesse = || {
            for (dove, dati) in &com_era {
                assert_eq!(prossimo(), (dove.to_string(), dati.clone()));
            }
        };
        stato.lock().unwrap().attiva = None;
        rimesse();
        assert!(rx.recv_timeout(Duration::from_millis(300)).is_err());

        // Se smettono di seguire il gioco a situazione in corso tornano com'erano, e riprendendo si ricolorano.
        let segui = |segue| {
            let r = Reazione { segue, ..Reazione::di_partenza(reazioni::Luce::Hue) };
            stato.lock().unwrap().config.imposta_reazione(r);
        };
        stato.lock().unwrap().attiva = Some(Condizione::Missile);
        assert_eq!(prossimo().0, "grouped_light/g1");
        segui(false);
        rimesse();
        assert!(rx.recv_timeout(Duration::from_millis(1200)).is_err());
        segui(true);
        assert_eq!(prossimo().1, comando(Colore(3, 0, 0), 100));
        stato.lock().unwrap().attiva = None;
        rimesse();

        // Uscendo nel mezzo di una situazione non si aspetta.
        stato.lock().unwrap().attiva = Some(Condizione::Missile);
        assert_eq!(prossimo().0, "grouped_light/g1");
        stato.lock().unwrap().esci = true;
        let uscita = Instant::now();
        rimesse();
        lavoro.join().unwrap();
        assert!(uscita.elapsed() < Duration::from_millis(1500));
        assert!(rx.try_recv().is_err());
        fs::remove_dir_all(file.parent().unwrap()).unwrap();
    }

    /// Solo lettura, senza chiave: `cargo test -- --ignored --nocapture bridge_vero`
    #[test]
    #[ignore = "serve un bridge Hue in rete"]
    fn bridge_vero() {
        let inizio = Instant::now();
        let trovato = Casa::nuova(PathBuf::new(), None).cerca("", None);
        println!("{} in {:?}", if trovato.is_ok() { "trovato" } else { "non trovato" }, inizio.elapsed());
        let (ip, id) = trovato.unwrap();
        assert!(ip.is_private() && id.len() == 16);
    }
}
