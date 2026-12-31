//! I joystick VKB: pochi LED che si comandano a parte, sopra il profilo.
//! Formato dei pacchetti: github.com/ventorvar/pyvkb e github.com/h0useRus/JoystickGobloon
//! Numeri e tipi dei LED: github.com/MobiFlight/MobiFlight-Connector
//! Un LED comandato tiene l'ultimo colore finché il joystick non si ricollega: il profilo non si può rimettere.
use crate::config::{Colore, SPENTO};
use std::collections::BTreeMap;

pub const VKB: u16 = 0x231D;

/// I LED noti della serie Gladiator: numero e nome per l'utente.
pub const LUCI: [(u8, &str); 3] = [(10, "In cima all'impugnatura"), (11, "Accanto al cappello"), (0, "Base")];

/// Di più in un pacchetto solo il joystick non ne regge.
pub const MASSIMO: usize = 4;

const RAPPORTO: u8 = 0x59;
const LUNGO: usize = 129;
/// Un LED che non esiste, sempre in fondo: il joystick rovina l'ultimo della lista.
const FINTO: [u8; 4] = [99, 0, 0, 0];

/// Come sono fatti i LED dietro a un numero.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Genere {
    Rgb,
    Singolo,
    /// Due LED con lo stesso numero: il primo colore comanda quello blu (o verde), il secondo quello rosso.
    BluRosso,
    VerdeRosso,
}

fn genere(pid: u16, led: u8) -> Genere {
    match (pid, led) {
        (_, 0) => Genere::BluRosso,
        // Le manette S-TECS.
        (0x012B..=0x012E, 1..=3) => Genere::Rgb,
        (0x012B..=0x012E, 10) => Genere::BluRosso,
        // Le basi senza impugnatura: dal 10 cominciano i tasti dei moduli.
        (0x2200..=0x22FF, _) => Genere::VerdeRosso,
        (_, 10) => Genere::Rgb,
        (_, 11) => Genere::Singolo,
        _ => Genere::VerdeRosso,
    }
}

/// Un LED nel pacchetto: il numero e 24 bit con modo dei colori, modo del LED, secondo e primo colore.
fn voce(pid: u16, led: u8, colore: Colore) -> [u8; 4] {
    let livello = |c: u8| [0, 2, 5, 7][c.min(3) as usize];
    let Colore(r, g, b) = colore;
    let unisci = |r: u8, g: u8, b: u8| livello(r) | livello(g) << 3 | livello(b) << 6;
    // Dove il colore non si sceglie conta quanto è forte, su tutti i canali.
    let forte = |l: u8| unisci(l, l, l);
    let (primo, secondo): (u32, u32) = match genere(pid, led) {
        Genere::Rgb => (unisci(r, g, b), 0),
        Genere::Singolo => (forte(r.max(g).max(b)), 0),
        Genere::BluRosso | Genere::VerdeRosso => {
            // Il colore più debole si accende solo se conta: l'arancio resta rosso, viola e giallo li usano tutti e due.
            let altro = g.max(b);
            let se_conta = |c: u8| if c as u16 * 2 >= r.max(altro) as u16 { forte(c) } else { 0 };
            (se_conta(altro), se_conta(r))
        }
    };
    let colori = match (primo, secondo) {
        (_, 0) => 0,
        (0, _) => 1,
        _ => 4,
    };
    // Quelli verdi e rossi, spenti del tutto, resterebbero verde fioco.
    let acceso = (colore != SPENTO || genere(pid, led) == Genere::VerdeRosso) as u32;
    let [a, b, c, _] = (colori << 21 | acceso << 18 | secondo << 9 | primo).to_le_bytes();
    [led, a, b, c]
}

fn crc16(dati: &[u8]) -> u16 {
    dati.iter().fold(0xFFFF, |c, b| (0..8).fold(c ^ *b as u16, |c, _| if c & 1 == 1 { c >> 1 ^ 0xA001 } else { c >> 1 }))
}

fn pacchetto(pid: u16, luci: &BTreeMap<u8, Colore>, giro: u16) -> [u8; LUNGO] {
    let mut voci: Vec<[u8; 4]> = luci.iter().take(MASSIMO).map(|(l, c)| voce(pid, *l, *c)).collect();
    voci.push(FINTO);
    let mut p = [0; LUNGO];
    (p[0], p[1], p[2]) = (RAPPORTO, 0xA5, 0x0A);
    // Basta che questi due byte cambino da un pacchetto all'altro.
    p[5..7].copy_from_slice(&giro.to_le_bytes());
    p[7] = voci.len() as u8;
    p[8..8 + voci.len() * 4].copy_from_slice(voci.as_flattened());
    // Il joystick controlla solo questa parte.
    let crc = crc16(&p[5..5 + (voci.len() + 1) * 3]);
    p[3..5].copy_from_slice(&crc.to_le_bytes());
    p
}

/// Che cosa sta mostrando un VKB.
#[derive(Default)]
pub struct Vkb {
    pid: u16,
    /// None = mai toccato.
    mostra: Option<BTreeMap<u8, Colore>>,
    /// Messo a riposo e lasciato: finché non lo si usa di nuovo non riceve più niente.
    lasciato: bool,
    giro: u16,
}

impl Vkb {
    pub fn nuovo(pid: u16) -> Vkb {
        Vkb { pid, ..Default::default() }
    }

    /// Il prossimo pacchetto da mandare, se serve. Con `usa` falso i LED già usati vanno a riposo una volta sola.
    pub fn pacchetto(&mut self, usa: bool, luci: &BTreeMap<u8, Colore>, riposo: Colore) -> Option<[u8; LUNGO]> {
        let usa = usa && !luci.is_empty();
        self.lasciato &= !usa;
        let voluti = match &self.mostra {
            None if !usa => return None,
            Some(_) if !usa && self.lasciato => return None,
            // Chi esce dalla lista tiene il suo colore: prima lo si mette a riposo, al giro dopo si toglie.
            Some(m) if m.iter().any(|(l, c)| !(usa && luci.contains_key(l)) && *c != riposo) => {
                m.iter().map(|(l, c)| (*l, if usa && luci.contains_key(l) { *c } else { riposo })).collect()
            }
            Some(m) if !usa => m.clone(),
            _ => luci.clone(),
        };
        self.lasciato = !usa;
        if self.mostra.as_ref() == Some(&voluti) {
            return None;
        }
        self.giro = self.giro.wrapping_add(1);
        let p = pacchetto(self.pid, &voluti, self.giro);
        self.mostra = Some(voluti);
        Some(p)
    }
}

/// Se il descrittore HID ha il rapporto dei LED. Su Windows ogni interfaccia ha il suo, e uno solo lo contiene.
pub fn ha_i_led(descrittore: &[u8]) -> bool {
    let (mut i, mut rapporto) = (0, 0);
    while let Some(&voce) = descrittore.get(i) {
        let dati = if voce & 3 == 3 { 4 } else { voce as usize & 3 };
        match voce & 0xFC {
            0x84 => rapporto = descrittore.get(i + 1).copied().unwrap_or(0),
            0xB0 if rapporto == RAPPORTO => return true,
            _ => {}
        }
        i += 1 + dati;
    }
    false
}

/// Le pedaliere possono avere lo stesso rapporto, che serve anche a configurarle, ma non hanno LED.
pub fn e_pedaliera(nome: &str) -> bool {
    let nome = nome.to_lowercase();
    nome.contains("rudder") || nome.contains("pedal")
}

#[cfg(test)]
mod prove {
    use super::*;

    const EVO: u16 = 0x0200;
    const ROSSO: Colore = Colore(3, 0, 0);
    const VERDE: Colore = Colore(0, 3, 0);
    const BLU: Colore = Colore(0, 0, 3);

    /// Modo dei colori, modo del LED, secondo e primo colore (blu, verde, rosso: una cifra ottale l'uno).
    fn bit(pid: u16, led: u8, c: Colore) -> u32 {
        let v = voce(pid, led, c);
        assert_eq!(v[0], led);
        u32::from_le_bytes([v[1], v[2], v[3], 0])
    }

    #[test]
    fn ogni_led_ha_il_colore_che_sa_fare() {
        for (pid, led, colore, atteso) in [
            (EVO, 10, ROSSO, 0o01_000_007),
            (EVO, 10, Colore(3, 1, 0), 0o01_000_027),
            (EVO, 10, Colore(0, 2, 3), 0o01_000_750),
            (EVO, 10, SPENTO, 0),
            // Uno solo: si accende con qualunque colore.
            (EVO, 11, VERDE, 0o01_000_777),
            (EVO, 11, Colore(0, 0, 1), 0o01_000_222),
            (EVO, 0, BLU, 0o01_000_777),
            (EVO, 0, VERDE, 0o01_000_777),
            (EVO, 0, ROSSO, 0o11_777_000),
            (EVO, 0, Colore(3, 1, 0), 0o11_777_000),
            (EVO, 0, Colore(2, 0, 3), 0o41_555_777),
            (EVO, 0, SPENTO, 0),
            // I tasti di un modulo, verdi e rossi.
            (EVO, 12, ROSSO, 0o11_777_000),
            (EVO, 12, SPENTO, 0o01_000_000),
            (0x2204, 10, ROSSO, 0o11_777_000),
            // La manetta S-TECS.
            (0x012D, 2, VERDE, 0o01_000_070),
        ] {
            assert_eq!(bit(pid, led, colore), atteso, "{pid:04X} {led} {colore:?}");
        }
    }

    #[test]
    fn pacchetto_come_da_documentazione() {
        // Il valore di controllo di CRC-16/MODBUS.
        assert_eq!(crc16(b"123456789"), 0x4B37);
        let p = pacchetto(EVO, &BTreeMap::from([(10, ROSSO), (0, SPENTO)]), 0x3412);
        assert_eq!((&p[..3], &p[5..8]), (&[0x59, 0xA5, 0x0A][..], &[0x12, 0x34, 3][..]));
        assert_eq!(p[8..20], [0, 0, 0, 0, 10, 7, 0, 4, 99, 0, 0, 0]);
        assert_eq!(p[3..5], crc16(&p[5..17]).to_le_bytes());
        assert!(p[20..].iter().all(|b| *b == 0));
        // Mai più di quattro, e l'ultimo è sempre quello finto.
        let p = pacchetto(EVO, &(0..9).map(|l| (l, ROSSO)).collect(), 0);
        assert_eq!((p[7], &p[24..28], p[28]), (5, &FINTO[..], 0));
    }

    #[test]
    fn chi_non_si_usa_non_riceve_niente() {
        let mostra = |v: &Vkb| v.mostra.clone().unwrap();
        let tutti = |c| BTreeMap::from([(0, c), (10, c)]);
        let mut v = Vkb::nuovo(EVO);
        for c in [ROSSO, BLU] {
            assert!(v.pacchetto(false, &tutti(c), BLU).is_none() && v.mostra.is_none());
        }
        assert!(v.pacchetto(true, &BTreeMap::new(), BLU).is_none() && v.mostra.is_none());
        // Usato: solo quando cambia.
        assert!(v.pacchetto(true, &tutti(ROSSO), BLU).is_some());
        assert!(v.pacchetto(true, &tutti(ROSSO), BLU).is_none());
        // Un LED tolto dalla lista va prima a riposo.
        let uno = BTreeMap::from([(10, VERDE)]);
        assert!(v.pacchetto(true, &uno, BLU).is_some());
        assert_eq!(mostra(&v), BTreeMap::from([(0, BLU), (10, ROSSO)]));
        assert!(v.pacchetto(true, &uno, BLU).is_some());
        assert_eq!(mostra(&v), uno);
        assert!(v.pacchetto(true, &uno, BLU).is_none());
        // Tolto del tutto: a riposo una volta sola.
        assert!(v.pacchetto(false, &uno, BLU).is_some());
        assert_eq!(mostra(&v), BTreeMap::from([(10, BLU)]));
        assert!(v.pacchetto(false, &uno, BLU).is_none());
        // Nemmeno se si cambia il colore di riposo.
        assert!(v.pacchetto(false, &uno, ROSSO).is_none());
        assert!(v.pacchetto(true, &uno, ROSSO).is_some());
        assert!(v.pacchetto(false, &uno, ROSSO).is_some());
    }

    #[test]
    fn si_sceglie_l_interfaccia_con_i_led() {
        // Come li ricostruisce Windows: ogni rapporto con il suo numero (85) e il suo tipo (B2 = feature, 81 = input).
        let descrittore = |rapporto: u8, tipo: u8| {
            let inizio = [0x05, 0x01, 0x09, 0x04, 0xA1, 0x01, 0x85, 0x01, 0x75, 0x08, 0x95, 0x04, 0x81, 0x02];
            let fine = [0x26, 0x85, 0x59, 0x95, 0x80, tipo, 0x02, 0x01, 0xC0];
            [&inizio[..], &[0x85, rapporto], &fine].concat()
        };
        assert!(ha_i_led(&descrittore(0x59, 0xB2)));
        assert!(!ha_i_led(&descrittore(0x58, 0xB2)));
        assert!(!ha_i_led(&descrittore(0x59, 0x82)));
        assert!(!ha_i_led(&[]) && !ha_i_led(&[0x85]) && !ha_i_led(&[0xB2, 0x59]));
        assert!(e_pedaliera(" VKBsim T-Rudder ") && !e_pedaliera("VKBsim Gladiator EVO R"));
    }
}
