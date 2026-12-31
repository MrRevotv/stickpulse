//! Tastiere, mouse e altre periferiche comandate attraverso OpenRGB, che deve essere aperto con il server SDK acceso.
//!
//! Ogni pacchetto è `ORGB dispositivo comando lunghezza dati…`, con i numeri in little endian. Si parla la versione 3
//! del protocollo, che capiscono tutti i server dalla 0.7 in poi; con quelli più vecchi si scende.
//! Formato: Documentation/OpenRGBSDK.md in gitlab.com/CalcProgrammer1/OpenRGB
use crate::{
    Condiviso,
    config::{Colore, Striscia},
    striscia,
};
use std::{
    collections::HashMap,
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
const COLORA: u32 = 1050;
const MODO_LIBERO: u32 = 1100;
const CAMBIA_MODO: u32 = 1101;

/// Nel modo, i colori sono scelti LED per LED.
const PER_LED: u32 = 1;

/// Una periferica come la vede l'utente.
#[derive(Clone, PartialEq, Debug)]
pub struct Periferica {
    pub nome: String,
    pub tipo: i32,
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
    pub errore: Option<String>,
    pub periferiche: Vec<Periferica>,
}

/// Quello che serve per comandare una periferica e per rimetterla com'era.
#[derive(Clone, PartialEq, Debug)]
struct Descritta {
    periferica: Periferica,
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

/// Le periferiche toccate: com'erano prima, e che cosa mostrano adesso (None = da rimandare).
type Toccate = HashMap<Chi, (Descritta, Option<Colore>)>;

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
    let (_descrizione, _versione, serie, dove) = (l.testo()?, l.testo()?, l.testo()?, l.testo()?);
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
    for _ in 0..l.u16()? {
        l.testo()?;
        l.byte(16)?;
        let matrice = l.u16()?;
        l.byte(matrice)?;
    }
    for _ in 0..l.u16()? {
        l.testo()?;
        l.u32()?;
    }
    let colori = l.colori()?;
    Some(Descritta { periferica: Periferica { nome, tipo }, posto: format!("{serie}|{dove}"), quale: 0, modo, dati_modo, per_led, colori })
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

fn rgb(c: Colore) -> [u8; 4] {
    let [r, g, b] = striscia::rgb(&Striscia { luminosita: 100, ..Default::default() }, c).map(|v| v as u8);
    [r, g, b, 0]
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

/// Se comandare OpenRGB, e il colore da mostrare su ogni periferica (None = com'era).
fn voluti(condiviso: &Condiviso, elenco: &[Descritta]) -> (bool, Vec<Option<Colore>>) {
    let s = condiviso.lock().unwrap();
    let c = &s.config.openrgb;
    let attivo = c.attivo && !s.esci;
    let colore = s.colore.filter(|_| attivo && !s.pausa);
    (attivo, elenco.iter().map(|d| colore.filter(|_| !d.colori.is_empty() && c.usa(&d.periferica))).collect())
}

fn parla(condiviso: &Condiviso, dove: SocketAddr, toccate: &mut Toccate) -> io::Result<()> {
    let mut filo = Filo::apri(dove)?;
    let mut elenco = filo.elenco()?;
    // Se il collegamento era caduto non si sa che cosa mostrino.
    toccate.values_mut().for_each(|t| t.1 = None);
    let pubblica = |elenco: &[Descritta]| {
        let periferiche = elenco.iter().map(|d| d.periferica.clone()).collect();
        condiviso.lock().unwrap().openrgb = Collegamento { aperto: true, errore: None, periferiche };
    };
    pubblica(&elenco);
    loop {
        let (attivo, voluti) = voluti(condiviso, &elenco);
        for (i, voluto) in voluti.into_iter().enumerate() {
            let (n, chiave) = (i as u32, elenco[i].chi());
            match voluto {
                Some(c) if toccate.get(&chiave).is_none_or(|t| t.1 != Some(c)) => {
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
                        filo.manda(&pacchetto(n, MODO_LIBERO, &[]))?;
                    }
                    filo.manda(&colora(n, &vec![rgb(c); elenco[i].colori.len()]))?;
                    toccate.entry(chiave).or_insert_with(|| (elenco[i].clone(), None)).1 = Some(c);
                }
                None => {
                    if let Some((prima, _)) = toccate.remove(&chiave) {
                        filo.manda(&rimetti(n, &prima))?;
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
        filo.ricevi()?;
        if filo.cambiato {
            elenco = filo.elenco()?;
            // Dopo una nuova ricerca il colore va rimandato.
            toccate.values_mut().for_each(|t| t.1 = None);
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
        lavora(&condiviso, (Ipv4Addr::LOCALHOST, PORTA).into());
        FINITO.store(true, Ordering::Release);
    })
}

fn lavora(condiviso: &Condiviso, dove: SocketAddr) {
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
            prossima = Instant::now();
        } else if Instant::now() >= prossima {
            if let Err(e) = parla(condiviso, dove, &mut toccate) {
                condiviso.lock().unwrap().openrgb = Collegamento { errore: Some(e.to_string()), ..Default::default() };
            }
            prossima = Instant::now() + Duration::from_secs(3);
        }
        thread::sleep(Duration::from_millis(100));
    }
}

#[cfg(test)]
mod prove {
    use super::*;
    use crate::{Stato, config::Config};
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
        (stato, rx, thread::spawn(move || lavora(&s, dove)))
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

        stato.lock().unwrap().colore = Some(Colore(3, 0, 0));
        assert_eq!((prossimo(&rx).1, prossimo(&rx)), (MODO_LIBERO, (0, COLORA, colora(0, &[[255, 0, 0, 0]; 3])[16..].to_vec())));
        stato.lock().unwrap().colore = Some(Colore(0, 0, 3));
        assert_eq!(prossimo(&rx).2, colora(0, &[[0, 0, 255, 0]; 3])[16..]);
        // Uscendo torna il modo di prima.
        stato.lock().unwrap().esci = true;
        let (n, comando, dati) = prossimo(&rx);
        assert_eq!((n, comando, &dati[4..8]), (0, CAMBIA_MODO, &numeri(&[1])[..]));
        lavoro.join().unwrap();
        assert!(rx.try_recv().is_err());
    }

    /// Due mouse identici si colorano tutti e due, e tornano com'erano anche se OpenRGB si chiude a metà.
    #[test]
    fn due_uguali_e_un_collegamento_che_cade() {
        let (stato, rx, lavoro) = prova(vec![finta(6, "Mouse"), finta(6, "Mouse")], 2);
        stato.lock().unwrap().colore = Some(Colore(3, 0, 0));
        assert_eq!(prossimo(&rx).1, MI_CHIAMO);
        let quattro: Vec<_> = (0..4).map(|_| prossimo(&rx)).map(|c| (c.0, c.1)).collect();
        assert_eq!(quattro, [(0, MODO_LIBERO), (0, COLORA), (1, MODO_LIBERO), (1, COLORA)]);
        // Al nuovo collegamento l'evento è finito: si rimette com'era prima, senza ricolorare.
        stato.lock().unwrap().colore = None;
        assert_eq!(prossimo(&rx).1, MI_CHIAMO);
        assert_eq!([prossimo(&rx), prossimo(&rx)].map(|c| (c.0, c.1)), [(0, CAMBIA_MODO), (1, CAMBIA_MODO)]);
        stato.lock().unwrap().esci = true;
        lavoro.join().unwrap();
    }
}
