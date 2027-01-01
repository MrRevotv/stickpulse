//! Tastiere, mouse, componenti del PC e altre periferiche comandate attraverso OpenRGB. Se l'utente non ne ha uno aperto
//! con il server SDK acceso, lo accende `programma`.
//!
//! Ogni pacchetto è `ORGB dispositivo comando lunghezza dati…`, con i numeri in little endian. Si parla la versione 3
//! del protocollo, che capiscono tutti i server dalla 0.7 in poi; con quelli più vecchi si scende.
//! Formato: Documentation/OpenRGBSDK.md in gitlab.com/CalcProgrammer1/OpenRGB
pub mod programma;

use crate::{
    Condiviso,
    config::{Colore, OpenRgb, Striscia},
    reazioni::Luce,
    striscia,
};
use programma::{Fase, Programma};
use std::{
    collections::{HashMap, HashSet},
    io::{self, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

const PORTA: u16 = 6742;
const VERSIONE: u32 = 3;
const PASSO: Duration = Duration::from_millis(20);
const PAZIENZA: Duration = Duration::from_secs(2);

const QUANTI: u32 = 0;
const DESCRIVI: u32 = 1;
const VERSIONI: u32 = 40;
const MI_CHIAMO: u32 = 50;
const ELENCO_CAMBIATO: u32 = 100;
const MISURA: u32 = 1000;
const COLORA: u32 = 1050;
const MODO_LIBERO: u32 = 1100;
const CAMBIA_MODO: u32 = 1101;

/// Nel modo, i colori sono scelti LED per LED.
const PER_LED: u32 = 1;
/// Mentre l'utente cerca il numero di LED non si cambia a ogni passo.
const CALMA: Duration = Duration::from_millis(500);
/// Le schede madri MSI di questo tipo, quando nessun connettore supera i 40 LED, passano a un modo "sincronizzato" che sulla
/// X670E GAMING PLUS WIFI lascia tutto spento, anche se OpenRGB dice il contrario. Con un connettore più lungo non succede.
const MSI_SINCRONA: &str = "Mystic Light Device (185-byte)";
const NON_SINCRONA: u32 = 41;

/// Una parte di una periferica. In alcune il numero di LED si sceglie: sono i connettori per ventole e strip.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Zona {
    pub nome: String,
    pub numero: u32,
    pub minimo: u32,
    pub massimo: u32,
    pub led: u32,
    /// Quanti LED per riga e, riga per riga, quali: solo per chi ha una mappa, come le tastiere.
    pub larga: u32,
    pub mappa: Vec<u32>,
}

impl Zona {
    pub fn regolabile(&self) -> bool {
        self.minimo < self.massimo
    }

    #[cfg(any(test, debug_assertions))]
    pub fn finta(nome: &str, massimo: u32, led: u32) -> Zona {
        Zona { nome: nome.into(), massimo, led, ..Default::default() }
    }
}

/// Una periferica come la vede l'utente.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Periferica {
    pub nome: String,
    pub tipo: i32,
    pub zone: Vec<Zona>,
    /// I nomi dei LED, una zona dopo l'altra.
    pub led: Vec<String>,
}

impl Periferica {
    /// Tastiere, mouse e tastierini si usano da subito, il resto (schede, RAM, ventole…) solo se scelto.
    pub fn di_partenza(&self) -> bool {
        matches!(self.tipo, 5 | 6 | 18)
    }

    pub fn che_cosa(&self) -> &'static str {
        match self.tipo {
            0 => "Scheda madre",
            1 => "Memoria RAM",
            2 => "Scheda video",
            3 => "Raffreddamento",
            4 => "Strip LED",
            5 => "Tastiera",
            6 => "Mouse",
            7 => "Tappetino",
            8 | 9 => "Cuffie",
            10 => "Gamepad",
            18 => "Tastierino",
            _ => "Altro",
        }
    }
}

/// La parte di `Stato` che riguarda OpenRGB.
#[derive(Clone, Default)]
pub struct Collegamento {
    pub aperto: bool,
    pub periferiche: Vec<Periferica>,
}

/// Quello che serve per comandare una periferica e per rimetterla com'era.
#[derive(Clone, PartialEq, Debug)]
struct Descritta {
    periferica: Periferica,
    /// Che cos'è secondo OpenRGB.
    descrizione: String,
    /// Numero di serie e porta.
    posto: String,
    /// Tra quelle uguali anche in questo, quale è.
    quale: usize,
    modo: i32,
    /// I byte del modo attivo, da rimandare uguali.
    dati_modo: Vec<u8>,
    per_led: bool,
    colori: Vec<[u8; 4]>,
}

/// Nome, posto e quale.
type Chi = (String, String, usize);

impl Descritta {
    fn chi(&self) -> Chi {
        (self.periferica.nome.clone(), self.posto.clone(), self.quale)
    }
}

impl Descritta {
    /// I LED dei connettori: quelli scelti dall'utente, allungandone uno se la scheda madre lo richiede.
    fn misure(&self, c: &OpenRgb) -> Vec<(u32, u32)> {
        let zone = self.periferica.zone.iter().filter(|z| z.regolabile());
        let mut m: Vec<_> = zone.map(|z| (z, c.misura(&self.periferica, &z.nome).map(|n| n.min(z.massimo)))).collect();
        if self.descrizione.contains(MSI_SINCRONA) {
            // Uno non scelto può essere già lungo per questo motivo: conta come vuoto.
            let scelti = |(z, n): &(&Zona, Option<u32>)| n.unwrap_or(if z.led == NON_SINCRONA { 0 } else { z.led });
            if m.iter().all(|x| scelti(x) < NON_SINCRONA)
                && let Some(corto) = m.iter_mut().filter(|x| x.0.massimo >= NON_SINCRONA).min_by_key(|x| scelti(x))
            {
                corto.1 = Some(NON_SINCRONA);
            }
        }
        m.into_iter().filter_map(|(z, n)| Some((z.numero, n.filter(|n| *n != z.led)?))).collect()
    }

    /// Come la vede l'utente: senza i LED aggiunti da noi.
    fn da_mostrare(&self, c: &OpenRgb) -> Periferica {
        let mut p = self.periferica.clone();
        if self.descrizione.contains(MSI_SINCRONA) {
            let mut inizio = 0;
            for z in &mut p.zone {
                let scelti = c.misura(&self.periferica, &z.nome).unwrap_or(0);
                if z.regolabile() && z.led == NON_SINCRONA && scelti < z.led {
                    let fine = (inizio + z.led as usize).min(p.led.len());
                    p.led.drain((inizio + scelti as usize).min(fine)..fine);
                    z.led = scelti;
                }
                inizio += z.led as usize;
            }
        }
        p
    }
}

/// Le periferiche toccate: com'erano prima, e che cosa mostrano adesso (None = da rimandare).
type Toccate = HashMap<Chi, (Descritta, Option<Vec<[u8; 4]>>)>;

struct Lettore<'a>(&'a [u8]);

impl<'a> Lettore<'a> {
    fn byte(&mut self, n: usize) -> Option<&'a [u8]> {
        let (a, b) = self.0.split_at_checked(n)?;
        self.0 = b;
        Some(a)
    }

    fn u16(&mut self) -> Option<usize> {
        Some(u16::from_le_bytes(self.byte(2)?.try_into().ok()?) as usize)
    }

    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.byte(4)?.try_into().ok()?))
    }

    fn testo(&mut self) -> Option<String> {
        let n = self.u16()?;
        Some(String::from_utf8_lossy(self.byte(n)?).trim_end_matches('\0').trim().to_string())
    }

    fn colori(&mut self) -> Option<Vec<[u8; 4]>> {
        let n = self.u16()?;
        self.byte(n * 4)?.chunks(4).map(|c| c.try_into().ok()).collect()
    }
}

fn descrizione(dati: &[u8], versione: u32) -> Option<Descritta> {
    let mut l = Lettore(dati);
    l.u32()?;
    let tipo = l.u32()? as i32;
    let nome = l.testo()?;
    if versione >= 1 {
        l.testo()?;
    }
    let (descrizione, _versione, serie, dove) = (l.testo()?, l.testo()?, l.testo()?, l.testo()?);
    let quanti = l.u16()?;
    let modo = l.u32()? as i32;
    let (mut dati_modo, mut per_led) = (vec![], false);
    for i in 0..quanti {
        let inizio = l.0;
        l.testo()?;
        // Fino al verso ci sono 8 numeri, 11 da quando c'è la luminosità.
        l.byte(4 * if versione >= 3 { 11 } else { 8 })?;
        let come = l.u32()?;
        l.colori()?;
        if i as i32 == modo {
            (dati_modo, per_led) = (inizio[..inizio.len() - l.0.len()].to_vec(), come == PER_LED);
        }
    }
    let mut zone = vec![];
    for numero in 0..l.u16()? as u32 {
        let nome = l.testo()?;
        let (_tipo, minimo, massimo, led) = (l.u32()?, l.u32()?, l.u32()?, l.u32()?);
        let matrice = l.u16()?;
        let mut matrice = Lettore(l.byte(matrice)?);
        let (_alta, larga) = (matrice.u32().unwrap_or(0), matrice.u32().unwrap_or(0));
        let mappa = std::iter::from_fn(|| matrice.u32()).collect();
        zone.push(Zona { nome, numero, minimo, massimo, led, larga, mappa });
    }
    let mut led = vec![];
    for _ in 0..l.u16()? {
        led.push(l.testo()?);
        l.u32()?;
    }
    let colori = l.colori()?;
    Some(Descritta { periferica: Periferica { nome, tipo, zone, led }, descrizione, posto: format!("{serie}|{dove}"), quale: 0, modo, dati_modo, per_led, colori })
}

fn pacchetto(dispositivo: u32, comando: u32, dati: &[u8]) -> Vec<u8> {
    let mut p = b"ORGB".to_vec();
    p.extend([dispositivo, comando, dati.len() as u32].map(u32::to_le_bytes).concat());
    p.extend(dati);
    p
}

/// Un blocco che comincia con la sua lunghezza, compresa quella.
fn blocco(dati: &[u8]) -> Vec<u8> {
    [&(dati.len() as u32 + 4).to_le_bytes()[..], dati].concat()
}

fn colora(dispositivo: u32, colori: &[[u8; 4]]) -> Vec<u8> {
    let dati = [&(colori.len() as u16).to_le_bytes()[..], &colori.concat()].concat();
    pacchetto(dispositivo, COLORA, &blocco(&dati))
}

/// I LED da cambiare: periferica, zona e numero.
type Misure = Vec<(u32, u32, u32)>;

fn misure(condiviso: &Condiviso, elenco: &[Descritta]) -> Misure {
    let s = condiviso.lock().unwrap();
    let c = &s.config.openrgb;
    if !c.attivo || s.esci || s.pausa {
        return vec![];
    }
    let mut m = vec![];
    for (i, d) in elenco.iter().enumerate().filter(|(_, d)| c.usa(&d.periferica)) {
        m.extend(d.misure(c).into_iter().map(|(zona, n)| (i as u32, zona, n)));
    }
    m
}

fn rimetti(dispositivo: u32, d: &Descritta) -> Vec<u8> {
    let mut p = vec![];
    if !d.dati_modo.is_empty() {
        p = pacchetto(dispositivo, CAMBIA_MODO, &blocco(&[&d.modo.to_le_bytes()[..], &d.dati_modo].concat()));
    }
    if d.per_led || p.is_empty() {
        p.extend(colora(dispositivo, &d.colori));
    }
    p
}

pub fn rgb(c: Colore) -> [u8; 4] {
    let [r, g, b] = striscia::rgb(&Striscia { luminosita: 100, ..Default::default() }, c).map(|v| v as u8);
    [r, g, b, 0]
}

/// Lo stesso colore meno luminoso. Chi è acceso non si spegne del tutto.
fn attenua(c: [u8; 4], percento: u8) -> [u8; 4] {
    c.map(|v| if v == 0 { 0 } else { ((v as u32 * percento.min(100) as u32 + 50) / 100).max(1) as u8 })
}

struct Filo {
    tcp: TcpStream,
    buffer: Vec<u8>,
    versione: u32,
    /// Il server ha detto che le periferiche sono cambiate.
    cambiato: bool,
}

impl Filo {
    fn apri(dove: SocketAddr) -> io::Result<Filo> {
        let tcp = TcpStream::connect_timeout(&dove, Duration::from_secs(1))?;
        tcp.set_nodelay(true)?;
        tcp.set_read_timeout(Some(PASSO))?;
        tcp.set_write_timeout(Some(PAZIENZA))?;
        let mut f = Filo { tcp, buffer: vec![], versione: 0, cambiato: false };
        f.manda(&pacchetto(0, VERSIONI, &VERSIONE.to_le_bytes()))?;
        // I server più vecchi non rispondono.
        if let Some(v) = f.aspetta(VERSIONI, 0, Duration::from_secs(1))? {
            f.versione = Lettore(&v).u32().unwrap_or(0).min(VERSIONE);
        }
        f.manda(&pacchetto(0, MI_CHIAMO, b"StickPulse\0"))?;
        Ok(f)
    }

    fn manda(&mut self, p: &[u8]) -> io::Result<()> {
        self.tcp.write_all(p)
    }

    /// Aspetta al massimo un passo e restituisce i pacchetti completi: dispositivo, comando e dati.
    fn ricevi(&mut self) -> io::Result<Vec<(u32, u32, Vec<u8>)>> {
        let mut pezzo = [0; 16384];
        match self.tcp.read(&mut pezzo) {
            Ok(0) => return Err(io::ErrorKind::ConnectionReset.into()),
            Ok(n) => self.buffer.extend(&pezzo[..n]),
            Err(e) if matches!(e.kind(), io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock) => {}
            Err(e) => return Err(e),
        }
        let mut arrivati = vec![];
        while self.buffer.len() >= 16 {
            let n = |i: usize| u32::from_le_bytes(self.buffer[i..i + 4].try_into().unwrap());
            let (dispositivo, comando, lungo) = (n(4), n(8), n(12) as usize);
            if !self.buffer.starts_with(b"ORGB") || lungo > 16 * 1024 * 1024 {
                return Err(io::Error::other("risposta che non è di OpenRGB"));
            }
            if self.buffer.len() < 16 + lungo {
                break;
            }
            let dati = self.buffer.drain(..16 + lungo).skip(16).collect();
            self.cambiato |= comando == ELENCO_CAMBIATO;
            arrivati.push((dispositivo, comando, dati));
        }
        Ok(arrivati)
    }

    fn aspetta(&mut self, comando: u32, dispositivo: u32, quanto: Duration) -> io::Result<Option<Vec<u8>>> {
        let inizio = Instant::now();
        while inizio.elapsed() < quanto {
            if let Some(a) = self.ricevi()?.into_iter().find(|a| (a.0, a.1) == (dispositivo, comando)) {
                return Ok(Some(a.2));
            }
        }
        Ok(None)
    }

    fn descrivi(&mut self, i: u32) -> io::Result<Descritta> {
        let chiesto = if self.versione == 0 { vec![] } else { self.versione.to_le_bytes().to_vec() };
        self.manda(&pacchetto(i, DESCRIVI, &chiesto))?;
        let dati = self.aspetta(DESCRIVI, i, PAZIENZA)?.ok_or(io::ErrorKind::TimedOut)?;
        descrizione(&dati, self.versione).ok_or_else(|| io::Error::other("descrizione che non si capisce"))
    }

    fn elenco(&mut self) -> io::Result<Vec<Descritta>> {
        self.cambiato = false;
        self.manda(&pacchetto(0, QUANTI, &[]))?;
        let quanti = self.aspetta(QUANTI, 0, PAZIENZA)?.and_then(|d| Lettore(&d).u32()).ok_or(io::ErrorKind::TimedOut)?;
        let mut elenco: Vec<Descritta> = vec![];
        for i in 0..quanti {
            let mut d = self.descrivi(i)?;
            d.quale = elenco.iter().filter(|e| (&e.periferica.nome, &e.posto) == (&d.periferica.nome, &d.posto)).count();
            elenco.push(d);
        }
        Ok(elenco)
    }
}

/// Dopo quanto si rimanda l'ultimo comando. Certe schede video ricevono rosso, verde e blu uno alla volta e a volte
/// ne perdono uno, senza che OpenRGB lo sappia: resterebbe un colore sbagliato fino al cambio dopo.
const RIPETI: [Duration; 2] = [Duration::from_millis(400), Duration::from_millis(1500)];

/// Se comandare OpenRGB, e che cosa mostrare su ogni periferica (None = com'era).
fn voluti(condiviso: &Condiviso, elenco: &[Descritta]) -> (bool, Vec<Option<Vec<[u8; 4]>>>) {
    let s = condiviso.lock().unwrap();
    let c = &s.config.openrgb;
    let attivo = c.attivo && !s.esci;
    let mostra = |d: &Descritta| {
        if !attivo || s.pausa || d.colori.is_empty() || !c.usa(&d.periferica) {
            return None;
        }
        let luminosita = c.luminosita(&d.periferica.nome);
        let uguali = |c| vec![attenua(rgb(c), luminosita); d.colori.len()];
        if let Some(e) = s.colore_per(&Luce::Pc(d.periferica.nome.clone())) {
            return Some(uguali(e));
        }
        let Some(p) = c.personale(&d.periferica.nome) else { return s.config.standard.map(uguali) };
        let led = d.periferica.zone.iter().flat_map(|z| (0..z.led as usize).map(|i| p.led(z.numero, i)));
        let mut colori: Vec<_> = led.map(|[r, g, b]| attenua([r, g, b, 0], luminosita)).collect();
        colori.resize(d.colori.len(), [0; 4]);
        Some(colori)
    };
    (attivo, elenco.iter().map(mostra).collect())
}

fn parla(condiviso: &Condiviso, dove: SocketAddr, toccate: &mut Toccate) -> io::Result<()> {
    let mut filo = Filo::apri(dove)?;
    let mut elenco = filo.elenco()?;
    // Se il collegamento era caduto non si sa che cosa mostrino.
    toccate.values_mut().for_each(|t| t.1 = None);
    let pubblica = |elenco: &[Descritta]| {
        let mut s = condiviso.lock().unwrap();
        let periferiche = elenco.iter().map(|d| d.da_mostrare(&s.config.openrgb)).collect();
        s.openrgb = Collegamento { aperto: true, periferiche };
    };
    pubblica(&elenco);
    // Un OpenRGB riavviato, o che ha rifatto la ricerca, può aver rimesso le periferiche in un altro modo.
    let mut libere: HashSet<Chi> = HashSet::new();
    // Per ogni periferica l'ultimo comando, quando è partito e quante volte si è già rimandato.
    let mut ultimi: HashMap<u32, (Vec<u8>, Instant, usize)> = HashMap::new();
    let (mut da_misurare, mut quando, mut misurate) = (Misure::new(), Instant::now(), Misure::new());
    loop {
        let m = misure(condiviso, &elenco);
        if m != da_misurare {
            (da_misurare, quando) = (m, Instant::now());
        } else if !m.is_empty() && m != misurate && quando.elapsed() > CALMA {
            for (i, zona, quanti) in &m {
                filo.manda(&pacchetto(*i, MISURA, &[zona.to_le_bytes(), quanti.to_le_bytes()].concat()))?;
            }
            // Se la periferica non accetta il numero non si insiste.
            misurate = m;
            filo.cambiato = true;
        }
        let (attivo, voluti) = voluti(condiviso, &elenco);
        for (i, voluto) in voluti.into_iter().enumerate() {
            let (n, chiave) = (i as u32, elenco[i].chi());
            match voluto {
                Some(c) if toccate.get(&chiave).is_none_or(|t| t.1.as_ref() != Some(&c)) => {
                    if !toccate.contains_key(&chiave) {
                        // Nel frattempo l'utente può averla cambiata da OpenRGB.
                        let mut adesso = filo.descrivi(n)?;
                        adesso.quale = elenco[i].quale;
                        if filo.cambiato || adesso.chi() != chiave {
                            // I numeri non sono più quelli: si rifà l'elenco prima di colorare quella sbagliata.
                            filo.cambiato = true;
                            break;
                        }
                        elenco[i] = adesso;
                    }
                    if libere.insert(chiave.clone()) {
                        filo.manda(&pacchetto(n, MODO_LIBERO, &[]))?;
                    }
                    let comando = colora(n, &c);
                    filo.manda(&comando)?;
                    ultimi.insert(n, (comando, Instant::now(), 0));
                    toccate.entry(chiave).or_insert_with(|| (elenco[i].clone(), None)).1 = Some(c);
                }
                None => {
                    libere.remove(&chiave);
                    if let Some((prima, _)) = toccate.remove(&chiave) {
                        let comando = rimetti(n, &prima);
                        filo.manda(&comando)?;
                        ultimi.insert(n, (comando, Instant::now(), 0));
                    }
                }
                _ => {}
            }
        }
        if !attivo {
            // Chiudendo subito, il server potrebbe perdere gli ultimi pacchetti.
            filo.tcp.shutdown(std::net::Shutdown::Write)?;
            let fine = Instant::now() + Duration::from_millis(300);
            while Instant::now() < fine && filo.ricevi().is_ok() {}
            return Ok(());
        }
        for (comando, da, volte) in ultimi.values_mut() {
            if !filo.cambiato && RIPETI.get(*volte).is_some_and(|r| da.elapsed() >= *r) {
                filo.manda(comando)?;
                *volte += 1;
            }
        }
        filo.ricevi()?;
        if filo.cambiato {
            // I numeri possono non essere più quelli.
            ultimi.clear();
            elenco = filo.elenco()?;
            libere.clear();
            // Dopo una nuova ricerca il colore va rimandato.
            toccate.values_mut().for_each(|t| t.1 = None);
            for d in &elenco {
                if let Some((prima, _)) = toccate.get_mut(&d.chi()) {
                    prima.colori.resize(d.colori.len(), [0; 4]);
                }
            }
            pubblica(&elenco);
        }
    }
}

static FINITO: AtomicBool = AtomicBool::new(false);

/// Vero quando le periferiche sono già tornate com'erano.
pub fn finito() -> bool {
    FINITO.load(Ordering::Acquire)
}

pub fn avvia(condiviso: Condiviso) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        lavora(&condiviso, (Ipv4Addr::LOCALHOST, PORTA).into(), Programma::nuovo());
        FINITO.store(true, Ordering::Release);
    })
}

fn lavora(condiviso: &Condiviso, dove: SocketAddr, mut programma: Programma) {
    let mut prossima = Instant::now();
    // Resta anche se OpenRGB si chiude a metà: altrimenti il nostro colore sembrerebbe quello di prima.
    let mut toccate = Toccate::new();
    loop {
        let (attivo, esci) = {
            let s = condiviso.lock().unwrap();
            (s.config.openrgb.attivo, s.esci)
        };
        if esci {
            return;
        }
        if !attivo {
            condiviso.lock().unwrap().openrgb = Collegamento::default();
            toccate.clear();
            programma.chiudi();
            condiviso.lock().unwrap().programma_openrgb = Fase::Cerco;
            prossima = Instant::now();
        } else if programma.segui(condiviso) || Instant::now() >= prossima {
            let mut attesa = Duration::from_secs(3);
            if parla(condiviso, dove, &mut toccate).is_err() {
                let fase = programma.accendi();
                if fase == Fase::Avvio {
                    attesa = Duration::from_millis(200);
                }
                let mut s = condiviso.lock().unwrap();
                s.openrgb = Collegamento::default();
                // Intanto l'utente può aver chiesto di scaricarlo.
                if s.programma_openrgb != Fase::Scarico {
                    s.programma_openrgb = fase;
                }
            }
            prossima = Instant::now() + attesa;
        }
        thread::sleep(Duration::from_millis(100));
    }
}

#[cfg(test)]
mod prove {
    use super::*;
    use crate::{Stato, config::Config, reazioni::Reazione};
    use std::{net::TcpListener, sync::mpsc};

    fn testo(t: &str) -> Vec<u8> {
        [&(t.len() as u16 + 1).to_le_bytes()[..], t.as_bytes(), &[0]].concat()
    }

    fn numeri(n: &[u32]) -> Vec<u8> {
        n.iter().flat_map(|n| n.to_le_bytes()).collect()
    }

    fn modo(nome: &str, come: u32) -> Vec<u8> {
        [testo(nome), numeri(&[7; 11]), numeri(&[come]), 1u16.to_le_bytes().to_vec(), vec![9, 8, 7, 0]].concat()
    }

    /// Una periferica con due modi (attivo il secondo), una zona con la mappa dei tasti e tre LED.
    fn finta(tipo: u32, nome: &str) -> Vec<u8> {
        let mut d = numeri(&[tipo]);
        for t in [nome, "Marca", "Descrizione", "1.0", "S1", "HID: x"] {
            d.extend(testo(t));
        }
        d.extend(2u16.to_le_bytes());
        d.extend(numeri(&[1]));
        d.extend([modo("Direct", 1), modo("Onda", 0)].concat());
        d.extend(1u16.to_le_bytes());
        d.extend([testo("Tasti"), numeri(&[2, 3, 3, 3]), 20u16.to_le_bytes().to_vec(), numeri(&[1, 3, 0, 1, 2])].concat());
        d.extend(3u16.to_le_bytes());
        (0..3).for_each(|_| d.extend([testo("Tasto"), numeri(&[0])].concat()));
        d.extend(3u16.to_le_bytes());
        d.extend([1, 2, 3, 0].repeat(3));
        blocco(&d)
    }

    #[test]
    fn la_descrizione_si_legge_e_si_rimette() {
        let d = descrizione(&finta(5, "Tastiera X"), 3).unwrap();
        assert_eq!((d.periferica.nome.as_str(), d.periferica.tipo, d.modo, d.per_led), ("Tastiera X", 5, 1, false));
        let mappa = Zona { nome: "Tasti".into(), minimo: 3, massimo: 3, led: 3, larga: 3, mappa: vec![0, 1, 2], ..Default::default() };
        assert_eq!((&d.periferica.zone, d.periferica.led.len()), (&vec![mappa], 3));
        assert_eq!((d.colori.len(), &d.dati_modo), (3, &modo("Onda", 0)));
        let p = rimetti(4, &d);
        assert_eq!((&p[..4], &p[4..16]), (&b"ORGB"[..], &numeri(&[4, CAMBIA_MODO, 8 + d.dati_modo.len() as u32])[..]));
        // Tagliata in un punto qualunque non si capisce, ma non fa danni.
        let intera = finta(5, "Tastiera X");
        for n in 0..intera.len() {
            assert!(descrizione(&intera[..n], 3).is_none(), "{n}");
        }
    }

    #[test]
    fn i_colori_vanno_nel_loro_ordine() {
        assert_eq!(rgb(Colore(3, 1, 0)), [255, 50, 0, 0]);
        let p = colora(2, &[[1, 2, 3, 0]; 2]);
        assert_eq!(p, [&b"ORGB"[..], &numeri(&[2, COLORA, 14, 14]), &[2, 0, 1, 2, 3, 0, 1, 2, 3, 0]].concat());
    }

    type Comandi = mpsc::Receiver<(u32, u32, Vec<u8>)>;

    /// Un OpenRGB finto con queste periferiche. La prima volta chiude il collegamento dopo `cade` colori.
    fn server(periferiche: Vec<Vec<u8>>, mut cade: usize) -> (SocketAddr, Comandi) {
        let ascolto = TcpListener::bind("127.0.0.1:0").unwrap();
        let dove = ascolto.local_addr().unwrap();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            for c in ascolto.incoming() {
                let mut c = c.unwrap();
                let mut testa = [0; 16];
                while cade > 0 && c.read_exact(&mut testa).is_ok() {
                    let n = |i: usize| u32::from_le_bytes(testa[i..i + 4].try_into().unwrap());
                    let mut dati = vec![0; n(12) as usize];
                    c.read_exact(&mut dati).unwrap();
                    let risposta = match n(8) {
                        VERSIONI => numeri(&[5]),
                        QUANTI => numeri(&[periferiche.len() as u32]),
                        DESCRIVI => periferiche[n(4) as usize].clone(),
                        comando => {
                            cade -= (comando == COLORA) as usize;
                            let _ = tx.send((n(4), comando, dati));
                            continue;
                        }
                    };
                    c.write_all(&pacchetto(n(4), n(8), &risposta)).unwrap();
                }
                cade = usize::MAX;
            }
        });
        (dove, rx)
    }

    fn prova(periferiche: Vec<Vec<u8>>, cade: usize) -> (Condiviso, Comandi, thread::JoinHandle<()>) {
        let (dove, rx) = server(periferiche, cade);
        let mut config = Config::default();
        config.openrgb.attivo = true;
        let stato = Stato::nuovo(config);
        let s = stato.clone();
        (stato, rx, thread::spawn(move || lavora(&s, dove, Programma::in_cartella("cartella che non esiste".into()))))
    }

    fn non_segue(nome: &str) -> Reazione {
        Reazione { segue: false, ..Reazione::di_partenza(Luce::Pc(nome.into())) }
    }

    fn prossimo(rx: &Comandi) -> (u32, u32, Vec<u8>) {
        rx.recv_timeout(Duration::from_secs(8)).unwrap()
    }

    #[test]
    fn colora_solo_quelle_scelte_e_poi_rimette_tutto() {
        let (stato, rx, lavoro) = prova(vec![finta(5, "Tastiera"), finta(2, "Scheda video")], usize::MAX);
        assert_eq!(prossimo(&rx).1, MI_CHIAMO);
        // Finché non succede niente non si tocca niente.
        thread::sleep(Duration::from_millis(150));
        assert!(rx.try_recv().is_err());
        assert_eq!(stato.lock().unwrap().openrgb.periferiche.len(), 2);

        stato.lock().unwrap().fingi(Some(Colore(3, 0, 0)));
        assert_eq!((prossimo(&rx).1, prossimo(&rx)), (MODO_LIBERO, (0, COLORA, colora(0, &[[255, 0, 0, 0]; 3])[16..].to_vec())));
        stato.lock().unwrap().fingi(Some(Colore(0, 0, 3)));
        assert_eq!(prossimo(&rx).2, colora(0, &[[0, 0, 255, 0]; 3])[16..]);
        // Se smette di seguire il gioco a situazione in corso torna com'era, e riprendendo si ricolora.
        stato.lock().unwrap().config.imposta_reazione(non_segue("Tastiera"));
        assert_eq!(prossimo(&rx).1, CAMBIA_MODO);
        thread::sleep(Duration::from_millis(150));
        assert!(rx.try_recv().is_err());
        stato.lock().unwrap().config.reazioni.clear();
        assert_eq!([prossimo(&rx), prossimo(&rx)].map(|c| c.1), [MODO_LIBERO, COLORA]);
        // Uscendo torna il modo di prima.
        stato.lock().unwrap().esci = true;
        let (n, comando, dati) = prossimo(&rx);
        assert_eq!((n, comando, &dati[4..8]), (0, CAMBIA_MODO, &numeri(&[1])[..]));
        lavoro.join().unwrap();
        assert!(rx.try_recv().is_err());
    }

    /// Un connettore libero parte da 0 LED: si imposta il numero scelto, una volta sola.
    #[test]
    fn i_led_dei_connettori_si_impostano() {
        let mut centralina = Descritta { quale: 0, ..descrizione(&finta(4, "Centralina"), 3).unwrap() };
        centralina.periferica.zone = vec![Zona { numero: 1, ..Zona::finta("Uscita 2", 204, 0) }];
        let p = centralina.periferica.clone();
        let stato = Stato::nuovo(Config::default());
        let chieste = || misure(&stato, std::slice::from_ref(&centralina));
        stato.lock().unwrap().config.openrgb.attivo = true;
        stato.lock().unwrap().config.openrgb.imposta_misura(&p, "Uscita 2", 999);
        // Le strip non si usano finché non le si sceglie.
        assert_eq!(chieste(), []);
        stato.lock().unwrap().config.openrgb.scegli(&p, true);
        assert_eq!(chieste(), [(0, 1, 204)]);
        stato.lock().unwrap().config.openrgb.imposta_misura(&p, "Uscita 2", 0);
        assert_eq!(chieste(), []);
    }

    /// Se nessun connettore supera i 40 LED queste schede madri restano spente: se ne allunga uno, senza farlo vedere.
    #[test]
    fn le_msi_non_passano_al_modo_che_le_spegne() {
        let msi = |uno: u32, due: u32| {
            let mut d = descrizione(&finta(0, "MSI"), 3).unwrap();
            d.descrizione = "MSI Mystic Light Device (185-byte)".into();
            let zona = |n: u32, massimo, led| Zona { numero: n, ..Zona::finta(&format!("JRAINBOW{n}"), massimo, led) };
            d.periferica.zone = vec![zona(1, 200, uno), zona(2, 240, due)];
            d.periferica.led = (0..uno).map(|i| format!("a{i}")).chain((0..due).map(|i| format!("b{i}"))).collect();
            d
        };
        let mut c = OpenRgb::default();
        assert_eq!(msi(0, 0).misure(&c), [(1, 41)]);
        let p = msi(0, 0).periferica;
        c.imposta_misura(&p, "JRAINBOW1", 30);
        // Si allunga quello vuoto, e poi non c'è altro da cambiare.
        assert_eq!(msi(0, 0).misure(&c), [(1, 30), (2, 41)]);
        assert_eq!(msi(30, 41).misure(&c), []);
        let vista = msi(30, 41).da_mostrare(&c);
        assert_eq!((vista.zone[0].led, vista.zone[1].led, vista.led.len()), (30, 0, 30));
        // Anche quando sono usati tutti e due, e anche se l'utente ne ha messo uno a zero.
        c.imposta_misura(&p, "JRAINBOW2", 20);
        assert_eq!(msi(30, 41).misure(&c), []);
        assert_eq!(msi(30, 41).da_mostrare(&c).led[30..], msi(0, 20).periferica.led);
        c.imposta_misura(&p, "JRAINBOW2", 0);
        assert_eq!(msi(30, 0).misure(&c), [(2, 41)]);
        // Con uno già lungo valgono i numeri scelti.
        c.imposta_misura(&p, "JRAINBOW1", 120);
        assert_eq!(msi(120, 41).misure(&c), [(2, 0)]);
        // Le altre periferiche non c'entrano.
        let altra = Descritta { descrizione: "Altro".into(), ..msi(0, 0) };
        assert_eq!(altra.misure(&OpenRgb::default()), []);
    }

    /// Scarica, accende e prova l'OpenRGB vero: colora per qualche secondo tutto quello che trova, poi lo rimette com'era.
    #[test]
    #[ignore = "colora le periferiche di questo PC"]
    fn openrgb_vero() {
        let cartella = std::path::PathBuf::from(std::env::var_os("STICKPULSE_PROVA").expect("serve una cartella in STICKPULSE_PROVA"));
        let mut config = Config::default();
        config.openrgb.attivo = true;
        let stato = Stato::nuovo(config);
        let (s, c) = (stato.clone(), cartella.clone());
        let inizio = Instant::now();
        let lavoro = thread::spawn(move || lavora(&s, (Ipv4Addr::LOCALHOST, PORTA).into(), Programma::in_cartella(c)));
        let mut fase = Fase::Cerco;
        while !stato.lock().unwrap().openrgb.aperto {
            let adesso = stato.lock().unwrap().programma_openrgb.clone();
            if adesso != fase {
                println!("{:.1?} {adesso:?}", inizio.elapsed());
                fase = adesso;
            }
            if fase == Fase::Manca {
                stato.lock().unwrap().programma_openrgb = Fase::Scarico;
            }
            assert!(!matches!(fase, Fase::Errore(_) | Fase::SenzaServer | Fase::SenzaVisualC));
            assert!(inizio.elapsed() < Duration::from_secs(120));
            thread::sleep(Duration::from_millis(20));
        }
        println!("{:.1?} collegato", inizio.elapsed());
        thread::sleep(Duration::from_secs(6));
        let trovate = stato.lock().unwrap().openrgb.periferiche.clone();
        for p in &trovate {
            println!("{} ({}) {:?}", p.nome, p.che_cosa(), p.zone);
            let c = &mut stato.lock().unwrap().config.openrgb;
            c.scegli(p, true);
            p.zone.iter().filter(|z| z.regolabile()).for_each(|z| c.imposta_misura(p, &z.nome, 30));
        }
        thread::sleep(Duration::from_secs(2));
        let dopo = stato.lock().unwrap().openrgb.periferiche.clone();
        for z in dopo.iter().flat_map(|p| &p.zone).filter(|z| z.regolabile()) {
            println!("dopo: {z:?}");
            assert_eq!(z.led, 30.min(z.massimo));
        }
        for colore in [Colore(3, 0, 0), Colore(0, 3, 0), Colore(0, 0, 3)] {
            stato.lock().unwrap().fingi(Some(colore));
            thread::sleep(Duration::from_secs(3));
            // Quello che OpenRGB dice di mostrare adesso.
            let mut filo = Filo::apri((Ipv4Addr::LOCALHOST, PORTA).into()).unwrap();
            for d in filo.elenco().unwrap() {
                println!("{colore:?} {}: modo {}, {} LED, {:?}", d.periferica.nome, d.modo, d.colori.len(), d.colori.first());
                assert!(d.colori.iter().all(|c| *c == rgb(colore)), "{}", d.periferica.nome);
            }
        }
        stato.lock().unwrap().fingi(None);
        // Un disegno diverso per ogni LED, che resta anche se il gioco dice altro.
        for p in &dopo {
            let c = &mut stato.lock().unwrap().config;
            c.imposta_reazione(non_segue(&p.nome));
            let c = &mut c.openrgb;
            c.usa_personale(&p.nome, true);
            let disegno = c.personale_mut(&p.nome).unwrap();
            for z in &p.zone {
                (0..z.led as usize).for_each(|i| disegno.colora_led(z.numero, z.led as usize, i, [255, i as u8 * 8, 40]));
            }
        }
        for evento in [None, Some(Colore(0, 3, 0))] {
            stato.lock().unwrap().fingi(evento);
            thread::sleep(Duration::from_secs(2));
            for d in Filo::apri((Ipv4Addr::LOCALHOST, PORTA).into()).unwrap().elenco().unwrap() {
                // I LED aggiunti per le MSI sono come l'ultimo scelto.
                let atteso: Vec<_> = d.periferica.zone.iter().flat_map(|z| (0..z.led).map(|i| [255, i.min(29) as u8 * 8, 40, 0])).collect();
                println!("disegno {}: {} LED", d.periferica.nome, d.colori.len());
                assert_eq!(d.colori, atteso, "{}", d.periferica.nome);
            }
        }
        stato.lock().unwrap().fingi(None);
        stato.lock().unwrap().config.openrgb.personali.clear();
        thread::sleep(Duration::from_secs(1));
        for d in Filo::apri((Ipv4Addr::LOCALHOST, PORTA).into()).unwrap().elenco().unwrap() {
            println!("alla fine {}: modo {}, {:?}", d.periferica.nome, d.modo, d.colori.first());
        }
        stato.lock().unwrap().esci = true;
        lavoro.join().unwrap();
        assert!(Filo::apri((Ipv4Addr::LOCALHOST, PORTA).into()).is_err(), "OpenRGB è rimasto acceso");
        assert!(stato.lock().unwrap().openrgb.periferiche.len() == trovate.len());
    }

    /// Riavviato a metà di una situazione, OpenRGB riparte in un altro modo: prima del colore va rimesso quello libero.
    #[test]
    fn dopo_un_riavvio_si_ricolora() {
        let (stato, rx, lavoro) = prova(vec![finta(5, "Tastiera")], 1);
        stato.lock().unwrap().fingi(Some(Colore(3, 0, 0)));
        for _ in 0..2 {
            assert_eq!([prossimo(&rx), prossimo(&rx), prossimo(&rx)].map(|c| c.1), [MI_CHIAMO, MODO_LIBERO, COLORA]);
        }
        stato.lock().unwrap().esci = true;
        lavoro.join().unwrap();
    }

    /// Se la periferica perde un comando, quello dopo la rimette a posto senza aspettare un'altra situazione.
    #[test]
    fn ogni_comando_si_rimanda_due_volte() {
        let (stato, rx, lavoro) = prova(vec![finta(5, "Tastiera")], usize::MAX);
        assert_eq!(prossimo(&rx).1, MI_CHIAMO);
        stato.lock().unwrap().fingi(Some(Colore(3, 0, 0)));
        assert_eq!(prossimo(&rx).1, MODO_LIBERO);
        let rosso = prossimo(&rx);
        assert_eq!((rosso.1, [prossimo(&rx), prossimo(&rx)]), (COLORA, [rosso.clone(), rosso.clone()]));
        thread::sleep(Duration::from_millis(700));
        assert!(rx.try_recv().is_err());
        // Anche quando torna com'era; un comando nuovo prende il posto di quello da rimandare.
        stato.lock().unwrap().fingi(Some(Colore(0, 0, 3)));
        assert_eq!(prossimo(&rx).1, COLORA);
        stato.lock().unwrap().fingi(None);
        let prima = prossimo(&rx);
        assert_eq!((prima.1, [prossimo(&rx), prossimo(&rx)]), (CAMBIA_MODO, [prima.clone(), prima.clone()]));
        stato.lock().unwrap().esci = true;
        lavoro.join().unwrap();
    }

    /// Due mouse identici si colorano tutti e due, e tornano com'erano anche se OpenRGB si chiude a metà.
    #[test]
    fn due_uguali_e_un_collegamento_che_cade() {
        let (stato, rx, lavoro) = prova(vec![finta(6, "Mouse"), finta(6, "Mouse")], 2);
        stato.lock().unwrap().fingi(Some(Colore(3, 0, 0)));
        assert_eq!(prossimo(&rx).1, MI_CHIAMO);
        let quattro: Vec<_> = (0..4).map(|_| prossimo(&rx)).map(|c| (c.0, c.1)).collect();
        assert_eq!(quattro, [(0, MODO_LIBERO), (0, COLORA), (1, MODO_LIBERO), (1, COLORA)]);
        // Al nuovo collegamento l'evento è finito: si rimette com'era prima, senza ricolorare.
        stato.lock().unwrap().fingi(None);
        assert_eq!(prossimo(&rx).1, MI_CHIAMO);
        assert_eq!([prossimo(&rx), prossimo(&rx)].map(|c| (c.0, c.1)), [(0, CAMBIA_MODO), (1, CAMBIA_MODO)]);
        stato.lock().unwrap().esci = true;
        lavoro.join().unwrap();
    }

    #[test]
    fn il_disegno_dell_utente_sta_a_parte_dal_gioco() {
        let d = descrizione(&finta(5, "Tastiera"), 3).unwrap();
        let stato = Stato::nuovo(Config::default());
        let mostra = || voluti(&stato, std::slice::from_ref(&d)).1.remove(0);
        stato.lock().unwrap().config.openrgb.attivo = true;
        assert_eq!(mostra(), None);
        {
            let c = &mut stato.lock().unwrap().config.openrgb;
            c.usa_personale("Tastiera", true);
            let p = c.personale_mut("Tastiera").unwrap();
            p.colora_zona(0, 2, [9, 9, 9]);
            p.colora_led(0, 3, 1, [1, 2, 3]);
        }
        // Il terzo LED non c'era quando si è colorata la zona: è come l'ultimo.
        let disegno = Some(vec![[9, 9, 9, 0], [1, 2, 3, 0], [9, 9, 9, 0]]);
        assert_eq!(mostra(), disegno);
        stato.lock().unwrap().fingi(Some(Colore(3, 0, 0)));
        assert_eq!(mostra(), Some(vec![[255, 0, 0, 0]; 3]));
        stato.lock().unwrap().config.imposta_reazione(non_segue("Tastiera"));
        assert_eq!(mostra(), disegno);
        // La luminosità vale per il disegno e per il gioco, senza spegnere i colori scuri.
        stato.lock().unwrap().config.openrgb.imposta_luminosita("Tastiera", 50);
        assert_eq!(mostra(), Some(vec![[5, 5, 5, 0], [1, 1, 2, 0], [5, 5, 5, 0]]));
        stato.lock().unwrap().config.reazioni.clear();
        assert_eq!(mostra(), Some(vec![[128, 0, 0, 0]; 3]));
        stato.lock().unwrap().config.openrgb.imposta_luminosita("Tastiera", 100);
        assert!(stato.lock().unwrap().config.openrgb.luminosita.is_empty());
        stato.lock().unwrap().config.imposta_reazione(non_segue("Tastiera"));
        // Senza disegno resta il colore di tutti, o torna com'era.
        stato.lock().unwrap().config.openrgb.usa_personale("Tastiera", false);
        assert_eq!(mostra(), None);
        stato.lock().unwrap().config.standard = Some(Colore(0, 0, 3));
        assert_eq!(mostra(), Some(vec![[0, 0, 255, 0]; 3]));
        stato.lock().unwrap().pausa = true;
        assert_eq!(mostra(), None);
    }
}
