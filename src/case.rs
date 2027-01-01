//! Le case produttrici delle navi e il loro colore.
use crate::{config::{Colore, Config}, reazioni::Luce, regole, sc};
use serde::{Deserialize, Serialize};

pub struct Casa {
    /// Come comincia il nome interno delle sue navi: "DRAK_Cutlass_Black".
    pub sigla: &'static str,
    pub nome: &'static str,
    /// Una parte del nome che manda il gioco, in minuscolo.
    chiave: &'static str,
    pub colore: Colore,
}

const fn casa(sigla: &'static str, nome: &'static str, chiave: &'static str, colore: Colore) -> Casa {
    Casa { sigla, nome, chiave, colore }
}

/// I colori sono quelli degli schermi di bordo di ogni casa, raccolti dal progetto StarMFD (licenza MIT) e resi più vivi:
/// sui LED un colore pallido sembra bianco. Per Grey's Market e Vanduul non ce n'è uno nel gioco.
pub const CASE: [Casa; 19] = [
    casa("AEGS", "Aegis Dynamics", "aegis", Colore(0, 3, 3)),
    casa("ANVL", "Anvil Aerospace", "anvil", Colore(0, 3, 1)),
    casa("XNAA", "Aopoa", "aopoa", Colore(0, 2, 3)),
    casa("ARGO", "Argo Astronautics", "argo", Colore(3, 1, 0)),
    casa("BANU", "Banu", "banu", Colore(3, 1, 0)),
    casa("CNOU", "Consolidated Outland", "consolidated", Colore(3, 3, 3)),
    casa("CRUS", "Crusader Industries", "crusader", Colore(0, 1, 3)),
    casa("DRAK", "Drake Interplanetary", "drake", Colore(3, 1, 0)),
    casa("ESPR", "Esperia", "esperia", Colore(3, 0, 0)),
    casa("GAMA", "Gatac Manufacture", "gatac", Colore(2, 0, 3)),
    casa("GLSN", "Grey's Market", "grey's", Colore(1, 1, 1)),
    casa("GRIN", "Greycat Industrial", "greycat", Colore(1, 3, 1)),
    casa("KRIG", "Kruger Intergalactic", "kruger", Colore(3, 3, 1)),
    casa("MRAI", "Mirai", "mirai", Colore(1, 1, 3)),
    casa("MISC", "MISC", "musashi", Colore(3, 2, 0)),
    casa("ORIG", "Origin Jumpworks", "origin", Colore(1, 2, 3)),
    casa("RSI", "Roberts Space Industries", "roberts", Colore(0, 0, 3)),
    casa("TMBL", "Tumbril Land Systems", "tumbril", Colore(3, 1, 0)),
    casa("VNCL", "Vanduul", "vanduul", Colore(3, 0, 1)),
];

/// Il colore della nave in cui si è seduti.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Navi {
    pub attivo: bool,
    /// Le luci che non lo prendono. Quelle nuove lo prendono da subito.
    #[serde(deserialize_with = "crate::config::comprensibili")]
    pub escluse: Vec<Luce>,
    /// Solo i colori cambiati dall'utente, per sigla.
    #[serde(deserialize_with = "crate::config::comprensibili")]
    pub colori: Vec<(String, Colore)>,
}

impl Navi {
    pub fn usa(&self, luce: &Luce) -> bool {
        !self.escluse.contains(luce)
    }

    pub fn scegli(&mut self, luce: &Luce, usa: bool) {
        self.escluse.retain(|l| l != luce);
        if !usa {
            self.escluse.push(luce.clone());
        }
    }

    pub fn colore(&self, casa: &Casa) -> Colore {
        self.colori.iter().find(|c| c.0 == casa.sigla).map_or(casa.colore, |c| c.1)
    }

    pub fn colora(&mut self, casa: &Casa, colore: Colore) {
        self.colori.retain(|c| c.0 != casa.sigla);
        if colore != casa.colore {
            self.colori.push((casa.sigla.into(), colore));
        }
    }
}

/// Il mezzo in cui si è seduti: chi l'ha fatto, se si sa, e il modello.
pub struct Mezzo {
    pub casa: Option<&'static Casa>,
    pub modello: String,
}

/// Dei mezzi terrestri il gioco non manda i dati, ma il sedile dice di chi è: "RSI_Ursa_Rover_SCItem_Seat_Pilot_123".
pub fn mezzo(f: &sc::TelemetryStreamResponse) -> Option<Mezzo> {
    let modello = |nome: &str| nome.split_once('_').map_or(nome, |n| n.1).replace('_', " ");
    if let Some(nave) = regole::nave(f) {
        return Some(Mezzo { casa: di(nave), modello: modello(&nave.class_name) });
    }
    let stato = f.actor.as_ref()?.state.as_ref()?;
    if stato.locomotion() != sc::ActorLocomotionState::Seated {
        return None;
    }
    // Una sedia qualsiasi non è di nessuna casa.
    let casa = con_sigla(&stato.seat_name)?;
    // Dopo il modello viene il posto: "SCItem_Seat_Pilot", "Seat_CoPilot", "Pilot_SeatDashboard"…
    let posto = |p: &&str| ["SCItem", "Pilot", "CoPilot", "Turret"].contains(p) || p.starts_with("Seat");
    let nome: Vec<_> = stato.seat_name.split('_').take_while(|p| !posto(p)).collect();
    Some(Mezzo { casa: Some(casa), modello: modello(&nome.join("_")) })
}

fn con_sigla(nome: &str) -> Option<&'static Casa> {
    let sigla = nome.split_once('_')?.0.to_uppercase();
    let sigla = if sigla == "XIAN" { "XNAA" } else { &sigla };
    CASE.iter().find(|c| c.sigla == sigla)
}

/// Chi ha fatto la nave. Il nome della casa viene prima, perché alcune navi hanno ancora la sigla di un'altra
/// (le Fury di Mirai cominciano con "MISC"); spesso però il gioco lo lascia vuoto.
fn di(nave: &sc::VehicleState) -> Option<&'static Casa> {
    let nome = nave.manufacturer.to_lowercase();
    CASE.iter().find(|c| nome.contains(c.chiave)).or_else(|| con_sigla(&nave.class_name))
}

impl Config {
    /// Il colore che una luce prende dalla nave, quando non succede niente. None = non c'entra.
    pub fn colore_nave(&self, luce: &Luce, f: Option<&sc::TelemetryStreamResponse>) -> Option<Colore> {
        if !self.navi.attivo || !self.navi.usa(luce) {
            return None;
        }
        let casa = mezzo(f.filter(|f| regole::in_gioco(f))?)?.casa?;
        Some(self.navi.colore(casa))
    }
}

#[cfg(test)]
mod prove {
    use super::*;

    fn nave(manufacturer: &str, class_name: &str) -> sc::VehicleState {
        sc::VehicleState { manufacturer: manufacturer.into(), class_name: class_name.into(), ..Default::default() }
    }

    #[test]
    fn la_casa_si_riconosce_dal_nome_o_dalla_sigla() {
        for (nome, classe, attesa) in [
            ("", "DRAK_Cutlass_Black", Some("DRAK")),
            ("", "AEGS_Gladius", Some("AEGS")),
            ("Roberts Space Industries", "RSI_Constellation_Mk5_Centaurus", Some("RSI")),
            ("Argo Astronautics", "ARGO_MOLE", Some("ARGO")),
            ("Mirai", "MISC_Fury", Some("MRAI")),
            ("Musashi Industrial & Starflight Concern", "MISC_Prospector", Some("MISC")),
            ("", "XIAN_Nox", Some("XNAA")),
            ("Una casa nuova", "GLSN_Shiv", Some("GLSN")),
            ("", "Simulatore", None),
            ("", "", None),
        ] {
            assert_eq!(di(&nave(nome, classe)).map(|c| c.sigla), attesa, "{nome} {classe}");
        }
        for c in &CASE {
            assert_eq!(di(&nave(c.nome, "")).or(di(&nave("", &format!("{}_Nave", c.sigla)))).map(|x| x.sigla), Some(c.sigla));
            assert_ne!(c.colore, crate::config::SPENTO);
        }
    }

    /// Una Ursa Medivac vera: seduti alla guida, senza i dati del veicolo.
    #[test]
    fn i_mezzi_terrestri_si_riconoscono_dal_sedile() {
        use sc::ActorLocomotionState as L;
        let da = |come: L, seat_name: &str| {
            let stato = sc::ActorState { locomotion: come as i32, seat_name: seat_name.into(), ..Default::default() };
            let f = sc::TelemetryStreamResponse { actor: Some(sc::ActorFrame { state: Some(stato), ..Default::default() }), ..Default::default() };
            mezzo(&f).map(|m| (m.casa.unwrap().sigla, m.modello))
        };
        let ursa = "RSI_Ursa_Rover_SCItem_Seat_Pilot_123";
        assert_eq!(da(L::Seated, ursa), Some(("RSI", "Ursa Rover".into())));
        assert_eq!(da(L::Seated, "DRAK_Cutlass_Seat_CoPilot_123"), Some(("DRAK", "Cutlass".into())));
        assert_eq!(da(L::Seated, "RSI_Constellation_Mk5_Pilot_SeatDashboard_123"), Some(("RSI", "Constellation Mk5".into())));
        assert_eq!(da(L::OnFoot, ursa), None);
        assert_eq!(da(L::Seated, "Seat_Bar_Stool_123"), None);
        assert_eq!(da(L::Seated, ""), None);
    }

    #[test]
    fn la_nave_colora_solo_chi_e_scelto() {
        let mut c = Config::default();
        let frame = |stato: sc::GameState, v| sc::TelemetryStreamResponse {
            game: Some(sc::GameFrame { state: stato as i32, ..Default::default() }),
            vehicle: v,
            ..Default::default()
        };
        let drake = || Some(sc::VehicleFrame { state: Some(nave("", "DRAK_Cutlass_Black")) });
        let f = frame(sc::GameState::InGame, drake());
        let (stick, strip) = (Luce::Joystick(7), Luce::Strip);
        // Di partenza è spento.
        assert_eq!(c.colore_nave(&stick, Some(&f)), None);
        c.navi.attivo = true;
        c.navi.scegli(&strip, false);
        c.navi.scegli(&strip, false);
        assert_eq!([&stick, &strip].map(|l| c.colore_nave(l, Some(&f))), [Some(Colore(3, 1, 0)), None]);
        c.navi.scegli(&strip, true);
        assert_eq!((c.colore_nave(&strip, Some(&f)), c.navi.escluse.len()), (Some(Colore(3, 1, 0)), 0));
        // A piedi, nei menu e senza gioco no.
        let (piedi, menu) = (frame(sc::GameState::InGame, None), frame(sc::GameState::FrontEnd, drake()));
        assert_eq!([Some(&piedi), Some(&menu), None].map(|f| c.colore_nave(&stick, f)), [None; 3]);

        // Il colore scelto a mano, che si salva; rimesso quello della casa non occupa posto.
        let casa = CASE.iter().find(|c| c.sigla == "DRAK").unwrap();
        c.navi.colora(casa, Colore(0, 3, 0));
        let c2: Config = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!((c2.colore_nave(&stick, Some(&f)), &c2.navi), (Some(Colore(0, 3, 0)), &c.navi));
        c.navi.colora(casa, casa.colore);
        assert!(c.navi.colori.is_empty());
    }
}
