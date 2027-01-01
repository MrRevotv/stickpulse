//! I controller MiBoxer Wi-Fi (provato con il WL5) comandati nella rete di casa, senza passare da Internet.
//!
//! Usano il protocollo locale Tuya 3.3: JSON cifrato con la chiave del dispositivo (AES-128 ECB) dentro
//! `000055AA ordine comando lunghezza … crc 0000AA55`. Formato: github.com/jasonacox/tinytuya
//! La chiave si legge una volta con strumenti/chiave_miboxer.py e resta in %APPDATA%\StickPulse\miboxer.json.
use crate::{
    Condiviso,
    config::{Chiusura, Config, Controller},
    reazioni::Luce,
    striscia,
};
use aes::{
    Aes128, Block,
    cipher::{BlockCipherDecrypt, BlockCipherEncrypt, KeyInit},
};
use serde_json::{Value, json};
use std::{
    fs, io,
    io::{Read, Write},
    net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, UdpSocket},
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const PORTA: u16 = 6668;
const PASSO: Duration = Duration::from_millis(10);
/// Una domanda ogni tanto tiene aperto il collegamento e dice se il controller c'è ancora.
const DOMANDA: Duration = Duration::from_secs(3);
const MUTO: Duration = Duration::from_secs(10);

/// Se il PC sparisce la strip si spegne da sola: il conto alla rovescia del controller, in secondi, si rinnova di continuo.
/// Il controller ignora un valore uguale a quello di prima, quindi se ne alternano due.
const DA_SOLA: [u32; 2] = [120, 119];
const RINNOVO: Duration = Duration::from_secs(20);

const COMANDA: u32 = 7;
const CHIEDI: u32 = 13;
const VERSIONE: &[u8; 15] = b"3.3\0\0\0\0\0\0\0\0\0\0\0\0";

/// Quello che si rimette a posto alla fine: acceso, modo, bianco, tinta del bianco, colore.
const DA_RIMETTERE: [&str; 5] = ["20", "21", "22", "23", "24"];

struct Chiave {
    id: String,
    aes: Aes128,
    ip: Option<Ipv4Addr>,
}

fn file() -> PathBuf {
    Config::cartella().join("miboxer.json")
}

pub fn chiave_presente() -> bool {
    file().exists()
}

impl Chiave {
    fn leggi() -> Result<Chiave, String> {
        let testo = fs::read_to_string(file()).map_err(|_| "manca la chiave del controller".to_string())?;
        Self::da(&testo).ok_or_else(|| "miboxer.json non è valido: leggi di nuovo la chiave".into())
    }

    fn da(testo: &str) -> Option<Chiave> {
        let v: Value = serde_json::from_str(testo).ok()?;
        Some(Chiave {
            id: v["id"].as_str()?.into(),
            aes: Aes128::new_from_slice(v["chiave"].as_str()?.as_bytes()).ok()?,
            ip: v["ip"].as_str().and_then(|i| i.parse().ok()),
        })
    }

    /// Ricorda l'indirizzo trovato, per non cercarlo ogni volta.
    fn ricorda(ip: Ipv4Addr) {
        let Ok(testo) = fs::read_to_string(file()) else { return };
        let Ok(mut v) = serde_json::from_str::<Value>(&testo) else { return };
        if v["ip"] != json!(ip.to_string()) {
            v["ip"] = json!(ip.to_string());
            let provvisorio = file().with_extension("tmp");
            if fs::write(&provvisorio, format!("{v:#}")).is_ok() {
                let _ = fs::rename(provvisorio, file());
            }
        }
    }

    fn cifra(&self, dati: &[u8]) -> Vec<u8> {
        let manca = 16 - dati.len() % 16;
        let mut d = dati.to_vec();
        d.resize(dati.len() + manca, manca as u8);
        for pezzo in d.chunks_exact_mut(16) {
            let mut b = Block::try_from(&*pezzo).unwrap();
            self.aes.encrypt_block(&mut b);
            pezzo.copy_from_slice(&b);
        }
        d
    }

    fn decifra(&self, dati: &[u8]) -> Option<Vec<u8>> {
        if dati.is_empty() || !dati.len().is_multiple_of(16) {
            return None;
        }
        let mut d = dati.to_vec();
        for pezzo in d.chunks_exact_mut(16) {
            let mut b = Block::try_from(&*pezzo).unwrap();
            self.aes.decrypt_block(&mut b);
            pezzo.copy_from_slice(&b);
        }
        let aggiunti = *d.last()? as usize;
        (1..=16).contains(&aggiunti).then(|| d.truncate(d.len() - aggiunti))?;
        Some(d)
    }

    fn pacchetto(&self, ordine: u32, comando: u32, dati: &[u8]) -> Vec<u8> {
        let cifrati = self.cifra(dati);
        let lungo = (VERSIONE.len() + cifrati.len() + 8) as u32;
        let mut p = [0x55AA, ordine, comando, lungo].map(u32::to_be_bytes).concat();
        p.extend(VERSIONE);
        p.extend(cifrati);
        p.extend(crc32(&p).to_be_bytes());
        p.extend(0xAA55u32.to_be_bytes());
        p
    }

    /// Toglie dal buffer i pacchetti completi: ordine, comando e, se si capisce, il contenuto.
    fn arrivati(&self, buffer: &mut Vec<u8>) -> Vec<(u32, u32, Option<Value>)> {
        let mut trovati = vec![];
        let numero = |b: &[u8], i: usize| u32::from_be_bytes(b[i..i + 4].try_into().unwrap());
        loop {
            let Some(inizio) = buffer.windows(4).position(|w| w == [0, 0, 0x55, 0xAA]) else {
                // Può essere arrivato solo l'inizio del prossimo.
                buffer.drain(..buffer.len().saturating_sub(3));
                return trovati;
            };
            buffer.drain(..inizio);
            if buffer.len() < 16 {
                return trovati;
            }
            let lungo = numero(buffer, 12) as usize;
            if !(8..=4096).contains(&lungo) {
                buffer.drain(..4);
                continue;
            }
            if buffer.len() < 16 + lungo {
                return trovati;
            }
            let p: Vec<u8> = buffer.drain(..16 + lungo).collect();
            let fine = p.len() - 8;
            if crc32(&p[..fine]) != numero(&p, fine) {
                continue;
            }
            let mut dati = &p[16..fine];
            // Davanti può esserci l'esito, e poi la versione.
            if dati.len() >= 4 && dati[..3] == [0; 3] {
                dati = &dati[4..];
            }
            if dati.starts_with(b"3.3") && dati.len() >= VERSIONE.len() {
                dati = &dati[VERSIONE.len()..];
            }
            let contenuto = self.decifra(dati).and_then(|d| serde_json::from_slice(&d).ok());
            trovati.push((numero(&p, 4), numero(&p, 8), contenuto));
        }
    }
}

fn crc32(dati: &[u8]) -> u32 {
    !dati.iter().fold(!0u32, |c, b| (0..8).fold(c ^ *b as u32, |c, _| if c & 1 == 1 { c >> 1 ^ 0xEDB8_8320 } else { c >> 1 }))
}

/// Tinta, saturazione e valore come li vuole il controller, 12 cifre esadecimali.
fn hsv([r, g, b]: [f32; 3]) -> String {
    let (alto, basso) = (r.max(g).max(b), r.min(g).min(b));
    let d = alto - basso;
    let tinta = match () {
        _ if d <= 0.0 => 0.0,
        _ if alto == r => ((g - b) / d).rem_euclid(6.0),
        _ if alto == g => (b - r) / d + 2.0,
        _ => (r - g) / d + 4.0,
    };
    let saturazione = if alto > 0.0 { d / alto } else { 0.0 };
    let n = |v: f32| v.round() as u16;
    format!("{:04x}{:04x}{:04x}", n(tinta * 60.0) % 360, n(saturazione * 1000.0), n(alto / 255.0 * 1000.0))
}

/// Il comando "dal vivo": cambia di netto, senza sfumare.
fn dal_vivo(rgb: [f32; 3]) -> Value {
    json!({ "28": format!("0{}00000000", hsv(rgb)) })
}

/// Quello che serve per rimettere la strip com'era: solo i valori del modo in cui si trovava.
fn com_era(prima: &Value) -> Value {
    let bianco = prima["21"] == "white";
    let serve = |k: &str| match k {
        "22" | "23" => bianco,
        "24" => !bianco,
        _ => true,
    };
    DA_RIMETTERE.iter().filter(|k| serve(k) && !prima[**k].is_null()).map(|k| (k.to_string(), prima[*k].clone())).collect()
}

/// Che cosa mandare quando si smette di usare la strip. Lo zero ferma il conto alla rovescia.
fn alla_fine(chiusura: Chiusura, prima: &Value) -> Value {
    let mut dps = match chiusura {
        Chiusura::Spegni => json!({ "20": false }),
        Chiusura::ComEra => com_era(prima),
    };
    dps["26"] = json!(0);
    dps
}

struct Filo<'a> {
    chiave: &'a Chiave,
    tcp: TcpStream,
    ordine: u32,
    buffer: Vec<u8>,
}

impl<'a> Filo<'a> {
    fn apri(chiave: &'a Chiave, ip: Ipv4Addr) -> io::Result<Filo<'a>> {
        let tcp = TcpStream::connect_timeout(&SocketAddr::from((ip, PORTA)), Duration::from_secs(2))?;
        tcp.set_nodelay(true)?;
        tcp.set_read_timeout(Some(PASSO))?;
        tcp.set_write_timeout(Some(Duration::from_millis(500)))?;
        Ok(Filo { chiave, tcp, ordine: 0, buffer: vec![] })
    }

    fn manda(&mut self, comando: u32, dps: &Value) -> io::Result<u32> {
        self.ordine += 1;
        let t = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs().to_string();
        let testo = json!({ "devId": self.chiave.id, "uid": self.chiave.id, "t": t, "dps": dps }).to_string();
        self.tcp.write_all(&self.chiave.pacchetto(self.ordine, comando, testo.as_bytes()))?;
        Ok(self.ordine)
    }

    fn chiedi(&mut self) -> io::Result<u32> {
        // Questi controller rispondono solo se si elencano i valori che si vogliono.
        self.manda(CHIEDI, &DA_RIMETTERE.iter().map(|k| (k.to_string(), Value::Null)).collect())
    }

    /// Aspetta al massimo un passo.
    fn ricevi(&mut self) -> io::Result<Vec<(u32, u32, Option<Value>)>> {
        let mut pezzo = [0; 1024];
        match self.tcp.read(&mut pezzo) {
            Ok(0) => return Err(io::ErrorKind::ConnectionReset.into()),
            Ok(n) => self.buffer.extend(&pezzo[..n]),
            Err(e) if matches!(e.kind(), io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock) => {}
            Err(e) => return Err(e),
        }
        Ok(self.chiave.arrivati(&mut self.buffer))
    }

    /// Lo stato di adesso. È anche la prova che indirizzo e chiave sono quelli giusti.
    fn stato(&mut self) -> io::Result<Option<Value>> {
        for _ in 0..3 {
            self.chiedi()?;
            let inizio = Instant::now();
            while inizio.elapsed() < Duration::from_millis(700) {
                for (_, _, v) in self.ricevi()? {
                    if let Some(dps) = v.as_ref().and_then(|v| v.get("dps"))
                        && !dps["20"].is_null()
                        && !dps["21"].is_null()
                    {
                        return Ok(Some(dps.clone()));
                    }
                }
            }
        }
        Ok(None)
    }
}

fn accendi() -> Value {
    json!({ "20": true, "21": "colour" })
}

/// Il colore da mostrare, None = lascia libera la strip.
fn voluto(condiviso: &Condiviso) -> Option<[f32; 3]> {
    let s = condiviso.lock().unwrap();
    let c = &s.config.striscia;
    (c.usa(Controller::Miboxer) && !s.esci).then(|| striscia::rgb(c, s.evento_per(&Luce::Strip).unwrap_or(c.riposo)))
}

/// Mostra i colori finché serve o finché il controller risponde. `prima` è lo stato da rimettere alla fine.
fn parla(condiviso: &Condiviso, filo: &mut Filo, dove: Ipv4Addr, prima: &mut Option<Value>) -> io::Result<()> {
    let Some(adesso) = filo.stato()? else {
        return Err(io::Error::other("non risponde: la chiave cambia se lo riassoci all'app"));
    };
    prima.get_or_insert(adesso);
    filo.manda(COMANDA, &accendi())?;
    {
        let mut s = condiviso.lock().unwrap();
        s.collegamenti.miboxer = striscia::Linea::aperta(dove.to_string());
    }
    let (mut mostrato, mut in_viaggio) = (None, vec![]);
    let (mut domanda, mut risposta) = (Instant::now(), Instant::now());
    let (mut rinnovato, mut giro): (Option<Instant>, usize) = (None, 0);
    loop {
        let inizio = Instant::now();
        let Some(rgb) = voluto(condiviso) else {
            // Si rimette tutto com'era e si aspetta che il controller lo riceva.
            if let Some(p) = prima.take() {
                let chiusura = condiviso.lock().unwrap().config.striscia.chiusura;
                let ultimo = filo.manda(COMANDA, &alla_fine(chiusura, &p))?;
                let fine = Instant::now() + Duration::from_secs(1);
                while Instant::now() < fine && !filo.ricevi()?.iter().any(|a| a.0 == ultimo) {}
            }
            return Ok(());
        };
        if mostrato != Some(rgb) {
            in_viaggio.push((filo.manda(COMANDA, &dal_vivo(rgb))?, Instant::now()));
            mostrato = Some(rgb);
        }
        if inizio - domanda >= DOMANDA {
            in_viaggio.push((filo.chiedi()?, Instant::now()));
            domanda = inizio;
        }
        let da_sola = condiviso.lock().unwrap().config.striscia.chiusura == Chiusura::Spegni;
        if da_sola && rinnovato.is_none_or(|t| inizio - t >= RINNOVO) {
            filo.manda(COMANDA, &json!({ "26": DA_SOLA[giro % 2] }))?;
            (rinnovato, giro) = (Some(inizio), giro + 1);
        } else if !da_sola && rinnovato.take().is_some() {
            filo.manda(COMANDA, &json!({ "26": 0 }))?;
        }
        for (ordine, _, _) in filo.ricevi()? {
            risposta = Instant::now();
            if let Some(i) = in_viaggio.iter().position(|v| v.0 == ordine) {
                let ms = in_viaggio.remove(i).1.elapsed().as_secs_f32() * 1000.0;
                condiviso.lock().unwrap().collegamenti.miboxer.misura(Some(ms));
            }
        }
        in_viaggio.retain(|v| v.1.elapsed() < MUTO);
        if risposta.elapsed() > MUTO {
            return Err(io::Error::other("ha smesso di rispondere"));
        }
        thread::sleep(PASSO.saturating_sub(inizio.elapsed()));
    }
}

/// L'indirizzo di questo PC nella rete di casa.
pub fn mio_ip() -> Option<Ipv4Addr> {
    // Non parte nessun pacchetto: serve a sapere con che indirizzo si esce.
    let mio = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).and_then(|s| {
        s.connect((Ipv4Addr::new(192, 0, 2, 1), 9))?;
        s.local_addr()
    });
    match mio.ok()?.ip() {
        IpAddr::V4(ip) if ip.is_private() => Some(ip),
        _ => None,
    }
}

/// Chi ha aperta la porta dei dispositivi Tuya nella rete di casa (gli indirizzi che differiscono nell'ultimo numero).
fn cerca() -> Vec<Ipv4Addr> {
    let Some(mio) = mio_ip() else { return vec![] };
    let [a, b, c, io] = mio.octets();
    let tutti: Vec<Ipv4Addr> = (1..255).filter(|n| *n != io).map(|n| Ipv4Addr::new(a, b, c, n)).collect();
    let mut trovati = vec![];
    for gruppo in tutti.chunks(64) {
        let prove: Vec<_> = gruppo
            .iter()
            .map(|&ip| {
                let prova = move || TcpStream::connect_timeout(&SocketAddr::from((ip, PORTA)), Duration::from_millis(600)).is_ok();
                (ip, thread::spawn(prova))
            })
            .collect();
        trovati.extend(prove.into_iter().filter_map(|(ip, p)| p.join().unwrap_or(false).then_some(ip)));
    }
    trovati
}

static FINITO: AtomicBool = AtomicBool::new(false);

/// Vero quando la strip è già stata spenta o rimessa com'era.
pub fn finito() -> bool {
    FINITO.load(Ordering::Acquire)
}

pub fn avvia(condiviso: Condiviso) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        lavora(&condiviso);
        FINITO.store(true, Ordering::Release);
    })
}

fn lavora(condiviso: &Condiviso) {
    let mut prima = None;
    let mut prossima_ricerca = Instant::now();
    loop {
        if condiviso.lock().unwrap().esci {
            return;
        }
        if voluto(condiviso).is_none() {
            condiviso.lock().unwrap().collegamenti.miboxer = Default::default();
            thread::sleep(Duration::from_millis(100));
            continue;
        }
        let esito = Chiave::leggi().and_then(|chiave| {
            let prova = |ip: Ipv4Addr, prima: &mut Option<Value>| {
                let mut filo = Filo::apri(&chiave, ip).map_err(|e| (false, format!("{ip}: {e}")))?;
                parla(condiviso, &mut filo, ip, prima).map_err(|e| (true, format!("{ip}: {e}")))
            };
            let mut errore = "controller non trovato: è acceso e nella stessa rete?".to_string();
            if let Some(ip) = chiave.ip {
                match prova(ip, &mut prima) {
                    Ok(()) => return Ok(()),
                    Err((_, e)) => errore = e,
                }
            }
            // Il router può avergli dato un altro indirizzo. La ricerca disturba un po' la rete: solo ogni tanto.
            if Instant::now() < prossima_ricerca {
                return Err(errore);
            }
            for ip in cerca().into_iter().filter(|ip| Some(*ip) != chiave.ip) {
                let trovato = Filo::apri(&chiave, ip).and_then(|mut f| f.stato());
                if matches!(trovato, Ok(Some(_))) {
                    Chiave::ricorda(ip);
                    return Ok(());
                }
            }
            prossima_ricerca = Instant::now() + Duration::from_secs(60);
            Err(errore)
        });
        if let Err(e) = esito {
            condiviso.lock().unwrap().collegamenti.miboxer = striscia::Linea::rotta(e);
            // Si riprova fra un secondo, ma senza far aspettare chi vuole uscire.
            for _ in 0..10 {
                if condiviso.lock().unwrap().esci {
                    return;
                }
                thread::sleep(Duration::from_millis(100));
            }
        }
    }
}

#[cfg(test)]
mod prove {
    use super::*;
    use crate::{
        Stato,
        config::{Colore, SPENTO},
    };

    fn chiave() -> Chiave {
        Chiave::da(r#"{"id":"prova","chiave":"0123456789abcdef","ip":"192.168.1.9"}"#).unwrap()
    }

    fn byte(esadecimale: &str) -> Vec<u8> {
        (0..esadecimale.len()).step_by(2).map(|i| u8::from_str_radix(&esadecimale[i..i + 2], 16).unwrap()).collect()
    }

    /// Pacchetti fatti da tinytuya con la stessa chiave.
    #[test]
    fn pacchetti_uguali_a_tinytuya() {
        let mandato = "000055aa000000050000000700000047332e330000000000000000000000001d58102dbe8adf90d8fac33aeb16b428842b63a08ff740e0e7aa9793e5a77a8d7c364ce48d7a52b7e0dd8fcf66347aa62ec4ec650000aa55";
        assert_eq!(chiave().pacchetto(5, 7, br#"{"dps":{"28":"0000003e803e800000000"}}"#), byte(mandato));

        let ricevuto = byte("000055aa00000009000000080000004b00000000332e330000000000000000000000006c43740537c46421392c83bfa222a5eec4d334f77e153f0e350f65f3a1aea88403000aeb4ff51d29188f82e4a162a1f6302d88c00000aa55");
        let atteso = (9, 8, Some(json!({"dps": {"20": true, "21": "colour"}})));
        // Arriva a pezzi, con altro davanti e il successivo attaccato.
        let mut b = [&[1, 2, 0][..], &ricevuto, &ricevuto[..30]].concat();
        assert_eq!(chiave().arrivati(&mut b), [atteso.clone()]);
        b.extend(&ricevuto[30..]);
        assert_eq!(chiave().arrivati(&mut b), [atteso]);
        let mut rotto = ricevuto;
        rotto[40] ^= 1;
        assert!(chiave().arrivati(&mut rotto).is_empty());
    }

    #[test]
    fn la_chiave_sbagliata_non_fa_danni() {
        for testo in ["", "{}", r#"{"id":"x","chiave":"corta"}"#, r#"{"id":1,"chiave":"0123456789abcdef"}"#] {
            assert!(Chiave::da(testo).is_none(), "{testo}");
        }
    }

    #[test]
    fn i_colori_diventano_tinta_saturazione_e_valore() {
        for (rgb, atteso) in [
            ([255.0, 0.0, 0.0], "000003e803e8"),
            ([0.0, 255.0, 0.0], "007803e803e8"),
            ([0.0, 0.0, 255.0], "00f003e803e8"),
            ([255.0, 0.0, 255.0], "012c03e803e8"),
            ([51.0, 0.0, 0.0], "000003e800c8"),
            ([255.0, 255.0, 255.0], "0000000003e8"),
            ([0.0, 0.0, 0.0], "000000000000"),
        ] {
            assert_eq!(hsv(rgb), atteso, "{rgb:?}");
        }
        assert_eq!(dal_vivo([255.0, 0.0, 0.0]), json!({"28": "0000003e803e800000000"}));
    }

    #[test]
    fn si_rimette_solo_quello_che_serve() {
        let mut p = json!({"20": false, "21": "colour", "22": 10, "23": 390, "24": "000003e803e8", "26": 0});
        assert_eq!(com_era(&p), json!({"20": false, "21": "colour", "24": "000003e803e8"}));
        p["21"] = json!("white");
        assert_eq!(com_era(&p), json!({"20": false, "21": "white", "22": 10, "23": 390}));
        assert_eq!(alla_fine(Chiusura::Spegni, &p), json!({"20": false, "26": 0}));
        assert_eq!(alla_fine(Chiusura::ComEra, &p), json!({"20": false, "21": "white", "22": 10, "23": 390, "26": 0}));
    }

    /// Con il controller acceso: `cargo test -- --ignored --nocapture miboxer_vero`
    #[test]
    #[ignore = "serve un MiBoxer in rete"]
    fn miboxer_vero() {
        let mut config = Config::default();
        (config.striscia.attiva, config.striscia.controller) = (true, Controller::Miboxer);
        config.striscia.luminosita = 100;
        let stato = Stato::nuovo(config);
        let lavoro = avvia(stato.clone());
        let inizio = Instant::now();
        while stato.lock().unwrap().collegamenti.miboxer.dove.is_none() {
            let errore = stato.lock().unwrap().collegamenti.miboxer.errore.clone();
            assert!(inizio.elapsed() < Duration::from_secs(20), "non si collega: {errore:?}");
            thread::sleep(Duration::from_millis(20));
        }
        println!("collegato in {:?}", inizio.elapsed());
        for (nome, c, mezzo, volte) in [("veloce", SPENTO, 125, 64), ("lento", Colore(0, 0, 3), 500, 12)] {
            for i in 0..volte {
                stato.lock().unwrap().fingi(Some(if i % 2 == 0 { Colore(3, 0, 0) } else { c }));
                thread::sleep(Duration::from_millis(mezzo));
            }
            let s = stato.lock().unwrap();
            println!("{nome}: conferma {:?} ms, errore {:?}", s.collegamenti.miboxer.tipico(), s.collegamenti.miboxer.errore);
            assert!(s.collegamenti.miboxer.dove.is_some());
        }
        stato.lock().unwrap().esci = true;
        lavoro.join().unwrap();
        let chiave = Chiave::leggi().unwrap();
        let mut filo = Filo::apri(&chiave, chiave.ip.unwrap()).unwrap();
        // La prima risposta può essere ancora quella vecchia.
        filo.stato().unwrap();
        thread::sleep(Duration::from_millis(600));
        let fine = filo.stato().unwrap().unwrap();
        println!("alla fine {fine}");
        assert_eq!(fine["20"], false);
    }
}
