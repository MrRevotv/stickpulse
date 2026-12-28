//! Parla con i joystick VIRPIL via USB. Un thread solo decide il colore e lo manda, e solo quando cambia.
//! Formato dei pacchetti: github.com/charliefoxtwo/Virpil-Communicator
use crate::{
    Condiviso, Joystick, Stato,
    config::{Colore, Effetto, Led, Regola, Scheda},
    regole,
};
use hidapi::{HidApi, HidDevice};
use std::{
    collections::HashMap,
    ffi::CString,
    thread,
    time::{Duration, Instant},
};

const VIRPIL: u16 = 0x3344;
const PAGINA_CONFIGURAZIONE: u16 = 0xFF00;
/// La pausa che usa anche il programma VIRPIL (FeatureReportDelay).
const TRA_PACCHETTI: Duration = Duration::from_millis(10);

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

/// Che cosa devono mostrare i joystick adesso.
#[derive(Clone, PartialEq, Debug)]
enum Mostra {
    Profilo,
    Luci(Vec<Led>, Colore),
}

struct Aperto {
    pid: u16,
    nome: String,
    hid: HidDevice,
    /// None = non si sa che cosa stia mostrando.
    mostra: Option<HashMap<Led, Colore>>,
}

impl Aperto {
    fn manda(&self, p: &[u8]) -> hidapi::HidResult<()> {
        self.hid.send_feature_report(p)?;
        thread::sleep(TRA_PACCHETTI);
        Ok(())
    }

    fn mostra(&mut self, m: &Mostra) -> hidapi::HidResult<()> {
        let voluti: HashMap<Led, Colore> = match m {
            Mostra::Profilo => HashMap::new(),
            Mostra::Luci(led, c) => led.iter().map(|l| (*l, *c)).collect(),
        };
        // Per lasciare libero un LED bisogna ripristinarli tutti.
        let mut attuali = match self.mostra.take() {
            Some(a) if a.keys().all(|l| voluti.contains_key(l)) => a,
            _ => {
                self.manda(&ripristina())?;
                HashMap::new()
            }
        };
        for (l, c) in voluti {
            if attuali.get(&l) != Some(&c) {
                self.manda(&accendi(l, c))?;
                attuali.insert(l, c);
            }
        }
        self.mostra = Some(attuali);
        Ok(())
    }
}

pub fn colore_adesso(r: &Regola, da: Duration) -> Colore {
    let mezzo = match r.effetto {
        Effetto::Fisso => return r.colore,
        Effetto::Lento => 500,
        Effetto::Veloce => 125,
    };
    if (da.as_millis() / mezzo).is_multiple_of(2) { r.colore } else { r.alterna }
}

/// Decide che cosa mostrare e aggiorna quello che si vede nella finestra.
fn decidi(s: &mut Stato, inizio: &mut (Option<Regola>, Instant), ora: Instant) -> Mostra {
    s.trova = s.trova.filter(|(_, fine)| *fine > ora);
    s.prova = s.prova.take().filter(|(_, fine)| *fine > ora);

    s.attiva = match &s.frame {
        Some(f) if regole::in_gioco(f) => {
            s.motore.scegli(f, &s.config.regole, ora).map(|i| s.config.regole[i].quando)
        }
        _ => None,
    };
    if let Some((led, fine)) = s.trova {
        let bianco = (fine - ora).as_millis() / 250 % 2 == 1;
        return Mostra::Luci(vec![led], if bianco { Colore(3, 3, 3) } else { Colore(3, 0, 3) });
    }
    let regola = match &s.prova {
        Some((r, _)) => Some(r.clone()),
        None => s.attiva.and_then(|c| s.config.regole.iter().find(|r| r.quando == c)).cloned(),
    };
    if regola != inizio.0 {
        *inizio = (regola.clone(), ora);
    }
    s.colore = match &regola {
        Some(r) => Some(colore_adesso(r, ora - inizio.1)),
        None => s.config.standard,
    };
    match s.colore {
        Some(c) if !s.config.led.is_empty() => Mostra::Luci(s.config.led.clone(), c),
        _ => Mostra::Profilo,
    }
}

pub fn avvia(condiviso: Condiviso) -> thread::JoinHandle<()> {
    thread::spawn(move || lavora(&condiviso))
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
    let mut prossima_ricerca = Instant::now();
    let mut inizio = (None, Instant::now());

    loop {
        let ora = Instant::now();
        let (mostra, esclusi, pausa, esci) = {
            let mut s = condiviso.lock().unwrap();
            (decidi(&mut s, &mut inizio, ora), s.config.esclusi.clone(), s.pausa, s.esci)
        };

        // In pausa (o uscendo) si rimettono i colori del profilo e si lascia libero il joystick.
        if pausa || esci {
            for a in aperti.values_mut() {
                let _ = a.mostra(&Mostra::Profilo);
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
            let errore = cerca(&mut api, &mut aperti);
            let mut s = condiviso.lock().unwrap();
            s.errore_led = errore;
            s.joystick = aperti.values().map(|a| Joystick { pid: a.pid, nome: a.nome.clone() }).collect();
            s.joystick.sort_by(|a, b| (&a.nome, a.pid).cmp(&(&b.nome, b.pid)));
        }

        let mut errore = None;
        aperti.retain(|_, a| {
            let m = if esclusi.contains(&a.pid) { &Mostra::Profilo } else { &mostra };
            let esito = a.mostra(m);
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

/// Apre i joystick appena collegati e dimentica quelli staccati. Guarda solo i dispositivi VIRPIL.
fn cerca(api: &mut HidApi, aperti: &mut HashMap<CString, Aperto>) -> Option<String> {
    if let Err(e) = api.reset_devices().and_then(|()| api.add_devices(VIRPIL, 0)) {
        return Some(format!("Ricerca dei joystick: {e}"));
    }
    let trovati: Vec<_> = api.device_list().filter(|d| d.usage_page() == PAGINA_CONFIGURAZIONE).collect();
    aperti.retain(|p, _| trovati.iter().any(|d| d.path() == p.as_c_str()));
    let mut errore = None;
    for d in trovati {
        if aperti.contains_key(d.path()) {
            continue;
        }
        let nome = d.product_string().unwrap_or("VIRPIL").trim().to_string();
        match d.open_device(api) {
            Ok(hid) => {
                aperti.insert(d.path().to_owned(), Aperto { pid: d.product_id(), nome, hid, mostra: None });
            }
            Err(e) => errore = Some(format!("{nome}: {e}")),
        }
    }
    errore
}

#[cfg(test)]
mod prove {
    use super::*;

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
    fn il_lampeggio_alterna_i_due_colori() {
        let mut r = crate::config::regole_di_partenza().remove(1);
        r.effetto = Effetto::Lento;
        assert_eq!(colore_adesso(&r, Duration::from_millis(100)), r.colore);
        assert_eq!(colore_adesso(&r, Duration::from_millis(600)), r.alterna);
        assert_eq!(colore_adesso(&r, Duration::from_millis(1100)), r.colore);
    }
}
