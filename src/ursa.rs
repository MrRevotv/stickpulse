//! Gli Ursa Minor di WINWING (WINCTRL): una sola luce bianca nella base e un motore nell'impugnatura.
//! Formato dei pacchetti: github.com/rswilem/winctrl-xplane-plugin e github.com/rtroncoso/ursa-minor-ffb
//! Questo comando vale subito e non scrive niente nella memoria del joystick.
use crate::config::{Colore, Regola};
use std::time::Duration;

pub const WINWING: u16 = 0x4098;
/// Airline, Fighter e Space, sinistro e destro.
const MODELLI: std::ops::RangeInclusive<u16> = 0xBC27..=0xBC2C;

const BASE: (u8, u8) = (0x20, 0xBB);
/// Il PID non dice sempre il modello giusto: si scrive a tutte le impugnature e risponde quella che c'è.
const IMPUGNATURE: std::ops::RangeInclusive<u8> = 0x07..=0x0C;

/// Quanto dura un colpo di vibrazione, e metà di un impulso di quella continua.
pub const COLPO: Duration = Duration::from_millis(400);

/// Luce e vibrazione, da 0 a 255.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Ursa {
    pub luce: u8,
    pub vibra: u8,
}

pub fn riconosci(pid: u16, nome: &str) -> bool {
    let nome = nome.to_uppercase();
    MODELLI.contains(&pid) || nome.contains("URSA MINOR") && nome.contains("JOYSTICK")
}

fn pacchetto((chi, famiglia): (u8, u8), valore: u8) -> [u8; 14] {
    let mut p = [0; 14];
    (p[0], p[1], p[2], p[5], p[6], p[8]) = (0x02, chi, famiglia, 0x03, 0x49, valore);
    p
}

/// I pacchetti per passare da quello che c'era a quello che serve.
pub fn pacchetti(prima: Option<Ursa>, dopo: Ursa) -> Vec<[u8; 14]> {
    let mut p = vec![];
    if prima.map(|u| u.luce) != Some(dopo.luce) {
        p.push(pacchetto(BASE, dopo.luce));
    }
    if prima.map(|u| u.vibra) != Some(dopo.vibra) {
        p.extend(IMPUGNATURE.map(|i| pacchetto((i, 0xBF), dopo.vibra)));
    }
    p
}

pub fn percento(p: u8) -> u8 {
    (p.min(100) as u16 * 255 / 100) as u8
}

/// La luce è solo bianca: di un colore conta quanto è forte.
fn forza(c: Colore) -> u8 {
    c.0.max(c.1).max(c.2).min(3) * 85
}

pub fn luce(r: &Regola, da: Duration) -> u8 {
    let (colori, passo) = (r.colori(), r.effetto.passo(da));
    let uguali = colori.iter().all(|c| forza(*c) == forza(r.colore));
    // Colori tutti ugualmente forti qui sarebbero una luce ferma.
    if uguali && !passo.is_multiple_of(2) { 0 } else { forza(r.al_passo(passo)) }
}

#[cfg(test)]
mod prove {
    use super::*;
    use crate::config::{Effetto, SPENTO, regole_di_partenza};

    /// Gli stessi byte dei due progetti da cui viene il formato.
    #[test]
    fn pacchetti_come_da_documentazione() {
        let p = pacchetti(None, Ursa { luce: 128, vibra: 0x19 });
        assert_eq!(p.len(), 7);
        assert_eq!(p[0], [0x02, 0x20, 0xBB, 0, 0, 0x03, 0x49, 0, 128, 0, 0, 0, 0, 0]);
        assert_eq!(p[1], [0x02, 0x07, 0xBF, 0, 0, 0x03, 0x49, 0, 0x19, 0, 0, 0, 0, 0]);
        assert_eq!(p[6][1], 0x0C);
    }

    #[test]
    fn si_manda_solo_quello_che_cambia() {
        let u = Ursa { luce: 10, vibra: 20 };
        assert!(pacchetti(Some(u), u).is_empty());
        assert_eq!(pacchetti(Some(u), Ursa { luce: 0, ..u }).len(), 1);
        assert_eq!(pacchetti(Some(u), Ursa { vibra: 0, ..u }).len(), 6);
    }

    #[test]
    fn riconosce_i_joystick_e_non_le_manette() {
        assert!(riconosci(0xBC2B, ""));
        assert!(riconosci(0x1234, "WINCTRL Ursa Minor Space Joystick R"));
        assert!(!riconosci(0xB920, "URSA MINOR 32 Throttle Metal L"));
    }

    #[test]
    fn il_lampeggio_si_vede_anche_in_bianco() {
        let mut r = regole_di_partenza().remove(0);
        (r.effetto, r.colore) = (Effetto::Lento, Colore(3, 0, 0));
        let meta = Duration::from_millis(600);
        for (alterna, atteso) in [(SPENTO, 0), (Colore(0, 0, 3), 0), (Colore(1, 1, 1), 85)] {
            r.alterna = alterna;
            assert_eq!((luce(&r, Duration::ZERO), luce(&r, meta)), (255, atteso));
        }
        // Tre colori ugualmente forti, poi con uno più debole.
        let passi = |r: &Regola| [0, 1, 2, 3].map(|n| luce(r, Duration::from_millis(500 * n + 100)));
        (r.alterna, r.altri) = (Colore(0, 0, 3), vec![Colore(0, 3, 0)]);
        assert_eq!(passi(&r), [255, 0, 255, 0]);
        r.altri = vec![Colore(0, 1, 0)];
        assert_eq!(passi(&r), [255, 255, 85, 255]);
        r.altri.clear();
        (r.colore, r.alterna) = (SPENTO, Colore(3, 3, 3));
        assert_eq!((luce(&r, Duration::ZERO), luce(&r, meta)), (0, 255));
    }
}
