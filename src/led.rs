//! Parla con i joystick via USB. Un thread solo decide che cosa mostrare e lo manda, e solo quando cambia.
//! Formato dei pacchetti VIRPIL: github.com/charliefoxtwo/Virpil-Communicator
use crate::{
    Condiviso, Joystick, Stato, Tipo,
    config::{Colore, Condizione, Config, Effetto, Led, Regola, SPENTO, Scheda, Vibrazione},
    logitech::{self, Logitech, SAITEK},
    reazioni::Luce,
    regole,
    ursa::{self, COLPO, Ursa, WINWING},
    vkb::{self, VKB, Vkb},
};
use hidapi::{HidApi, HidDevice, MAX_REPORT_DESCRIPTOR_SIZE};
use std::{
    collections::{HashMap, HashSet},
    ffi::CString,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

/// I due colori con cui lampeggia un LED da trovare.
const BIANCO: Colore = Colore(3, 3, 3);
const VIOLA: Colore = Colore(3, 0, 3);

const VIRPIL: u16 = 0x3344;
const PAGINA_CONFIGURAZIONE: u16 = 0xFF00;
/// La pausa che usa anche il programma VIRPIL (FeatureReportDelay).
const TRA_PACCHETTI: Duration = Duration::from_millis(10);
/// I VKB ricevono il colore più recente, ma non più spesso di così. Intanto gli altri non aspettano.
const TRA_VKB: Duration = Duration::from_millis(40);
/// Se tra un giro e l'altro passa così tanto il PC era sospeso, e i joystick possono aver perso i colori.
const SOSPESO: Duration = Duration::from_secs(10);

/// Se è un pannello di comandi e non un joystick. Nome e PID si possono cambiare dal configuratore VIRPIL,
/// quindi uno può sfuggire: in quel caso si toglie a mano dalla finestra.
fn e_pannello(pid: u16, nome: &str) -> bool {
    // Control Panel #1 e #2, anche nella variante col bit alto.
    matches!(pid & 0x7FFF, 0x0259 | 0x025B) || nome.to_lowercase().contains("panel")
}

fn ripristina() -> [u8; 38] {
    let mut p = [0; 38];
    (p[0], p[1], p[37]) = (0x02, 0x64, 0xF0);
    p
}

fn accendi((scheda, n): Led, Colore(r, g, b): Colore) -> [u8; 38] {
    let (tipo, base) = match scheda {
        Scheda::Add => (0x65, 0),
        Scheda::OnBoard => (0x66, 4),
        Scheda::Slave => (0x67, 24),
        Scheda::Extra => (0x68, 44),
    };
    let mut p = [0; 38];
    (p[0], p[1], p[2], p[37]) = (0x02, tipo, base + n, 0xF0);
    p[n as usize + 4] = 0x80 | (b & 3) << 4 | (g & 3) << 2 | (r & 3);
    p
}

/// Che cosa deve mostrare un VIRPIL: i LED che mancano restano quelli del profilo.
type Luci = HashMap<Led, Colore>;

/// I pacchetti per portare un VIRPIL da quello che mostra `adesso` (None = non l'abbiamo mai toccato) a `luci`.
/// Se non si deve usare lo si lascia libero, e se non l'abbiamo mai toccato non gli si manda niente:
/// anche solo il ripristino cancellerebbe i colori messi da un altro programma.
fn pacchetti(adesso: &mut Option<Luci>, usa: bool, luci: &Luci) -> Vec<[u8; 38]> {
    if !usa && adesso.is_none() {
        return vec![];
    }
    let voluti = if usa { luci.clone() } else { Luci::new() };
    let mut p = vec![];
    // Per lasciare libero un LED bisogna ripristinarli tutti.
    let mut attuali = match adesso.take() {
        Some(a) if a.keys().all(|l| voluti.contains_key(l)) => a,
        _ => {
            p.push(ripristina());
            Luci::new()
        }
    };
    for (l, c) in voluti {
        if attuali.insert(l, c) != Some(c) {
            p.push(accendi(l, c));
        }
    }
    *adesso = Some(attuali);
    p
}

struct Aperto {
    pid: u16,
    tipo: Tipo,
    nome: String,
    hid: HidDevice,
    /// None = mai toccato, non si sa che cosa stia mostrando.
    mostra: Option<Luci>,
    /// Solo per gli Ursa Minor, che si comandano in un altro modo.
    ursa: Option<Option<Ursa>>,
    /// Solo per i pannelli Logitech: il modello e le luci accese.
    logitech: Option<(Logitech, Option<u8>)>,
    /// Solo per i VKB, con l'ora dell'ultimo pacchetto.
    vkb: Option<(Vkb, Option<Instant>)>,
    /// Se appena aperto dava il suo descrittore: quando smette è stato staccato.
    descritto: bool,
}

fn descrittore(hid: &HidDevice) -> Option<Vec<u8>> {
    let mut b = vec![0; MAX_REPORT_DESCRIPTOR_SIZE];
    let n = hid.get_report_descriptor(&mut b).ok()?;
    b.truncate(n);
    Some(b)
}

impl Aperto {
    fn manda(&self, p: &[u8]) -> hidapi::HidResult<()> {
        self.hid.send_feature_report(p)?;
        thread::sleep(TRA_PACCHETTI);
        Ok(())
    }

    /// Con `usa` falso lascia libero il dispositivo; se non l'abbiamo mai toccato resta com'è.
    /// `riposo` è il colore a cui si lasciano i VKB.
    fn mostra(&mut self, usa: bool, luci: &Luci, u: Ursa, riposo: Colore) -> hidapi::HidResult<()> {
        if let Some((vkb, mandato)) = &mut self.vkb {
            let manca = mandato.map_or(Duration::ZERO, |t| TRA_VKB.saturating_sub(t.elapsed()));
            if usa && !manca.is_zero() {
                return Ok(());
            }
            let luci = luci.iter().map(|((_, n), c)| (*n, *c)).collect();
            if let Some(p) = vkb.pacchetto(usa, &luci, riposo) {
                // Lasciandolo libero questo può essere l'ultimo pacchetto: non si può rimandare.
                thread::sleep(manca);
                self.hid.send_feature_report(&p)?;
                *mandato = Some(Instant::now());
            }
            return Ok(());
        }
        if let Some(adesso) = &mut self.ursa {
            if !usa && adesso.is_none() {
                return Ok(());
            }
            for p in ursa::pacchetti(adesso.take(), u) {
                self.hid.write(&p)?;
                thread::sleep(Duration::from_millis(2));
            }
            *adesso = Some(u);
            return Ok(());
        }
        if let Some((modello, adesso)) = &mut self.logitech {
            return modello.pacchetto(adesso, usa, luci).map_or(Ok(()), |p| self.hid.send_feature_report(&p));
        }
        pacchetti(&mut self.mostra, usa, luci).iter().try_for_each(|p| self.manda(p))
    }
}

pub fn colore_adesso(r: &Regola, da: Duration) -> Colore {
    r.al_passo(r.effetto.passo(da))
}

/// La regola in corso e da quando. È una per tutti: ogni luce ci reagisce a modo suo, ma negli stessi tempi.
struct Corso {
    regola: Option<Regola>,
    da: Instant,
    /// L'ultimo colpo di vibrazione: quando finisce, quanto è forte e quale situazione l'ha dato.
    colpo: Option<(Instant, u8, Condizione)>,
}

impl Corso {
    fn nuovo(ora: Instant) -> Self {
        Corso { regola: None, da: ora, colpo: None }
    }

    fn segui(&mut self, regola: Option<Regola>, ora: Instant) {
        if regola == self.regola {
            return;
        }
        // Cambiare un'impostazione della stessa regola non è una cosa nuova che succede.
        let nuova = regola.as_ref().map(|r| r.quando) != self.regola.as_ref().map(|r| r.quando);
        if let Some(r) = &regola
            && nuova
            && r.vibrazione == Vibrazione::Colpo
        {
            // Il colpo finisce anche se la regola dura meno.
            self.colpo = Some((ora + COLPO, r.forza, r.quando));
        }
        (self.regola, self.da) = (regola, ora);
    }

    /// Con `grezza` le scelte dell'utente per questo joystick non contano, come in `Config::reagisci`.
    fn ursa(&self, c: &Config, pid: u16, grezza: bool, ora: Instant) -> Ursa {
        let da = ora - self.da;
        let chi = Luce::Joystick(pid);
        let mia = c.reazione_adesso(&chi, grezza);
        let regola = self.regola.as_ref().filter(|r| mia.reagisce_a(r.quando));
        let impulsi = regola.filter(|r| r.vibrazione == Vibrazione::Impulsi);
        let vibra = match (impulsi, self.colpo) {
            // Il colpo può essere di una situazione già finita.
            (_, Some((fine, forza, quando))) if ora < fine && mia.reagisce_a(quando) => forza,
            (Some(r), _) if (da.as_millis() / COLPO.as_millis()).is_multiple_of(2) => r.forza,
            _ => 0,
        };
        let luce = regola.and_then(|r| {
            let colore = c.reagisci(&chi, r, 0, grezza)?;
            let effetto = if mia.lampeggia { r.effetto } else { Effetto::Fisso };
            Some(ursa::luce(&Regola { colore, effetto, ..r.clone() }, da))
        });
        let luce = luce.unwrap_or(ursa::percento(c.luce_ursa));
        Ursa { luce, vibra: ursa::percento(vibra) }
    }
}

/// Decide che cosa succede e aggiorna quello che si vede nella finestra.
/// Restituisce il LED dei VIRPIL da far lampeggiare, se l'utente ne sta cercando uno.
fn decidi(s: &mut Stato, corso: &mut Corso, ora: Instant) -> Option<Luci> {
    s.trova = s.trova.filter(|(_, fine)| *fine > ora);
    s.prova = s.prova.take().filter(|(_, fine)| *fine > ora);
    s.prova_grezza &= s.prova.is_some();

    s.attiva = match &s.frame {
        Some(f) if regole::in_gioco(f) => {
            s.motore.scegli(f, &s.config.regole, ora).map(|i| s.config.regole[i].quando)
        }
        _ => None,
    };
    let regola = match &s.prova {
        Some((r, _)) => Some(r.clone()),
        None => s.attiva.and_then(|c| s.config.regole.iter().find(|r| r.quando == c)).cloned(),
    };
    corso.segui(regola, ora);
    s.evento = corso.regola.as_ref().map(|r| colore_adesso(r, ora - corso.da));
    s.passo = corso.regola.as_ref().map_or(0, |r| r.effetto.passo(ora - corso.da));
    s.colore = s.evento.or(s.config.standard);
    // La ricerca riguarda solo i VIRPIL: strip e VKB continuano a seguire il gioco.
    s.trova.map(|(led, fine)| {
        let bianco = (fine - ora).as_millis() / 250 % 2 == 1;
        Luci::from([(led, if bianco { BIANCO } else { VIOLA })])
    })
}

/// I LED di un VIRPIL: il gioco, se lo segue, altrimenti i colori dell'utente. Quelli senza colore restano del profilo.
fn luci_virpil(s: &Stato, pid: u16) -> Luci {
    let evento = s.colore_per(&Luce::Joystick(pid));
    s.config.led.iter().filter_map(|l| Some((*l, evento.or(s.config.a_riposo(pid, *l))?))).collect()
}

/// I colori dei tasti dei pannelli (per PID). Ognuno segue le sue situazioni, senza guardare quelle dei joystick.
fn tasti(s: &mut Stato, da: Duration, ora: Instant) -> HashMap<u16, Luci> {
    s.trova_tasto = s.trova_tasto.filter(|t| t.2 > ora);
    let frame = s.frame.as_ref().filter(|f| regole::in_gioco(f));
    let mut pannelli: HashMap<u16, Luci> = HashMap::new();
    for t in &s.config.tasti {
        let mut regola = None;
        for r in &t.situazioni {
            let vale = match (&s.prova, frame) {
                (Some((p, _)), _) => p.quando == r.quando,
                (None, Some(f)) => s.motore.vale(f, r, ora),
                (None, None) => false,
            };
            if vale && regola.is_none() {
                regola = Some(r);
            }
        }
        if let Some(c) = regola.map(|r| colore_adesso(r, da)).or(t.riposo) {
            pannelli.entry(t.pid).or_default().insert(t.led, c);
        }
    }
    if let Some((pid, led, fine)) = s.trova_tasto {
        let bianco = (fine - ora).as_millis() / 250 % 2 == 1;
        pannelli.entry(pid).or_default().insert(led, if bianco { BIANCO } else { SPENTO });
    }
    pannelli
}

/// I LED di un VKB: il gioco, o i colori a riposo, tranne quello da trovare, che ha il posto anche se non è tra quelli scelti.
fn luci_vkb(c: &Config, pid: u16, evento: Option<Colore>, trova: Option<(Led, Colore)>) -> Luci {
    let mut led = c.luci_vkb(pid);
    if let Some(((_, n), _)) = trova
        && !led.contains(&n)
    {
        led.truncate(vkb::MASSIMO - 1);
        led.push(n);
    }
    let mut luci: Luci = led.into_iter().map(|n| {
        let led = (Scheda::OnBoard, n);
        (led, evento.or(c.a_riposo(pid, led)).unwrap_or(c.riposo_vkb))
    }).collect();
    luci.extend(trova.map(|((_, n), c)| ((Scheda::OnBoard, n), c)));
    luci
}

static FINITO: AtomicBool = AtomicBool::new(false);

/// Vero quando i joystick sono già tornati liberi.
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
    HidApi::disable_device_discovery();
    let mut api = match HidApi::new() {
        Ok(a) => a,
        Err(e) => {
            condiviso.lock().unwrap().errore_led = Some(format!("USB non disponibile: {e}"));
            return;
        }
    };
    let mut aperti: HashMap<CString, Aperto> = HashMap::new();
    let mut scartati = HashSet::new();
    let inizio = Instant::now();
    let (mut prossima_ricerca, mut prima) = (inizio, inizio);
    let mut corso = Corso::nuovo(inizio);

    loop {
        let ora = Instant::now();
        if ora - prima > SOSPESO {
            aperti.clear();
            prossima_ricerca = ora;
        }
        prima = ora;
        let (ricerca, pannelli, ferma, riposo, pausa, esci) = {
            let mut s = condiviso.lock().unwrap();
            let ferma = Ursa { luce: ursa::percento(s.config.luce_ursa), vibra: 0 };
            (decidi(&mut s, &mut corso, ora), tasti(&mut s, ora - inizio, ora), ferma, s.config.riposo_vkb, s.pausa, s.esci)
        };

        // In pausa (o uscendo) si rimettono i colori del profilo e si lascia libero il joystick.
        if pausa || esci {
            for a in aperti.values_mut() {
                let _ = a.mostra(false, &Luci::new(), ferma, riposo);
            }
            aperti.clear();
            condiviso.lock().unwrap().joystick.clear();
            if esci {
                return;
            }
            prossima_ricerca = ora;
            thread::sleep(Duration::from_millis(100));
            continue;
        }

        if ora >= prossima_ricerca {
            prossima_ricerca = ora + Duration::from_secs(3);
            let errore = cerca(&mut api, &mut aperti, &mut scartati);
            let mut s = condiviso.lock().unwrap();
            s.errore_led = errore;
            s.joystick = aperti.values().map(|a| Joystick { pid: a.pid, nome: a.nome.clone(), tipo: a.tipo }).collect();
            s.joystick.sort_by(|a, b| (&a.nome, a.pid).cmp(&(&b.nome, b.pid)));
        }

        let mut errore = None;
        aperti.retain(|_, a| {
            let (usa, luci_vkb, luci, ursa) = {
                let s = condiviso.lock().unwrap();
                let trova = s.trova_tasto.and_then(|(pid, led, _)| Some((led, *pannelli.get(&pid).filter(|_| pid == a.pid)?.get(&led)?)));
                let vkb = a.vkb.is_some().then(|| luci_vkb(&s.config, a.pid, s.colore_per(&Luce::Joystick(a.pid)), trova));
                let luci = ricerca.clone().unwrap_or_else(|| luci_virpil(&s, a.pid));
                // Mentre si cerca un LED non vibrano.
                let ursa = if ricerca.is_some() { ferma } else { corso.ursa(&s.config, a.pid, s.grezza(), ora) };
                (s.config.usa(a.pid, a.tipo.da_scegliere()), vkb, luci, ursa)
            };
            let esito = if let Some(luci) = luci_vkb {
                a.mostra(usa, &luci, ferma, riposo)
            } else if a.tipo.a_tasti() {
                // Finché nessun tasto ha un colore da mostrare il pannello resta libero.
                let luci = pannelli.get(&a.pid);
                a.mostra(usa && luci.is_some(), luci.unwrap_or(&Luci::new()), ferma, riposo)
            } else {
                a.mostra(usa, &luci, if usa { ursa } else { ferma }, riposo)
            };
            if let Err(e) = &esito {
                errore = Some(format!("{}: {e}", a.nome));
            }
            esito.is_ok()
        });
        if errore.is_some() {
            condiviso.lock().unwrap().errore_led = errore;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

/// Apre i joystick appena collegati e dimentica quelli staccati. Guarda solo VIRPIL, WINWING, VKB e i pannelli Logitech.
/// `scartati` sono le interfacce dei VKB che non comandano i LED: non serve riaprirle ogni volta.
fn cerca(api: &mut HidApi, aperti: &mut HashMap<CString, Aperto>, scartati: &mut HashSet<CString>) -> Option<String> {
    let marche = [VIRPIL, WINWING, SAITEK, VKB];
    if let Err(e) = api.reset_devices().and_then(|()| marche.iter().try_for_each(|m| api.add_devices(*m, 0))) {
        return Some(format!("Ricerca dei joystick: {e}"));
    }
    let trovati: Vec<_> = api
        .device_list()
        .filter(|d| match d.vendor_id() {
            VIRPIL => d.usage_page() == PAGINA_CONFIGURAZIONE,
            SAITEK => logitech::riconosci(d.product_id()).is_some(),
            VKB => !vkb::e_pedaliera(d.product_string().unwrap_or("")),
            // Qui i comandi passano dalla stessa interfaccia degli assi: pagina 1, uso 4 (joystick).
            _ => (d.usage_page(), d.usage()) == (1, 4) && ursa::riconosci(d.product_id(), d.product_string().unwrap_or("")),
        })
        .collect();
    let presente = |p: &CString| trovati.iter().any(|d| d.path() == p.as_c_str());
    // Chi è stato staccato e riattaccato in fretta è nell'elenco, ma non risponde più dalla vecchia apertura.
    aperti.retain(|p, a| presente(p) && (!a.descritto || descrittore(&a.hid).is_some()));
    scartati.retain(presente);
    let mut errore = None;
    for d in trovati {
        if aperti.contains_key(d.path()) || scartati.contains(d.path()) {
            continue;
        }
        let ursa = (d.vendor_id() == WINWING).then_some(None);
        let logitech = if d.vendor_id() == SAITEK { logitech::riconosci(d.product_id()) } else { None };
        let vkb = (d.vendor_id() == VKB).then(|| (Vkb::nuovo(d.product_id()), None));
        let nome = d.product_string().map_or("", str::trim);
        let nome = match nome {
            "" if ursa.is_some() => "Ursa Minor".to_string(),
            "" if vkb.is_some() => "VKB".to_string(),
            "" => logitech.map_or("VIRPIL", Logitech::nome).to_string(),
            n => n.to_string(),
        };
        match d.open_device(api) {
            Ok(hid) => {
                let descrittore = descrittore(&hid);
                if vkb.is_some() && !descrittore.as_deref().is_some_and(vkb::ha_i_led) {
                    scartati.insert(d.path().to_owned());
                    continue;
                }
                let tipo = match logitech {
                    Some(l) => Tipo::Logitech(l),
                    None if ursa.is_some() => Tipo::Ursa,
                    None if vkb.is_some() => Tipo::Vkb,
                    None if e_pannello(d.product_id(), &nome) => Tipo::PannelloVirpil,
                    None => Tipo::Virpil,
                };
                let logitech = logitech.map(|l| (l, None));
                let aperto = Aperto {
                    pid: d.product_id(),
                    tipo,
                    nome,
                    hid,
                    mostra: None,
                    ursa,
                    logitech,
                    vkb,
                    descritto: descrittore.is_some(),
                };
                aperti.insert(d.path().to_owned(), aperto);
            }
            Err(e) => errore = Some(format!("{nome}: {e}")),
        }
    }
    errore
}

#[cfg(test)]
mod prove {
    use super::*;
    use crate::reazioni::{Eccezione, Reazione};

    /// Gli esempi documentati da Virpil-Communicator.
    #[test]
    fn pacchetti_come_da_documentazione() {
        let p = accendi((Scheda::OnBoard, 3), Colore(3, 0, 3));
        assert_eq!((&p[..3], p[7], p[37]), (&[0x02, 0x66, 0x07][..], 0xB3, 0xF0));
        assert_eq!(p.iter().filter(|b| **b != 0).count(), 5);
        let p = accendi((Scheda::Slave, 14), Colore(0, 1, 1));
        assert_eq!((&p[..3], p[18]), (&[0x02, 0x67, 0x26][..], 0x94));
        let p = ripristina();
        assert_eq!((&p[..3], p[37]), (&[0x02, 0x64, 0x00][..], 0xF0));
    }

    #[test]
    fn i_pannelli_si_riconoscono() {
        for (pid, nome) in [(0x0259, "VPC Control Panel #1"), (0x825B, "VIRPIL"), (0x1234, "L-VPC CONTROL PANEL #3")] {
            assert!(e_pannello(pid, nome), "{pid:04X} {nome}");
        }
        for (pid, nome) in [(0x4391, "RIGHT VPC Stick MT-50CM3"), (0x0194, "VPC Throttle MT-50CM3"), (0x40CC, "VIRPIL")] {
            assert!(!e_pannello(pid, nome), "{pid:04X} {nome}");
        }
    }

    #[test]
    fn chi_non_si_usa_non_riceve_niente() {
        let led = (Scheda::OnBoard, 1);
        let (profilo, rosso) = (Luci::new(), Luci::from([(led, Colore(3, 0, 0))]));
        // Mai usato: niente all'arrivo, durante un evento, né in pausa o uscendo.
        let mut adesso = None;
        for m in [&profilo, &rosso, &profilo] {
            assert!(pacchetti(&mut adesso, false, m).is_empty());
        }
        assert_eq!(adesso, None);
        // Usato e poi tolto: si ripristina una volta sola, poi più niente.
        assert_eq!(pacchetti(&mut adesso, true, &rosso), [ripristina(), accendi(led, Colore(3, 0, 0))]);
        assert!(pacchetti(&mut adesso, true, &rosso).is_empty());
        assert_eq!(pacchetti(&mut adesso, false, &rosso), [ripristina()]);
        assert!(pacchetti(&mut adesso, false, &rosso).is_empty());
    }

    /// Il carrello su un tasto, i colpi su un altro, insieme e senza dipendere dalle regole dei joystick.
    #[test]
    fn ogni_tasto_segue_le_sue_situazioni() {
        use crate::{config::{Condizione::*, Config, Effetto, Tasto}, sc};
        let regola = |quando, colore, effetto| {
            let r = crate::config::regole_di_partenza().into_iter().find(|r| r.quando == quando).unwrap();
            Regola { colore, effetto, ..r }
        };
        let (rosso, verde, blu) = (Colore(3, 0, 0), Colore(0, 3, 0), Colore(0, 0, 3));
        let (uno, due) = ((Scheda::OnBoard, 1), (Scheda::OnBoard, 2));
        let carrello = vec![regola(CarrelloGiu, rosso, Effetto::Fisso), regola(CarrelloSu, verde, Effetto::Lento)];
        let config = Config {
            regole: vec![],
            tasti: vec![
                Tasto { pid: 7, led: uno, riposo: None, situazioni: carrello },
                Tasto { pid: 7, led: due, riposo: Some(blu), situazioni: vec![regola(Nav, rosso, Effetto::Fisso)] },
            ],
            ..Default::default()
        };
        let condiviso = Stato::nuovo(config);
        let mut s = condiviso.lock().unwrap();
        let (t, zero) = (Instant::now(), Duration::ZERO);
        let con = |gear: sc::VehicleComponentDeploymentState, modo: sc::VehicleMasterMode| {
            let volo = sc::VehicleFlight { state: Some(sc::VehicleFlightState { gear: Some(gear as i32), ..Default::default() }), ..Default::default() };
            let nave = sc::VehicleState {
                flight: Some(volo),
                master_mode: Some(sc::VehicleMasterModeState { mode: modo as i32, spooled: true }),
                ..Default::default()
            };
            Some(sc::TelemetryStreamResponse { vehicle: Some(sc::VehicleFrame { state: Some(nave) }), ..Default::default() })
        };
        use sc::{VehicleComponentDeploymentState as D, VehicleMasterMode as M};
        // Senza gioco resta solo il colore a riposo.
        assert_eq!(tasti(&mut s, zero, t), HashMap::from([(7, Luci::from([(due, blu)]))]));
        s.frame = con(D::Deployed, M::Navigation);
        assert_eq!(tasti(&mut s, zero, t), HashMap::from([(7, Luci::from([(uno, rosso), (due, rosso)]))]));
        s.frame = con(D::Retracted, M::Scm);
        assert_eq!(tasti(&mut s, zero, t), HashMap::from([(7, Luci::from([(uno, verde), (due, blu)]))]));
        let dopo = Duration::from_millis(600);
        assert_eq!(tasti(&mut s, dopo, t)[&7][&uno], Colore(0, 0, 0));
        // La prova accende solo i tasti che hanno quella situazione.
        s.prova = Some((regola(CarrelloGiu, blu, Effetto::Fisso), t + dopo));
        assert_eq!(tasti(&mut s, zero, t)[&7], Luci::from([(uno, rosso), (due, blu)]));
        s.prova = None;
        s.trova_tasto = Some((9, uno, t + dopo));
        assert_eq!(tasti(&mut s, zero, t)[&9].len(), 1);
        assert!(!tasti(&mut s, zero, t + dopo).contains_key(&9));
    }

    #[test]
    fn i_vkb_seguono_il_colore_dei_joystick() {
        let (rosso, tasto) = (Colore(3, 0, 0), |n| (Scheda::OnBoard, n));
        let mut c = Config::default();
        let tutti = |led: &[u8]| led.iter().map(|n| (tasto(*n), rosso)).collect::<Luci>();
        assert_eq!(luci_vkb(&c, 7, Some(rosso), None), tutti(&[10, 11, 0]));
        // Quello da trovare lampeggia da solo, anche se non è scelto, senza superare il massimo.
        for n in [11, 12] {
            let l = luci_vkb(&c, 7, Some(rosso), Some((tasto(n), BIANCO)));
            assert_eq!((l[&tasto(n)], l[&tasto(10)]), (BIANCO, rosso));
        }
        c.usa_led_vkb(7, 12, true);
        assert_eq!(luci_vkb(&c, 7, Some(rosso), Some((tasto(13), BIANCO))).len(), vkb::MASSIMO);
    }

    /// Mentre si cerca un LED dei VIRPIL il resto continua a seguire il gioco.
    #[test]
    fn la_ricerca_non_ferma_gli_altri() {
        let condiviso = Stato::nuovo(Config::default());
        let (mut s, t) = (condiviso.lock().unwrap(), Instant::now());
        let mut corso = Corso::nuovo(t);
        let fine = t + Duration::from_secs(1);
        let regola = crate::config::regole_di_partenza().remove(0);
        (s.trova, s.prova) = (Some(((Scheda::Add, 2), fine)), Some((regola.clone(), fine)));
        let luci = decidi(&mut s, &mut corso, t).unwrap();
        assert_eq!((luci.len(), luci.contains_key(&(Scheda::Add, 2)), s.colore), (1, true, Some(regola.colore)));
        assert!(decidi(&mut s, &mut corso, fine).is_none());
        assert_eq!(s.colore, None);
    }

    #[test]
    fn la_vibrazione_parte_e_si_ferma() {
        let t = Instant::now();
        let config = Config::default();
        let ursa = |c: &Corso, ora| c.ursa(&config, 7, false, ora);
        let ms = |n| t + Duration::from_millis(n);
        let mut r = crate::config::regole_di_partenza().remove(1);
        (r.vibrazione, r.forza) = (Vibrazione::Colpo, 100);

        // Un colpo dura il suo tempo anche se la regola finisce prima, e non si ripete.
        let mut c = Corso::nuovo(t);
        assert_eq!(ursa(&c, t), Ursa { luce: 102, vibra: 0 });
        c.segui(Some(r.clone()), t);
        assert_eq!(ursa(&c, ms(10)).vibra, 255);
        c.segui(None, ms(100));
        assert_eq!(ursa(&c, ms(300)), Ursa { luce: 102, vibra: 255 });
        assert_eq!(ursa(&c, ms(450)).vibra, 0);
        c.segui(Some(r.clone()), ms(500));
        assert_eq!(ursa(&c, ms(5000)).vibra, 0);
        // Cambiare la forza dall'editor non fa ripartire il colpo.
        c.segui(Some(Regola { forza: 30, ..r.clone() }), ms(5000));
        assert_eq!(ursa(&c, ms(5010)).vibra, 0);

        // A impulsi finché dura, poi più niente.
        r.vibrazione = Vibrazione::Impulsi;
        let mut c = Corso::nuovo(t);
        c.segui(Some(r.clone()), t);
        let vibra: Vec<u8> = [10, 410, 810, 1210].map(|n| ursa(&c, ms(n)).vibra).to_vec();
        assert_eq!(vibra, [255, 0, 255, 0]);
        c.segui(None, ms(1700));
        assert_eq!(ursa(&c, ms(1701)).vibra, 0);

        r.vibrazione = Vibrazione::No;
        c.segui(Some(r), ms(1800));
        assert_eq!(ursa(&c, ms(1810)).vibra, 0);
    }

    #[test]
    fn il_lampeggio_alterna_i_colori() {
        let mut r = crate::config::regole_di_partenza().remove(1);
        r.effetto = crate::config::Effetto::Lento;
        assert_eq!(colore_adesso(&r, Duration::from_millis(100)), r.colore);
        assert_eq!(colore_adesso(&r, Duration::from_millis(600)), r.alterna);
        assert_eq!(colore_adesso(&r, Duration::from_millis(1100)), r.colore);
        let (verde, blu) = (Colore(0, 3, 0), Colore(0, 0, 3));
        r.altri = vec![verde, blu];
        let visti = [100, 600, 1100, 1600, 2100].map(|n| colore_adesso(&r, Duration::from_millis(n)));
        assert_eq!(visti, [r.colore, r.alterna, verde, blu, r.colore]);
        r.effetto = Effetto::Fisso;
        assert_eq!(colore_adesso(&r, Duration::from_millis(1100)), r.colore);
    }

    /// Due Ursa Minor con scelte diverse, negli stessi tempi.
    #[test]
    fn ogni_ursa_reagisce_a_modo_suo() {
        let t = Instant::now();
        let ms = |n| t + Duration::from_millis(n);
        let mut r = crate::config::regole_di_partenza().remove(1);
        (r.colore, r.effetto, r.vibrazione, r.forza) = (Colore(3, 0, 0), Effetto::Lento, Vibrazione::Colpo, 100);
        let mut config = Config::default();
        let riposo = Ursa { luce: 102, vibra: 0 };
        let mut corso = Corso::nuovo(t);
        corso.segui(Some(r.clone()), t);
        let mut mia = Reazione::di_partenza(Luce::Joystick(7));
        let mostra = |config: &Config, corso: &Corso, pid, n| corso.ursa(config, pid, false, ms(n));

        // Senza lampeggio la luce sta ferma e la vibrazione non cambia.
        mia.lampeggia = false;
        config.imposta_reazione(mia.clone());
        assert_eq!([10, 600].map(|n| mostra(&config, &corso, 7, n)), [Ursa { luce: 255, vibra: 255 }, Ursa { luce: 255, vibra: 0 }]);
        assert_eq!(mostra(&config, &corso, 8, 600).luce, 0);
        mia.imposta(r.quando, Some(Eccezione::Colore(Colore(0, 1, 0))));
        config.imposta_reazione(mia.clone());
        assert_eq!([7, 8].map(|p| mostra(&config, &corso, p, 10).luce), [85, 255]);

        // Chi ignora la situazione non prende nemmeno il colpo, neanche se intanto è finita.
        mia.imposta(r.quando, Some(Eccezione::Ignora));
        config.imposta_reazione(mia.clone());
        assert_eq!(mostra(&config, &corso, 7, 10), riposo);
        corso.segui(None, ms(100));
        assert_eq!([7, 8].map(|p| mostra(&config, &corso, p, 200).vibra), [0, 255]);
        corso.segui(Some(r.clone()), ms(1000));
        config.reazioni.clear();
        // Tornando a seguirla a metà non riparte niente.
        assert_eq!([1300, 1450].map(|n| mostra(&config, &corso, 7, n).vibra), [255, 0]);

        mia = Reazione { segue: false, ..Reazione::di_partenza(Luce::Joystick(7)) };
        config.imposta_reazione(mia);
        assert_eq!(mostra(&config, &corso, 7, 1010), riposo);
        assert_eq!(corso.ursa(&config, 7, true, ms(1010)), Ursa { luce: 255, vibra: 255 });
    }

    /// Tutte le luci lampeggiano con lo stesso orologio della finestra, e la prova di una luce in sé finisce con la prova.
    #[test]
    fn le_luci_seguono_lo_stesso_orologio() {
        let condiviso = Stato::nuovo(Config::default());
        let (mut s, t) = (condiviso.lock().unwrap(), Instant::now());
        let ms = |n| t + Duration::from_millis(n);
        let mut corso = Corso::nuovo(t);
        let (rosso, blu, luce) = (Colore(3, 0, 0), Colore(0, 0, 3), Luce::Joystick(7));
        let r = crate::config::regole_di_partenza().remove(1);
        s.prova = Some((Regola { colore: rosso, alterna: blu, effetto: Effetto::Lento, ..r }, ms(900)));
        s.prova_grezza = true;
        for (n, atteso) in [(0, rosso), (600, blu)] {
            decidi(&mut s, &mut corso, ms(n));
            assert_eq!((s.evento, s.evento_per(&luce), s.prova_grezza), (Some(atteso), Some(atteso), true));
        }
        s.config.imposta_reazione(Reazione { lampeggia: false, ..Reazione::di_partenza(luce.clone()) });
        s.prova_grezza = false;
        assert_eq!((s.evento_per(&luce), s.evento_per(&Luce::Strip)), (Some(rosso), Some(blu)));
        s.prova_grezza = true;
        decidi(&mut s, &mut corso, ms(900));
        assert_eq!((s.evento_per(&luce), s.prova_grezza, s.passo), (None, false, 0));
    }

    /// Il colore della nave viene dopo le situazioni e prima dei colori a riposo.
    #[test]
    fn la_nave_colora_quando_non_succede_niente() {
        let condiviso = Stato::nuovo(Config::default());
        let mut s = condiviso.lock().unwrap();
        let (uno, due) = ((Scheda::Add, 1), (Scheda::OnBoard, 1));
        let (rosso, verde, arancio) = (Colore(3, 0, 0), Colore(0, 3, 0), Colore(3, 1, 0));
        s.config.personale_mut(7).colora(uno, Some(verde));
        s.config.navi.attivo = true;
        let nave = crate::sc::VehicleState { class_name: "DRAK_Cutlass_Black".into(), ..Default::default() };
        s.frame = Some(crate::sc::TelemetryStreamResponse { vehicle: Some(crate::sc::VehicleFrame { state: Some(nave) }), ..Default::default() });
        assert_eq!(luci_virpil(&s, 7), Luci::from([(uno, arancio), (due, arancio)]));
        // Anche chi non segue le situazioni, se l'utente l'ha scelto per la nave.
        s.config.imposta_reazione(Reazione { segue: false, ..Reazione::di_partenza(Luce::Strip) });
        assert_eq!(s.colore_per(&Luce::Strip), Some(arancio));
        s.fingi(Some(rosso));
        assert_eq!((luci_virpil(&s, 7)[&uno], s.colore_per(&Luce::Strip)), (rosso, Some(arancio)));
        s.fingi(None);
        s.config.navi.scegli(&Luce::Joystick(7), false);
        assert_eq!(luci_virpil(&s, 7), Luci::from([(uno, verde)]));
        // In piedi, o in pausa, tornano tutte com'erano.
        s.pausa = true;
        assert_eq!(s.colore_per(&Luce::Hue), None);
        (s.pausa, s.frame) = (false, None);
        assert_eq!(s.colore_per(&Luce::Hue), None);
    }

    /// Ogni LED ha il suo colore quando è tranquillo, e chi non segue il gioco li tiene sempre.
    #[test]
    fn i_colori_personali_stanno_a_parte_dal_gioco() {
        let condiviso = Stato::nuovo(Config::default());
        let mut s = condiviso.lock().unwrap();
        let (uno, due) = ((Scheda::Add, 1), (Scheda::OnBoard, 1));
        let (rosso, verde, blu) = (Colore(3, 0, 0), Colore(0, 3, 0), Colore(0, 0, 3));
        assert!(luci_virpil(&s, 7).is_empty());
        s.config.personale_mut(7).colora(uno, Some(verde));
        assert_eq!(luci_virpil(&s, 7), Luci::from([(uno, verde)]));
        s.config.standard = Some(blu);
        assert_eq!(luci_virpil(&s, 7), Luci::from([(uno, verde), (due, blu)]));
        // Gli altri joystick non c'entrano.
        assert_eq!(luci_virpil(&s, 8), Luci::from([(uno, blu), (due, blu)]));
        s.fingi(Some(rosso));
        assert_eq!(luci_virpil(&s, 7), Luci::from([(uno, rosso), (due, rosso)]));
        s.config.imposta_reazione(Reazione { segue: false, ..Reazione::di_partenza(Luce::Joystick(7)) });
        assert_eq!(luci_virpil(&s, 7), Luci::from([(uno, verde), (due, blu)]));
        assert_eq!(luci_virpil(&s, 8)[&uno], rosso);
        // Provando la luce in sé si vede comunque.
        s.prova_grezza = true;
        assert_eq!(luci_virpil(&s, 7)[&uno], rosso);
        s.fingi(None);

        s.config.standard = None;
        let base = (Scheda::OnBoard, s.config.luci_vkb(9)[0]);
        s.config.personale_mut(9).colora(base, Some(verde));
        let l = luci_vkb(&s.config, 9, None, None);
        assert_eq!(l[&base], verde);
        assert!(l.iter().filter(|(k, _)| **k != base).all(|(_, c)| *c == s.config.riposo_vkb));
    }
}
