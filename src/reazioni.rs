//! Come ogni luce reagisce al gioco. Di partenza tutte uguali: qui si salva solo quello che l'utente ha cambiato.
use crate::config::{Colore, Condizione, Config, Effetto, Regola, SPENTO};
use serde::{Deserialize, Serialize};

/// Una luce che segue le situazioni della pagina Colori. I pannelli non ci sono: hanno le loro, tasto per tasto.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Hash, Debug)]
pub enum Luce {
    /// Per PID.
    Joystick(u16),
    Strip,
    Hue,
    /// Una periferica di OpenRGB, per nome.
    Pc(String),
}

/// Che cosa fa una luce in una situazione, quando non fa come le altre.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Eccezione {
    /// Resta com'è quando non succede niente.
    Ignora,
    Colore(Colore),
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Reazione {
    pub luce: Luce,
    /// Falso = mostra sempre e solo i colori dell'utente.
    #[serde(default = "vero")]
    pub segue: bool,
    /// Falso = nelle situazioni che lampeggiano mostra un colore fisso.
    #[serde(default = "vero")]
    pub lampeggia: bool,
    #[serde(default, deserialize_with = "crate::config::comprensibili")]
    pub eccezioni: Vec<(Condizione, Eccezione)>,
}

fn vero() -> bool {
    true
}

impl Reazione {
    pub fn di_partenza(luce: Luce) -> Reazione {
        Reazione { luce, segue: true, lampeggia: true, eccezioni: vec![] }
    }

    pub fn eccezione(&self, quando: Condizione) -> Option<Eccezione> {
        self.eccezioni.iter().find(|e| e.0 == quando).map(|e| e.1)
    }

    /// Falso se in questa situazione la luce resta com'è.
    pub fn reagisce_a(&self, quando: Condizione) -> bool {
        self.segue && self.eccezione(quando) != Some(Eccezione::Ignora)
    }

    pub fn imposta(&mut self, quando: Condizione, e: Option<Eccezione>) {
        self.eccezioni.retain(|x| x.0 != quando);
        self.eccezioni.extend(e.map(|e| (quando, e)));
    }
}

impl Config {
    pub fn reazione(&self, luce: &Luce) -> Reazione {
        self.reazioni.iter().find(|r| r.luce == *luce).cloned().unwrap_or_else(|| Reazione::di_partenza(luce.clone()))
    }

    /// Quella che vale adesso: provando la luce in sé le scelte non contano.
    pub fn reazione_adesso(&self, luce: &Luce, grezza: bool) -> Reazione {
        if grezza { Reazione::di_partenza(luce.clone()) } else { self.reazione(luce) }
    }

    /// Una reazione uguale a quella di partenza non occupa posto.
    pub fn imposta_reazione(&mut self, r: Reazione) {
        self.reazioni.retain(|x| x.luce != r.luce);
        if r != Reazione::di_partenza(r.luce.clone()) {
            self.reazioni.push(r);
        }
    }

    /// Il colore di una luce mentre vale questa regola, None = quello che mostra quando non succede niente.
    /// `prima_meta` dice quale dei due colori si vede nel lampeggio. Con `grezza` si prova la luce in sé: le scelte non contano.
    pub fn reagisci(&self, luce: &Luce, r: &Regola, prima_meta: bool, grezza: bool) -> Option<Colore> {
        let mia = self.reazione_adesso(luce, grezza);
        if !mia.reagisce_a(r.quando) {
            return None;
        }
        let scelto = match mia.eccezione(r.quando) {
            Some(Eccezione::Colore(c)) => Some(c),
            _ => None,
        };
        let colore = scelto.unwrap_or(r.colore);
        if r.effetto == Effetto::Fisso {
            return Some(colore);
        }
        // Le Hue non reggono i lampeggi.
        if mia.lampeggia && *luce != Luce::Hue {
            return Some(if prima_meta { colore } else { r.alterna });
        }
        // Chi ha scelto lui lo spento vuole proprio quello.
        Some(if scelto.is_none() && colore == SPENTO { r.alterna } else { colore })
    }
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn ogni_luce_reagisce_a_modo_suo() {
        let (rosso, arancio, blu) = (Colore(3, 0, 0), Colore(3, 1, 0), Colore(0, 0, 3));
        let mut c = Config::default();
        let mut r = c.regole.iter().find(|r| r.effetto == Effetto::Veloce).unwrap().clone();
        (r.colore, r.alterna) = (rosso, blu);
        let (stick, pc) = (Luce::Joystick(7), Luce::Pc("Dissipatore".into()));
        assert_eq!([true, false].map(|m| c.reagisci(&pc, &r, m, false)), [Some(rosso), Some(blu)]);
        assert_eq!([true, false].map(|m| c.reagisci(&Luce::Hue, &r, m, false)), [Some(rosso); 2]);

        let mut mia = c.reazione(&pc);
        mia.lampeggia = false;
        c.imposta_reazione(mia.clone());
        assert_eq!([true, false].map(|m| c.reagisci(&pc, &r, m, false)), [Some(rosso); 2]);
        assert_eq!(c.reagisci(&stick, &r, false, false), Some(blu));
        mia.imposta(r.quando, Some(Eccezione::Colore(arancio)));
        c.imposta_reazione(mia.clone());
        assert_eq!(c.reagisci(&pc, &r, false, false), Some(arancio));
        mia.imposta(r.quando, Some(Eccezione::Ignora));
        c.imposta_reazione(mia.clone());
        assert_eq!((c.reagisci(&pc, &r, true, false), c.reagisci(&pc, &r, false, true)), (None, Some(blu)));

        // Di una situazione che comincia da spento resta l'altro colore, ma lo spento scelto dall'utente resta spento.
        r.colore = SPENTO;
        mia.imposta(r.quando, None);
        c.imposta_reazione(mia.clone());
        assert_eq!(c.reagisci(&pc, &r, true, false), Some(blu));
        mia.imposta(r.quando, Some(Eccezione::Colore(SPENTO)));
        c.imposta_reazione(mia.clone());
        assert_eq!(c.reagisci(&pc, &r, false, false), Some(SPENTO));

        // Si salva e si rilegge, e tornando come le altre sparisce.
        let c2: Config = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!(c2.reazioni, c.reazioni);
        c.imposta_reazione(Reazione::di_partenza(pc));
        assert!(c.reazioni.is_empty());
    }
}
