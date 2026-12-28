//! Parla con i joystick via USB. Un thread solo decide che cosa mostrare e lo manda, e solo quando cambia.
//! Formato dei pacchetti VIRPIL: github.com/charliefoxtwo/Virpil-Communicator
use crate::{
    Condiviso, Joystick, Stato,
    config::{Colore, Led, Regola, Scheda, Vibrazione},
    regole,
    ursa::{self, COLPO, Ursa, WINWING},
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

/// Che cosa devono mostrare i joystick VIRPIL adesso.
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
    /// Solo per gli Ursa Minor, che si comandano in un altro modo.
    ursa: Option<Option<Ursa>>,
}

impl Aperto {
    fn manda(&self, p: &[u8]) -> hidapi::HidResult<()> {
        self.hid.send_feature_report(p)?;
        thread::sleep(TRA_PACCHETTI);
        Ok(())
    }

    /// Un Ursa Minor escluso resta come l'ha lasciato SimAppPro.
    fn mai_toccato(&self) -> bool {
        self.ursa == Some(None)
    }

    fn mostra(&mut self, m: &Mostra, u: Ursa) -> hidapi::HidResult<()> {
        if let Some(adesso) = &mut self.ursa {
            for p in ursa::pacchetti(adesso.take(), u) {
                self.hid.write(&p)?;
                thread::sleep(Duration::from_millis(2));
            }
            *adesso = Some(u);
            return Ok(());
        }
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
    if r.effetto.prima_meta(da) { r.colore } else { r.alterna }
}

/// La regola in corso: da quando, e fino a quando dura il colpo di vibrazione che ha dato.
struct Corso {
    regola: Option<Regola>,
    da: Instant,
    colpo: Option<(Instant, u8)>,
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
            self.colpo = Some((ora + COLPO, r.forza));
        }
        (self.regola, self.da) = (regola, ora);
    }

    fn ursa(&self, ferma: u8, ora: Instant) -> Ursa {
        let da = ora - self.da;
        let impulsi = self.regola.as_ref().filter(|r| r.vibrazione == Vibrazione::Impulsi);
        let vibra = match (impulsi, self.colpo) {
            (_, Some((fine, forza))) if ora < fine => forza,
            (Some(r), _) if (da.as_millis() / COLPO.as_millis()).is_multiple_of(2) => r.forza,
            _ => 0,
        };
        let luce = self.regola.as_ref().map_or(ursa::percento(ferma), |r| ursa::luce(r, da));
        Ursa { luce, vibra: ursa::percento(vibra) }
    }
}

/// Decide che cosa mostrare e aggiorna quello che si vede nella finestra.
fn decidi(s: &mut Stato, corso: &mut Corso, ora: Instant) -> (Mostra, Ursa) {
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
        let ferma = Ursa { luce: ursa::percento(s.config.luce_ursa), vibra: 0 };
        return (Mostra::Luci(vec![led], if bianco { Colore(3, 3, 3) } else { Colore(3, 0, 3) }), ferma);
    }
    let regola = match &s.prova {
        Some((r, _)) => Some(r.clone()),
        None => s.attiva.and_then(|c| s.config.regole.iter().find(|r| r.quando == c)).cloned(),
    };
    corso.segui(regola, ora);
    s.colore = match &corso.regola {
        Some(r) => Some(colore_adesso(r, ora - corso.da)),
        None => s.config.standard,
    };
    let luci = match s.colore {
        Some(c) if !s.config.led.is_empty() => Mostra::Luci(s.config.led.clone(), c),
        _ => Mostra::Profilo,
    };
    (luci, corso.ursa(s.config.luce_ursa, ora))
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
    let mut corso = Corso::nuovo(Instant::now());

    loop {
        let ora = Instant::now();
        let ((mostra, ursa), ferma, esclusi, pausa, esci) = {
            let mut s = condiviso.lock().unwrap();
            let ferma = Ursa { luce: ursa::percento(s.config.luce_ursa), vibra: 0 };
            (decidi(&mut s, &mut corso, ora), ferma, s.config.esclusi.clone(), s.pausa, s.esci)
        };

        // In pausa (o uscendo) si rimettono i colori del profilo e si lascia libero il joystick.
        if pausa || esci {
            for a in aperti.values_mut().filter(|a| !a.mai_toccato()) {
                let _ = a.mostra(&Mostra::Profilo, ferma);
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
            s.joystick = aperti.values().map(|a| Joystick { pid: a.pid, nome: a.nome.clone(), ursa: a.ursa.is_some() }).collect();
            s.joystick.sort_by(|a, b| (&a.nome, a.pid).cmp(&(&b.nome, b.pid)));
        }

        let mut errore = None;
        aperti.retain(|_, a| {
            let esito = match esclusi.contains(&a.pid) {
                true if a.mai_toccato() => Ok(()),
                true => a.mostra(&Mostra::Profilo, ferma),
                false => a.mostra(&mostra, ursa),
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

/// Apre i joystick appena collegati e dimentica quelli staccati. Guarda solo VIRPIL e WINWING.
fn cerca(api: &mut HidApi, aperti: &mut HashMap<CString, Aperto>) -> Option<String> {
    if let Err(e) = api
        .reset_devices()
        .and_then(|()| api.add_devices(VIRPIL, 0))
        .and_then(|()| api.add_devices(WINWING, 0)) {
        return Some(format!("Ricerca dei joystick: {e}"));
    }
    let trovati: Vec<_> = api
        .device_list()
        .filter(|d| match d.vendor_id() {
            VIRPIL => d.usage_page() == PAGINA_CONFIGURAZIONE,
            // Qui i comandi passano dalla stessa interfaccia degli assi: pagina 1, uso 4 (joystick).
            _ => (d.usage_page(), d.usage()) == (1, 4) && ursa::riconosci(d.product_id(), d.product_string().unwrap_or("")),
        })
        .collect();
    aperti.retain(|p, _| trovati.iter().any(|d| d.path() == p.as_c_str()));
    let mut errore = None;
    for d in trovati {
        if aperti.contains_key(d.path()) {
            continue;
        }
        let ursa = (d.vendor_id() == WINWING).then_some(None);
        let nome = d.product_string().map_or("", str::trim);
        let nome = match nome {
            "" if ursa.is_some() => "Ursa Minor".to_string(),
            "" => "VIRPIL".to_string(),
            n => n.to_string(),
        };
        match d.open_device(api) {
            Ok(hid) => {
                aperti.insert(d.path().to_owned(), Aperto { pid: d.product_id(), nome, hid, mostra: None, ursa });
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
    fn la_vibrazione_parte_e_si_ferma() {
        let t = Instant::now();
        let ms = |n| t + Duration::from_millis(n);
        let mut r = crate::config::regole_di_partenza().remove(1);
        (r.vibrazione, r.forza) = (Vibrazione::Colpo, 100);

        // Un colpo dura il suo tempo anche se la regola finisce prima, e non si ripete.
        let mut c = Corso::nuovo(t);
        assert_eq!(c.ursa(40, t), Ursa { luce: 102, vibra: 0 });
        c.segui(Some(r.clone()), t);
        assert_eq!(c.ursa(40, ms(10)).vibra, 255);
        c.segui(None, ms(100));
        assert_eq!(c.ursa(40, ms(300)), Ursa { luce: 102, vibra: 255 });
        assert_eq!(c.ursa(40, ms(450)).vibra, 0);
        c.segui(Some(r.clone()), ms(500));
        assert_eq!(c.ursa(40, ms(5000)).vibra, 0);
        // Cambiare la forza dall'editor non fa ripartire il colpo.
        c.segui(Some(Regola { forza: 30, ..r.clone() }), ms(5000));
        assert_eq!(c.ursa(40, ms(5010)).vibra, 0);

        // A impulsi finché dura, poi più niente.
        r.vibrazione = Vibrazione::Impulsi;
        let mut c = Corso::nuovo(t);
        c.segui(Some(r.clone()), t);
        let vibra: Vec<u8> = [10, 410, 810, 1210].map(|n| c.ursa(40, ms(n)).vibra).to_vec();
        assert_eq!(vibra, [255, 0, 255, 0]);
        c.segui(None, ms(1700));
        assert_eq!(c.ursa(40, ms(1701)).vibra, 0);

        r.vibrazione = Vibrazione::No;
        c.segui(Some(r), ms(1800));
        assert_eq!(c.ursa(40, ms(1810)).vibra, 0);
    }

    #[test]
    fn il_lampeggio_alterna_i_due_colori() {
        let mut r = crate::config::regole_di_partenza().remove(1);
        r.effetto = crate::config::Effetto::Lento;
        assert_eq!(colore_adesso(&r, Duration::from_millis(100)), r.colore);
        assert_eq!(colore_adesso(&r, Duration::from_millis(600)), r.alterna);
        assert_eq!(colore_adesso(&r, Duration::from_millis(1100)), r.colore);
    }
}
