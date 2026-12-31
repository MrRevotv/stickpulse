//! I pannelli Flight Panel di Logitech (prima Saitek): Switch Panel e Multi Panel.
//! Formato dei pacchetti: github.com/bjanders/fpanels e github.com/saitek-xplane/saitek-plugin-xplane
//! Il Radio Panel non c'è: ha solo i numeri, nessuna luce.
use crate::config::{Colore, Led, SPENTO};
use std::collections::HashMap;

pub const SAITEK: u16 = 0x06A3;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Logitech {
    /// Tre luci del carrello, verdi e rosse.
    Switch,
    /// Otto tasti con una luce sola.
    Multi,
}

const VERDE: Colore = Colore(0, 3, 0);
const ROSSO: Colore = Colore(3, 0, 0);
/// Verde e rosso insieme.
const GIALLO: Colore = Colore(3, 3, 0);
const ACCESO: Colore = Colore(3, 3, 3);

pub fn riconosci(pid: u16) -> Option<Logitech> {
    match pid {
        0x0D67 => Some(Logitech::Switch),
        0x0D06 => Some(Logitech::Multi),
        _ => None,
    }
}

impl Logitech {
    pub fn nome(self) -> &'static str {
        match self {
            Logitech::Switch => "Flight Switch Panel",
            Logitech::Multi => "Flight Multi Panel",
        }
    }

    /// Nell'ordine dei bit.
    pub fn luci(self) -> &'static [&'static str] {
        match self {
            Logitech::Switch => &["Carrello N", "Carrello L", "Carrello R"],
            Logitech::Multi => &["AP", "HDG", "NAV", "IAS", "ALT", "VS", "APR", "REV"],
        }
    }

    pub fn colori(self) -> &'static [(Colore, &'static str)] {
        match self {
            Logitech::Switch => &[(VERDE, "Verde"), (ROSSO, "Rosso"), (GIALLO, "Giallo"), (SPENTO, "Spento")],
            Logitech::Multi => &[(ACCESO, "Acceso"), (SPENTO, "Spento")],
        }
    }

    /// Il colore più vicino tra quelli che sa fare. Il blu da solo non c'è: meglio giallo che niente.
    pub fn adatta(self, c: Colore) -> Colore {
        match (self, c.0 > 0, c.1 > 0) {
            _ if c == SPENTO => SPENTO,
            (Logitech::Multi, ..) => ACCESO,
            (_, true, false) => ROSSO,
            (_, false, true) => VERDE,
            _ => GIALLO,
        }
    }

    fn byte(self, luci: &HashMap<Led, Colore>) -> u8 {
        let quante = self.luci().len() as u8;
        let accese = luci.iter().filter(|((_, n), _)| (1..=quante).contains(n));
        accese.fold(0, |b, ((_, n), c)| {
            let c = self.adatta(*c);
            let bit = 1 << (n - 1);
            b | match self {
                Logitech::Multi if c == SPENTO => 0,
                Logitech::Multi => bit,
                Logitech::Switch => bit * (c.1 > 0) as u8 + (bit << 3) * (c.0 > 0) as u8,
            }
        })
    }

    /// Il pacchetto da mandare, se serve. `adesso` None = mai toccato, e se non si deve usare resta così.
    pub fn pacchetto(self, adesso: &mut Option<u8>, usa: bool, luci: &HashMap<Led, Colore>) -> Option<Vec<u8>> {
        if !usa && adesso.is_none() {
            return None;
        }
        let b = if usa { self.byte(luci) } else { 0 };
        if adesso.replace(b) == Some(b) {
            return None;
        }
        Some(match self {
            Logitech::Switch => vec![0, b],
            // Le luci viaggiano insieme alle dieci cifre, che restano spente (0x0F).
            Logitech::Multi => [&[0][..], &[0x0F; 10], &[b, 0]].concat(),
        })
    }
}

#[cfg(test)]
mod prove {
    use super::*;
    use crate::config::Scheda;

    fn luci(quali: &[(u8, Colore)]) -> HashMap<Led, Colore> {
        quali.iter().map(|(n, c)| ((Scheda::OnBoard, *n), *c)).collect()
    }

    /// I byte dei progetti da cui viene il formato.
    #[test]
    fn pacchetti_come_da_documentazione() {
        let tutte = |c| luci(&[(1, c), (2, c), (3, c)]);
        for (c, atteso) in [(VERDE, 0x07), (ROSSO, 0x38), (GIALLO, 0x3F), (Colore(3, 1, 0), 0x3F), (SPENTO, 0)] {
            assert_eq!(Logitech::Switch.pacchetto(&mut None, true, &tutte(c)), Some(vec![0, atteso]));
        }
        assert_eq!(Logitech::Switch.byte(&luci(&[(1, VERDE), (3, ROSSO), (4, ROSSO), (20, VERDE)])), 0x21);
        let p = Logitech::Multi.pacchetto(&mut None, true, &luci(&[(1, ROSSO), (8, ACCESO), (2, SPENTO)]));
        assert_eq!(p, Some(vec![0, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 0x81, 0]));
    }

    #[test]
    fn chi_non_si_usa_non_riceve_niente() {
        let (s, verde) = (Logitech::Switch, luci(&[(1, VERDE)]));
        let mut adesso = None;
        assert_eq!(s.pacchetto(&mut adesso, false, &verde), None);
        assert_eq!(s.pacchetto(&mut adesso, true, &verde), Some(vec![0, 1]));
        assert_eq!(s.pacchetto(&mut adesso, true, &verde), None);
        // Tolto: si spegne una volta sola.
        assert_eq!(s.pacchetto(&mut adesso, false, &verde), Some(vec![0, 0]));
        assert_eq!(s.pacchetto(&mut adesso, false, &verde), None);
    }

    #[test]
    fn ogni_colore_ha_il_suo_vicino() {
        for l in [Logitech::Switch, Logitech::Multi] {
            for (c, _) in l.colori() {
                assert_eq!(l.adatta(*c), *c);
            }
            for c in [Colore(0, 0, 3), Colore(0, 3, 3), Colore(2, 0, 3)] {
                let vicino = l.adatta(c);
                assert!(vicino != SPENTO && l.colori().iter().any(|v| v.0 == vicino));
            }
        }
    }
}
