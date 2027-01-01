//! La strip di LED indirizzabili comandata da un ESP32 (il suo programma è in firmware/).
//!
//! Gli stessi comandi partono insieme via Wi-Fi e via USB: la scheda usa il primo che arriva e scarta quelli vecchi.
//! Ogni pacchetto è `S P tipo lunghezza dati… somma`, con i numeri in little endian:
//! - 1, verso la scheda: ordine (u32), quanti LED (u16), tre byte di colore già pronti per la strip
//! - 2, risposta: lo stesso ordine (u32), stato del Wi-Fi (u8), segnale in dBm (i8), indirizzo IP (4 byte)
//! - 3, solo via USB: lunghezza del nome (u8), nome e password della rete Wi-Fi
use crate::{
    Condiviso, Stato,
    config::{Colore, Controller, Ordine, SPENTO, Striscia},
    reazioni::Luce,
};
use std::{
    collections::VecDeque,
    io,
    net::{IpAddr, Ipv4Addr, SocketAddr, ToSocketAddrs, UdpSocket},
    sync::OnceLock,
    thread,
    time::{Duration, Instant},
};

const PORTA: u16 = 21325;
const VELOCITA: u32 = 115_200;
pub const MASSIMO: u16 = 600;

const PASSO: Duration = Duration::from_millis(10);
/// Anche se non cambia niente si ripete: un pacchetto perso si recupera subito.
const RIPETI: Duration = Duration::from_millis(40);
const PERSO: Duration = Duration::from_millis(500);
const MUTO: Duration = Duration::from_secs(3);
/// Circa dieci secondi di misure.
const MISURE: usize = 250;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Via {
    Wifi,
    Usb,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Rete {
    #[default]
    Nessuna,
    Cerca,
    Collegata,
    Password,
    NonTrovata,
}

/// Quello che la scheda dice di sé.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Scheda {
    pub rete: Rete,
    pub segnale: i8,
    pub ip: Ipv4Addr,
}

/// Come va uno dei due collegamenti.
#[derive(Clone, Default)]
pub struct Linea {
    /// La porta o l'indirizzo, quando la scheda risponde.
    pub dove: Option<String>,
    pub errore: Option<String>,
    /// Andata e ritorno in millisecondi, None = perso.
    misure: VecDeque<Option<f32>>,
}

/// Millisecondi di andata e ritorno e percentuale di pacchetti persi.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Ritardo {
    pub tipico: f32,
    /// Solo un pacchetto su venti ci mette di più.
    pub peggiore: f32,
    pub persi: f32,
}

impl Ritardo {
    /// Un ritardo che a occhio non si nota.
    pub fn va_bene(&self) -> bool {
        self.peggiore <= 40.0 && self.persi <= 2.0
    }
}

impl Linea {
    pub fn aperta(dove: String) -> Linea {
        Linea { dove: Some(dove), ..Default::default() }
    }

    pub fn rotta(errore: String) -> Linea {
        Linea { errore: Some(errore), ..Default::default() }
    }

    /// La misura di mezzo in millisecondi, anche quando sono poche.
    pub fn tipico(&self) -> Option<f32> {
        let mut m: Vec<f32> = self.misure.iter().flatten().copied().collect();
        m.sort_by(f32::total_cmp);
        m.get(m.len() / 2).copied()
    }

    pub fn misura(&mut self, m: Option<f32>) {
        if self.misure.len() == MISURE {
            self.misure.pop_front();
        }
        self.misure.push_back(m);
    }

    /// None finché le misure sono troppo poche per fidarsi.
    pub fn ritardo(&self) -> Option<Ritardo> {
        let mut arrivati: Vec<f32> = self.misure.iter().flatten().copied().collect();
        if arrivati.len() < 50 {
            return None;
        }
        arrivati.sort_by(f32::total_cmp);
        let a = |quanto: usize| arrivati[(arrivati.len() - 1) * quanto / 100];
        let persi = (self.misure.len() - arrivati.len()) as f32 * 100.0 / self.misure.len() as f32;
        Some(Ritardo { tipico: a(50), peggiore: a(95), persi })
    }
}

/// La parte di `Stato` che riguarda la strip.
#[derive(Default)]
pub struct Collegamenti {
    pub wifi: Linea,
    pub usb: Linea,
    pub miboxer: Linea,
    pub scheda: Option<Scheda>,
    /// Nome e password da passare alla scheda via USB. Non si salvano sul PC.
    pub rete_nuova: Option<(String, String)>,
}

impl Collegamenti {
    fn linea(&mut self, via: Via) -> &mut Linea {
        match via {
            Via::Wifi => &mut self.wifi,
            Via::Usb => &mut self.usb,
        }
    }
}

/// Quanto accendere rosso, verde e blu, da 0 a 255, luminosità compresa.
pub fn rgb(s: &Striscia, Colore(r, g, b): Colore) -> [f32; 3] {
    // I LED salgono in modo lineare e l'occhio no: con un terzo e due terzi l'arancio sembrerebbe giallo.
    let pieno = |l: u8| [0.0, 50.0, 135.0, 255.0][l.min(3) as usize] * s.luminosita.min(100) as f32 / 100.0;
    [r, g, b].map(pieno)
}

/// I tre byte da mandare a ogni LED: luminosità, limite di corrente e ordine dei colori compresi.
fn colore(s: &Striscia, c: Colore) -> [u8; 3] {
    let rgb = rgb(s, c);
    // Ogni canale al massimo consuma 20 mA; ogni LED ne consuma circa 1 anche da spento.
    let quanti = s.quanti as f32;
    let serve = rgb.iter().sum::<f32>() / 255.0 * 20.0 * quanti;
    let disponibile = (s.ampere * 1000.0 - quanti).max(0.0);
    let riduci = if serve > disponibile { disponibile / serve } else { 1.0 };
    let [r, g, b] = rgb.map(|c| (c * riduci) as u8);
    match s.ordine {
        Ordine::Grb => [g, r, b],
        Ordine::Rgb => [r, g, b],
        Ordine::Brg => [b, r, g],
    }
}

fn adesso(s: &Stato) -> (u16, [u8; 3]) {
    let c = &s.config.striscia;
    let voluto = if s.esci { SPENTO } else { s.evento_per(&Luce::Strip).unwrap_or(c.riposo) };
    (c.quanti.min(MASSIMO), colore(c, voluto))
}

fn pacchetto(tipo: u8, dati: &[u8]) -> Vec<u8> {
    let mut p = vec![b'S', b'P', tipo, dati.len() as u8];
    p.extend(dati);
    p.push(p[2..].iter().fold(0, |s, b| s.wrapping_add(*b)));
    p
}

fn comando(ordine: u32, (quanti, c): (u16, [u8; 3])) -> Vec<u8> {
    pacchetto(1, &[&ordine.to_le_bytes()[..], &quanti.to_le_bytes(), &c].concat())
}

/// Vero se la scheda e lo standard Wi-Fi accettano questi valori.
pub fn rete_valida(nome: &str, password: &str) -> bool {
    (1..=32).contains(&nome.len()) && (password.is_empty() || (8..=63).contains(&password.len()))
}

fn rete(nome: &str, password: &str) -> Vec<u8> {
    pacchetto(3, &[&[nome.len() as u8], nome.as_bytes(), password.as_bytes()].concat())
}

/// Toglie dal buffer le risposte complete. Quello che non è un pacchetto (i messaggi di avvio) si salta.
fn risposte(buffer: &mut Vec<u8>) -> Vec<(u32, Scheda)> {
    const LUNGO: usize = 15;
    let mut trovate = vec![];
    let mut i = 0;
    while i + LUNGO <= buffer.len() {
        let p = &buffer[i..i + LUNGO];
        if p[..4] != [b'S', b'P', 2, 10] || p[2..14].iter().fold(0u8, |s, b| s.wrapping_add(*b)) != p[14] {
            i += 1;
            continue;
        }
        let rete = match p[8] {
            1 => Rete::Cerca,
            2 => Rete::Collegata,
            3 => Rete::Password,
            4 => Rete::NonTrovata,
            _ => Rete::Nessuna,
        };
        let scheda = Scheda { rete, segnale: p[9] as i8, ip: Ipv4Addr::new(p[10], p[11], p[12], p[13]) };
        trovate.push((u32::from_le_bytes([p[4], p[5], p[6], p[7]]), scheda));
        i += LUNGO;
    }
    buffer.drain(..i);
    trovate
}

enum Filo {
    Usb(serial2::SerialPort),
    Wifi(UdpSocket),
}

impl Filo {
    fn usb(porta: &str) -> io::Result<Filo> {
        let s = serial2::SerialPort::open(porta, VELOCITA)?;
        // Questi due fili riavviano la scheda: vanno lasciati fermi.
        s.set_dtr(false)?;
        s.set_rts(false)?;
        // Con questi valori la lettura finisce appena arriva qualcosa, e non quando il tempo è scaduto.
        s.set_windows_timeouts(&serial2::os::windows::CommTimeouts {
            read_interval_timeout: u32::MAX,
            read_total_timeout_multiplier: u32::MAX,
            read_total_timeout_constant: PASSO.as_millis() as u32,
            write_total_timeout_multiplier: 0,
            write_total_timeout_constant: 200,
        })?;
        Ok(Filo::Usb(s))
    }

    fn wifi(dove: SocketAddr) -> io::Result<Filo> {
        let s = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
        s.connect(dove)?;
        s.set_read_timeout(Some(PASSO))?;
        Ok(Filo::Wifi(s))
    }

    fn manda(&self, p: &[u8]) -> io::Result<()> {
        match self {
            Filo::Usb(s) => s.write_all(p),
            Filo::Wifi(s) => s.send(p).map(|_| ()),
        }
    }

    /// Aspetta al massimo un passo. Zero = non è arrivato niente.
    fn ricevi(&self, b: &mut [u8]) -> io::Result<usize> {
        let esito = match self {
            Filo::Usb(s) => s.read(b),
            Filo::Wifi(s) => s.recv(b),
        };
        match esito {
            Err(e) if matches!(e.kind(), io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock) => Ok(0),
            e => e,
        }
    }
}

/// I millisecondi da quando è partito il programma: uguali per i due collegamenti, così la scheda sa che cosa è più nuovo.
fn ordine() -> u32 {
    static INIZIO: OnceLock<Instant> = OnceLock::new();
    INIZIO.get_or_init(Instant::now).elapsed().as_millis() as u32
}

/// Manda i comandi finché la scheda risponde. Vero se ha risposto almeno una volta.
fn parla(condiviso: &Condiviso, via: Via, filo: &Filo, dove: &str, pazienza: Duration) -> (bool, io::Result<()>) {
    let mut risposto = false;
    let mut ultima_risposta = Instant::now();
    let mut mandato: Option<((u16, [u8; 3]), Instant)> = None;
    let mut in_viaggio: VecDeque<(u32, Instant)> = VecDeque::new();
    let mut buffer = vec![];
    let mut pezzo = [0; 256];
    loop {
        let inizio = Instant::now();
        let (voluto, n, rete_nuova) = {
            let mut s = condiviso.lock().unwrap();
            if !s.config.striscia.usa(Controller::Esp32) {
                return (risposto, Ok(()));
            }
            // Solo a una scheda che ha già risposto, non a una porta qualunque.
            let r = if via == Via::Usb && risposto { s.collegamenti.rete_nuova.take() } else { None };
            (adesso(&s), ordine(), r)
        };
        let mut misure = vec![];
        let mut arrivata = None;
        let esito = (|| {
            if let Some((nome, password)) = rete_nuova {
                filo.manda(&rete(&nome, &password))?;
            }
            if mandato.is_none_or(|(prima, quando)| prima != voluto || inizio - quando >= RIPETI) {
                filo.manda(&comando(n, voluto))?;
                in_viaggio.push_back((n, Instant::now()));
                mandato = Some((voluto, inizio));
            }
            // La risposta può arrivare a pezzi: si legge finché è completa, o fino al prossimo giro.
            loop {
                let letti = filo.ricevi(&mut pezzo)?;
                buffer.extend(&pezzo[..letti]);
                let arrivo = Instant::now();
                for (n, scheda) in risposte(&mut buffer) {
                    arrivata = Some(scheda);
                    if let Some(i) = in_viaggio.iter().position(|v| v.0 == n) {
                        let (_, partito) = in_viaggio.remove(i).unwrap();
                        misure.push(Some((arrivo - partito).as_secs_f32() * 1000.0));
                    }
                }
                if in_viaggio.is_empty() || inizio.elapsed() >= PASSO {
                    return Ok(());
                }
            }
        })();
        if esito.is_err() {
            return (risposto, esito);
        }
        let arrivo = Instant::now();
        while in_viaggio.front().is_some_and(|v| arrivo - v.1 > PERSO) {
            in_viaggio.pop_front();
            // Mentre la scheda si avvia non risponde: quelli non sono pacchetti persi.
            if risposto {
                misure.push(None);
            }
        }
        if let Some(scheda) = arrivata {
            ultima_risposta = arrivo;
            let mut s = condiviso.lock().unwrap();
            s.collegamenti.scheda = Some(scheda);
            if !risposto {
                *s.collegamenti.linea(via) = Linea::aperta(dove.to_string());
            }
            risposto = true;
        }
        if !misure.is_empty() {
            let mut s = condiviso.lock().unwrap();
            misure.into_iter().for_each(|m| s.collegamenti.linea(via).misura(m));
        }
        if arrivo - ultima_risposta > if risposto { MUTO } else { pazienza } {
            return (risposto, Ok(()));
        }
        thread::sleep(PASSO.saturating_sub(inizio.elapsed()));
    }
}

/// Le porte seriali, senza quelle Bluetooth che bloccano chi prova ad aprirle.
fn porte() -> Vec<String> {
    let Ok(chiave) = windows_registry::LOCAL_MACHINE.open(r"HARDWARE\DEVICEMAP\SERIALCOMM") else { return vec![] };
    let Ok(valori) = chiave.values() else { return vec![] };
    let mut p: Vec<String> =
        valori.filter(|(nome, _)| !nome.contains("Bth")).filter_map(|(_, v)| String::try_from(v).ok()).collect();
    p.sort();
    p
}

pub fn avvia(condiviso: Condiviso) {
    ordine();
    let c = condiviso.clone();
    thread::spawn(move || cavo(&c));
    thread::spawn(move || senza_fili(&condiviso));
}

/// Segna il collegamento come chiuso e dice perché.
fn chiudi(condiviso: &Condiviso, via: Via, errore: Option<String>) {
    let mut s = condiviso.lock().unwrap();
    *s.collegamenti.linea(via) = Linea { errore, ..Default::default() };
    if s.collegamenti.wifi.dove.is_none() && s.collegamenti.usb.dove.is_none() {
        s.collegamenti.scheda = None;
    }
}

fn attiva(condiviso: &Condiviso) -> bool {
    condiviso.lock().unwrap().config.striscia.usa(Controller::Esp32)
}

fn cavo(condiviso: &Condiviso) {
    // Le porte dove c'è qualcos'altro si provano una volta sola: aprirle può riavviare altre schede.
    let mut altre: Vec<String> = vec![];
    loop {
        if !attiva(condiviso) {
            altre.clear();
            chiudi(condiviso, Via::Usb, None);
            thread::sleep(Duration::from_millis(200));
            continue;
        }
        let presenti = porte();
        altre.retain(|p| presenti.contains(p));
        let mut errore = None;
        for porta in presenti.iter().filter(|p| !altre.contains(p)).cloned().collect::<Vec<_>>() {
            // Aprendo la porta la scheda può riavviarsi: le si dà il tempo.
            let (risposto, esito) = match Filo::usb(&porta) {
                Ok(f) => parla(condiviso, Via::Usb, &f, &porta, MUTO),
                Err(e) => (false, Err(e)),
            };
            match esito {
                Err(e) => errore = Some(format!("{porta}: {e}")),
                Ok(()) if !risposto => altre.push(porta),
                Ok(()) => {}
            }
        }
        chiudi(condiviso, Via::Usb, errore);
        thread::sleep(Duration::from_secs(1));
    }
}

fn senza_fili(condiviso: &Condiviso) {
    loop {
        let (attiva, scheda, nome) = {
            let s = condiviso.lock().unwrap();
            (s.config.striscia.usa(Controller::Esp32), s.collegamenti.scheda, s.config.striscia.indirizzo.trim().to_string())
        };
        if !attiva {
            chiudi(condiviso, Via::Wifi, None);
            thread::sleep(Duration::from_millis(200));
            continue;
        }
        // Se c'è il cavo l'indirizzo lo dice la scheda, altrimenti si cerca il suo nome nella rete.
        let dal_cavo = scheda.filter(|s| s.rete == Rete::Collegata).map(|s| SocketAddr::from((s.ip, PORTA)));
        let dove = dal_cavo.or_else(|| (nome.as_str(), PORTA).to_socket_addrs().ok()?.find(|a| matches!(a.ip(), IpAddr::V4(_))));
        let errore = dove.and_then(|dove| {
            let (risposto, esito) = match Filo::wifi(dove) {
                Ok(f) => parla(condiviso, Via::Wifi, &f, &dove.ip().to_string(), Duration::from_secs(2)),
                Err(e) => (false, Err(e)),
            };
            match esito {
                Err(e) => Some(format!("{}: {e}", dove.ip())),
                Ok(()) if !risposto => Some(format!("{} non risponde", dove.ip())),
                Ok(()) => None,
            }
        });
        chiudi(condiviso, Via::Wifi, errore);
        thread::sleep(Duration::from_secs(1));
    }
}

#[cfg(test)]
mod prove {
    use super::*;
    use crate::{config::Config, reazioni::Reazione};

    fn risposta(ordine: u32) -> Vec<u8> {
        pacchetto(2, &[&ordine.to_le_bytes()[..], &[2, -50i8 as u8, 192, 168, 1, 7]].concat())
    }

    #[test]
    fn i_pacchetti_hanno_la_forma_che_la_scheda_si_aspetta() {
        assert_eq!(comando(0x01020304, (300, [9, 8, 7])), [b'S', b'P', 1, 9, 4, 3, 2, 1, 44, 1, 9, 8, 7, 10 + 10 + 45 + 24]);
        assert_eq!(&rete("casa", "12345678")[..9], b"SP\x03\x0d\x04casa");
        assert!(rete_valida("casa", "") && rete_valida("casa", "12345678"));
        assert!(!rete_valida("", "12345678") && !rete_valida("casa", "corta") && !rete_valida(&"x".repeat(33), ""));
    }

    #[test]
    fn le_risposte_si_trovano_in_mezzo_ad_altro() {
        let mut b = [b"rst:0x1 SP".to_vec(), risposta(5), vec![0; 3], risposta(6)].concat();
        let ultima = b.split_off(b.len() - 4);
        assert_eq!(risposte(&mut b).iter().map(|r| r.0).collect::<Vec<_>>(), [5]);
        b.extend(ultima);
        let r = risposte(&mut b);
        assert_eq!(r, [(6, Scheda { rete: Rete::Collegata, segnale: -50, ip: Ipv4Addr::new(192, 168, 1, 7) })]);
        assert!(b.is_empty());
        let mut rotta = risposta(7);
        rotta[5] ^= 1;
        assert!(risposte(&mut rotta).is_empty());
    }

    #[test]
    fn la_corrente_non_supera_mai_l_alimentatore() {
        let mut s = Striscia { quanti: 10, luminosita: 100, ampere: 2.0, ..Default::default() };
        // Pochi LED: nessun limite, e l'ordine è quello della strip.
        assert_eq!(colore(&s, Colore(3, 1, 0)), [50, 255, 0]);
        s.ordine = Ordine::Rgb;
        assert_eq!(colore(&s, Colore(3, 1, 0)), [255, 50, 0]);
        for quanti in [1, 60, 300, 600] {
            for ampere in [0.5, 2.0, 10.0] {
                (s.quanti, s.ampere) = (quanti, ampere);
                for c in [Colore(3, 3, 3), Colore(3, 0, 0), Colore(3, 2, 1)] {
                    let somma: f32 = colore(&s, c).iter().map(|b| *b as f32).sum();
                    let ma = quanti as f32 * (1.0 + somma / 255.0 * 20.0);
                    assert!(ma <= (ampere * 1000.0).max(quanti as f32) + 0.1, "{quanti} LED, {ampere} A: {ma} mA");
                }
            }
        }
    }

    #[test]
    fn a_riposo_in_pausa_e_uscendo() {
        let stato = Stato::nuovo(Config::default());
        let mut s = stato.lock().unwrap();
        s.config.striscia = Striscia { luminosita: 100, riposo: Colore(0, 0, 3), ordine: Ordine::Rgb, ..Default::default() };
        assert_eq!(adesso(&s).1, [0, 0, 255]);
        s.fingi(Some(Colore(3, 0, 0)));
        assert_eq!(adesso(&s).1, [255, 0, 0]);
        // Chi non segue il gioco tiene il suo colore, ma provando la strip si vede quello provato.
        s.config.imposta_reazione(Reazione { segue: false, ..Reazione::di_partenza(Luce::Strip) });
        assert_eq!(adesso(&s).1, [0, 0, 255]);
        s.prova_grezza = true;
        assert_eq!(adesso(&s).1, [255, 0, 0]);
        s.pausa = true;
        assert_eq!(adesso(&s).1, [0, 0, 255]);
        s.esci = true;
        assert_eq!(adesso(&s).1, [0, 0, 0]);
    }

    #[test]
    fn il_ritardo_conta_anche_i_persi() {
        let mut l = Linea::default();
        (0..49).for_each(|_| l.misura(Some(2.0)));
        assert_eq!(l.ritardo(), None);
        (0..46).for_each(|_| l.misura(Some(2.0)));
        (0..5).for_each(|_| l.misura(None));
        let r = l.ritardo().unwrap();
        assert_eq!((r.tipico, r.peggiore, r.persi), (2.0, 2.0, 5.0));
        assert!(!r.va_bene());
    }

    /// Con la scheda collegata: `cargo test -- --ignored --nocapture scheda_vera`
    #[test]
    #[ignore = "serve l'ESP32 collegato"]
    fn scheda_vera() {
        let mut config = Config::default();
        config.striscia.attiva = true;
        let stato = Stato::nuovo(config);
        avvia(stato.clone());
        let inizio = Instant::now();
        while inizio.elapsed() < Duration::from_secs(18) {
            // Un colore nuovo ogni 100 ms, come il lampeggio più veloce.
            let rosso = inizio.elapsed().as_millis() / 100 % 2 == 0;
            stato.lock().unwrap().fingi(Some(if rosso { Colore(3, 0, 0) } else { Colore(0, 0, 3) }));
            thread::sleep(Duration::from_millis(5));
        }
        let s = stato.lock().unwrap();
        for (nome, l) in [("USB", &s.collegamenti.usb), ("Wi-Fi", &s.collegamenti.wifi)] {
            println!("{nome}: {:?} {:?} {:?}", l.dove, l.errore, l.ritardo());
        }
        println!("{:?}", s.collegamenti.scheda);
        assert!(s.collegamenti.usb.ritardo().is_some());
    }
}
