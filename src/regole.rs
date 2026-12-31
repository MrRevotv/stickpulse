//! Dai dati del gioco alla regola da mostrare.
use crate::config::{Condizione, Condizione::*, Regola, Sistema};
use crate::sc::{self, TelemetryStreamResponse as Frame};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use sc::vehicle_annunciator::AnnunciatorState as Spia;

/// Ricorda quello che un singolo frame non dice: i colpi presi e da quanto è finita una condizione.
#[derive(Default)]
pub struct Motore {
    /// Nome della nave, scudi (se affidabili), scafo dell'ultimo frame.
    prima: Option<(String, Option<f32>, Option<f32>)>,
    viste: HashMap<(Condizione, u32), Instant>,
}

/// Due regole con la stessa condizione ma soglie diverse finiscono in momenti diversi.
fn chiave(quando: Condizione, soglia: f32) -> (Condizione, u32) {
    (quando, if quando.soglia().is_some() { soglia.to_bits() } else { 0 })
}

impl Motore {
    /// Da chiamare a ogni frame: trova gli eventi istantanei.
    pub fn processa(&mut self, f: &Frame, ora: Instant) {
        use sc::game_event::GameEventType as E;
        let morto = f.events.iter().flat_map(|e| &e.events);
        if morto.into_iter().any(|e| matches!(e.r#type(), E::ActorDead | E::ActorDowned)) {
            self.viste.insert(chiave(Morto, 0.0), ora);
        }

        let adesso = nave(f).map(|n| (n.name.clone(), scudi(n), n.health));
        if let (Some(p), Some(a)) = (&self.prima, &adesso)
            && p.0 == a.0
        {
            let sceso = |p: Option<f32>, a: Option<f32>, di: f32| matches!((p, a), (Some(p), Some(a)) if p - a > di);
            if sceso(p.1, a.1, 0.005) || sceso(p.2, a.2, 0.0005) {
                self.viste.insert(chiave(Colpito, 0.0), ora);
            }
        }
        self.prima = adesso;
    }

    /// La posizione della prima regola attiva che vale adesso.
    pub fn scegli(&mut self, f: &Frame, regole: &[Regola], ora: Instant) -> Option<usize> {
        let mut scelta = None;
        for (i, r) in regole.iter().enumerate().filter(|(_, r)| r.attiva) {
            // Si guardano tutte, così ognuna ricorda quando è stata vera l'ultima volta.
            if self.vale(f, r, ora) && scelta.is_none() {
                scelta = Some(i);
            }
        }
        scelta
    }

    /// Se la regola vale adesso, o è finita da meno della sua durata.
    pub fn vale(&mut self, f: &Frame, r: &Regola, ora: Instant) -> bool {
        let chiave = chiave(r.quando, r.soglia);
        if vera(r.quando, f, r.soglia) {
            self.viste.insert(chiave, ora);
            return true;
        }
        // Un minimo serve agli eventi istantanei, che altrimenti non si vedrebbero.
        let resta = Duration::from_secs_f32(r.durata.clamp(0.0, 60.0));
        let da_poco = |t: &Instant| ora.saturating_duration_since(*t) < resta.max(Duration::from_millis(100));
        let minimo = matches!(r.quando, Morto | Colpito) || !resta.is_zero();
        minimo && self.viste.get(&chiave).is_some_and(da_poco)
    }
}

/// False nei menu e durante i caricamenti.
pub fn in_gioco(f: &Frame) -> bool {
    f.game.as_ref().is_none_or(|g| matches!(g.state(), sc::GameState::InGame | sc::GameState::Unspecified))
}

pub fn nave(f: &Frame) -> Option<&sc::VehicleState> {
    f.vehicle.as_ref()?.state.as_ref()
}

fn a_terra(n: &sc::VehicleState) -> bool {
    n.flight.as_ref().and_then(|v| v.state.as_ref()).is_some_and(|s| s.is_landed)
}

fn strumenti(n: &sc::VehicleState) -> Option<&sc::VehicleFlightInstruments> {
    n.flight.as_ref()?.instruments.as_ref()
}

/// Se un sistema della nave è acceso. None = il gioco non lo dice.
/// In NAV gli scudi risultano spenti: li spegne il gioco.
pub fn acceso(n: &sc::VehicleState, s: Sistema) -> Option<bool> {
    let p = n.power.as_ref();
    match s {
        Sistema::Alimentazione => p.map(|p| p.powerplants),
        Sistema::Motori => p.map(|p| p.engines),
        Sistema::Scudi => p.map(|p| p.shield_generators),
        Sistema::Armi => p.map(|p| p.weapons),
        Sistema::Radar => p.map(|p| p.sensors),
        Sistema::Raffreddamento => p.map(|p| p.coolers),
        Sistema::Luci => Some(n.lights_enabled),
    }
}

/// Il livello degli scudi, solo quando ha senso guardarlo: in NAV o spenti vale 0 senza che sia un problema.
pub fn scudi(n: &sc::VehicleState) -> Option<f32> {
    let spenti = n.power.as_ref().is_some_and(|p| !p.shield_generators);
    let non_pronti = n
        .master_mode
        .as_ref()
        .is_some_and(|m| m.mode() == sc::VehicleMasterMode::Navigation || !m.spooled);
    if spenti || non_pronti || a_terra(n) {
        return None;
    }
    n.shields.as_ref().map(|s| s.level)
}

fn motori_accesi(n: &sc::VehicleState) -> bool {
    n.power.as_ref().is_none_or(|p| p.engines)
}

/// L'idrogeno, solo quando il dato c'è: a motori spenti il gioco manda 0 anche col serbatoio pieno.
/// Lo stesso fa con chi non è ai comandi, e lì manca anche il carburante quantum.
pub fn idrogeno(n: &sc::VehicleState) -> Option<f32> {
    let s = strumenti(n)?;
    let manca = s.hydrogen_fuel <= 0.0 && s.quantum_fuel.is_none();
    (motori_accesi(n) && !manca).then_some(s.hydrogen_fuel)
}

/// Il carburante quantum, che a motori spenti non è affidabile come l'idrogeno.
pub fn carburante_quantum(n: &sc::VehicleState) -> Option<f32> {
    strumenti(n)?.quantum_fuel.filter(|_| motori_accesi(n))
}

/// Il motore quantum si sta caricando o allineando, o è pronto a saltare verso la meta.
/// Il gioco manda `Aligning` solo un attimo prima del salto: fino a lì lo stato è `Idle` e salgono le percentuali.
fn quantum_si_prepara(q: &sc::VehicleQuantumTravel) -> bool {
    use sc::QuantumTravelState as Q;
    match q.state() {
        Q::Aligning => true,
        Q::Idle => q.calibration_ratio > 0.0 || q.spool_ratio > 0.0 && q.spool_ratio < 1.0,
        Q::Cooldown => q.calibration_ratio > 0.0,
        _ => false,
    }
}

fn allarme(s: Spia) -> bool {
    grave(s) || matches!(s, Spia::MinorOn | Spia::MinorFlashing)
}

fn grave(s: Spia) -> bool {
    matches!(s, Spia::MajorOn | Spia::MajorFlashing)
}

fn sotto(g: Option<&sc::Gauge>, percento: f32) -> bool {
    g.is_some_and(|g| g.max > 0.0 && g.current / g.max * 100.0 < percento)
}

/// Se la condizione è vera in questo frame.
pub fn vera(c: Condizione, f: &Frame, soglia: f32) -> bool {
    let attore = f.actor.as_ref();
    let vitali = attore.and_then(|a| a.vitals.as_ref());
    let stato = attore.and_then(|a| a.state.as_ref());

    // Prima quello che riguarda il personaggio…
    match c {
        Morto => return vitali.and_then(|v| v.health.as_ref()).is_some_and(|g| g.max > 0.0 && g.current <= 0.0),
        SaluteBassa => return vitali.is_some_and(|v| sotto(v.health.as_ref(), soglia)),
        OssigenoBasso => return vitali.is_some_and(|v| sotto(v.oxygen.as_ref(), soglia)),
        Ricercato => return stato.is_some_and(|s| s.crime_stat > 0),
        Eva => return stato.is_some_and(|s| s.locomotion() == sc::ActorLocomotionState::Eva),
        Armistizio => return stato.and_then(|s| s.location.as_ref()).is_some_and(|l| l.armistice_zone),
        Torretta => return f.turret.is_some(),
        ModoMissili | ModoMining | ModoSalvage => {
            let voluto = match c {
                ModoMissili => sc::ActorOperatorMode::Missile,
                ModoMining => sc::ActorOperatorMode::Mining,
                _ => sc::ActorOperatorMode::Salvage,
            };
            return stato.is_some_and(|s| s.operator_mode() == voluto);
        }
        _ => {}
    }

    // …poi quello che riguarda la nave.
    let Some(n) = nave(f) else { return false };
    if let Some((sistema, atteso)) = c.sistema() {
        return acceso(n, sistema) == Some(atteso);
    }
    let spie = n.annunciators.as_ref();
    let strum = strumenti(n);
    let boost = strum.and_then(|s| s.boost.as_ref());
    let astronave = n.r#type() == sc::VehicleType::Spaceship;
    let carrello = n.flight.as_ref().and_then(|v| v.state.as_ref()).map(|s| s.gear());
    let quantum = n.quantum_travel.as_ref().map(|q| q.state());
    let modo = n.master_mode.as_ref().map(|m| m.mode());
    use sc::{QuantumTravelState as Q, VehicleComponentDeploymentState as D, VehicleMasterMode as M};

    match c {
        Missile => spie.is_some_and(|s| allarme(s.misl())),
        Colpito => spie.is_some_and(|s| allarme(s.hit())),
        Prossimita => spie.is_some_and(|s| allarme(s.prox())),
        Avaria => spie.is_some_and(|s| [s.pwr(), s.wpn(), s.thr(), s.shld(), s.cool()].into_iter().any(grave)),
        ScafoBasso => n.health.is_some_and(|h| h * 100.0 < soglia),
        ScudiGiu => scudi(n).is_some_and(|l| l <= 0.01),
        ScudiBassi => scudi(n).is_some_and(|l| l * 100.0 < soglia),
        BoostAcceso => boost.is_some_and(|b| b.engaged),
        BoostBasso => {
            astronave && motori_accesi(n) && !a_terra(n) && boost.is_some_and(|b| b.critical || b.reserves * 100.0 < soglia)
        }
        CarburanteBasso => astronave && idrogeno(n).is_some_and(|l| l * 100.0 < soglia),
        CarburanteQuantumBasso => carburante_quantum(n).is_some_and(|l| l * 100.0 < soglia),
        // Il gioco ogni tanto manda picchi impossibili (visti fino a 60 G).
        ForzaG => strum
            .and_then(|s| s.g_meter.as_ref())
            .is_some_and(|g| g.current > soglia && g.current < 30.0),
        QuantumAllinea => n.quantum_travel.as_ref().is_some_and(quantum_si_prepara),
        QuantumViaggio => quantum == Some(Q::Traveling),
        QuantumRaffredda => quantum == Some(Q::Cooldown),
        CarrelloMuove => matches!(carrello, Some(D::Deploying | D::Retracting)),
        CarrelloGiu => carrello == Some(D::Deployed),
        CarrelloSu => carrello == Some(D::Retracted),
        Stealth => modo == Some(M::Stealth),
        Nav => modo == Some(M::Navigation),
        Scm => modo == Some(M::Scm),
        _ => false,
    }
}

#[cfg(test)]
mod prove {
    use super::*;
    use crate::config::regole_di_partenza;

    fn volo(scudo: f32, scafo: f32) -> Frame {
        Frame {
            vehicle: Some(sc::VehicleFrame {
                state: Some(sc::VehicleState {
                    name: "prova".into(),
                    r#type: sc::VehicleType::Spaceship as i32,
                    health: Some(scafo),
                    shields: Some(sc::VehicleShields { level: scudo, faces: vec![] }),
                    power: Some(sc::VehiclePowerState { shield_generators: true, engines: true, ..Default::default() }),
                    master_mode: Some(sc::VehicleMasterModeState { mode: sc::VehicleMasterMode::Scm as i32, spooled: true }),
                    flight: Some(sc::VehicleFlight {
                        instruments: Some(sc::VehicleFlightInstruments {
                            hydrogen_fuel: 1.0,
                            boost: Some(sc::VehicleThrusterBoost { reserves: 1.0, ..Default::default() }),
                            ..Default::default()
                        }),
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
            }),
            ..Default::default()
        }
    }

    fn passo(m: &mut Motore, f: &Frame, t: Instant) -> Option<Condizione> {
        let r = regole_di_partenza();
        m.processa(f, t);
        m.scegli(f, &r, t).map(|i| r[i].quando)
    }

    #[test]
    fn volo_tranquillo_resta_standard() {
        assert_eq!(passo(&mut Motore::default(), &volo(1.0, 1.0), Instant::now()), None);
        assert_eq!(passo(&mut Motore::default(), &Frame::default(), Instant::now()), None);
    }

    #[test]
    fn un_colpo_lampeggia_e_poi_passa() {
        let (mut m, t) = (Motore::default(), Instant::now());
        passo(&mut m, &volo(1.0, 1.0), t);
        assert_eq!(passo(&mut m, &volo(0.9, 1.0), t), Some(Colpito));
        assert_eq!(passo(&mut m, &volo(0.9, 1.0), t + Duration::from_millis(150)), Some(Colpito));
        assert_eq!(passo(&mut m, &volo(0.9, 1.0), t + Duration::from_millis(400)), None);
    }

    #[test]
    fn gli_scudi_spenti_in_nav_non_allarmano() {
        let (mut m, t) = (Motore::default(), Instant::now());
        passo(&mut m, &volo(1.0, 1.0), t);
        let mut f = volo(0.0, 1.0);
        let n = f.vehicle.as_mut().unwrap().state.as_mut().unwrap();
        n.master_mode.as_mut().unwrap().mode = sc::VehicleMasterMode::Navigation as i32;
        assert_eq!(passo(&mut m, &f, t), None);
    }

    /// Una Constellation vera: appena seduto a terra, pronta al volo, poi in NAV.
    #[test]
    fn i_sistemi_accesi_e_spenti() {
        let vere = |power: Option<sc::VehiclePowerState>| {
            let mut f = volo(1.0, 1.0);
            f.vehicle.as_mut().unwrap().state.as_mut().unwrap().power = power;
            let r = regole_di_partenza();
            let sistemi = r.iter().filter(|r| r.quando.sistema().is_some() && vera(r.quando, &f, 0.0));
            sistemi.map(|r| r.quando).collect::<Vec<_>>()
        };
        let seduto = sc::VehiclePowerState { powerplants: true, coolers: true, life_support: true, ..Default::default() };
        let nav = sc::VehiclePowerState { engines: true, weapons: true, sensors: true, ..seduto };
        let volo_scm = sc::VehiclePowerState { shield_generators: true, shield_emitters: true, ..nav };
        assert_eq!(vere(Some(seduto)), [AlimentazioneAccesa, MotoriSpenti, ScudiSpenti, ArmiSpente, RadarSpento, RaffreddamentoAcceso, LuciSpente]);
        assert_eq!(vere(Some(volo_scm)), [AlimentazioneAccesa, MotoriAccesi, ScudiAccesi, ArmiAccese, RadarAcceso, RaffreddamentoAcceso, LuciSpente]);
        assert_eq!(vere(Some(nav)), [AlimentazioneAccesa, MotoriAccesi, ScudiSpenti, ArmiAccese, RadarAcceso, RaffreddamentoAcceso, LuciSpente]);
        // Se il gioco non lo dice non è né acceso né spento, e a piedi non c'è nessuna nave.
        assert_eq!(vere(None), [LuciSpente]);
        assert!(!vera(MotoriSpenti, &Frame::default(), 0.0));
    }

    /// Le combinazioni viste nelle registrazioni del gioco.
    #[test]
    fn il_carburante_conta_solo_quando_il_dato_c_e() {
        let prova = |motori, idrogeno, quantum| {
            let mut f = volo(1.0, 1.0);
            let n = f.vehicle.as_mut().unwrap().state.as_mut().unwrap();
            n.power.as_mut().unwrap().engines = motori;
            let s = n.flight.as_mut().unwrap().instruments.as_mut().unwrap();
            (s.hydrogen_fuel, s.quantum_fuel) = (idrogeno, quantum);
            (vera(CarburanteBasso, &f, 15.0), vera(CarburanteQuantumBasso, &f, 15.0))
        };
        // Appena seduto, a motori spenti.
        assert_eq!(prova(false, 0.0, None), (false, false));
        assert_eq!(prova(false, 0.0, Some(0.0)), (false, false));
        assert_eq!(prova(false, 0.1, Some(0.1)), (false, false));
        // Copilota: motori accesi, ma il gioco non gli manda il carburante.
        assert_eq!(prova(true, 0.0, None), (false, false));
        // In volo: pieno, quasi vuoto, nave senza quantum, vuoto del tutto.
        assert_eq!(prova(true, 1.0, Some(1.0)), (false, false));
        assert_eq!(prova(true, 0.1, Some(0.1)), (true, true));
        assert_eq!(prova(true, 0.1, None), (true, false));
        assert_eq!(prova(true, 0.0, Some(0.0)), (true, true));
    }

    /// Un salto vero, come si vede nelle registrazioni del gioco.
    #[test]
    fn il_quantum_lampeggia_da_quando_si_carica() {
        use sc::QuantumTravelState as Q;
        for (stato, carica, allineamento, atteso) in [
            (Q::Off, 0.0, 0.0, None),
            (Q::Idle, 0.0, 0.0, None),
            (Q::Idle, 0.4, 0.0, Some(QuantumAllinea)),
            // Carico, ma senza una meta davanti.
            (Q::Idle, 1.0, 0.0, None),
            (Q::Idle, 1.0, 0.5, Some(QuantumAllinea)),
            (Q::Idle, 1.0, 1.0, Some(QuantumAllinea)),
            (Q::Aligning, 1.0, 1.0, Some(QuantumAllinea)),
            (Q::Traveling, 1.0, 1.0, Some(QuantumViaggio)),
            (Q::Cooldown, 0.5, 0.0, None),
            (Q::Cooldown, 0.5, 0.5, Some(QuantumAllinea)),
        ] {
            let mut f = volo(1.0, 1.0);
            f.vehicle.as_mut().unwrap().state.as_mut().unwrap().quantum_travel = Some(sc::VehicleQuantumTravel {
                state: stato as i32,
                spool_ratio: carica,
                calibration_ratio: allineamento,
                ..Default::default()
            });
            assert_eq!(passo(&mut Motore::default(), &f, Instant::now()), atteso, "{stato:?} {carica} {allineamento}");
        }
    }

    #[test]
    fn vince_la_prima_della_lista() {
        let (mut m, t) = (Motore::default(), Instant::now());
        assert_eq!(passo(&mut m, &volo(0.0, 0.2), t), Some(ScafoBasso));
        assert_eq!(passo(&mut m, &volo(0.0, 1.0), t), Some(ScudiGiu));
        assert_eq!(passo(&mut m, &volo(0.2, 1.0), t), Some(ScudiBassi));
        let mut f = volo(0.2, 0.2);
        f.vehicle.as_mut().unwrap().state.as_mut().unwrap().annunciators =
            Some(sc::VehicleAnnunciator { misl: Spia::MajorFlashing as i32, ..Default::default() });
        assert_eq!(passo(&mut m, &f, t), Some(Missile));
    }

    #[test]
    fn la_morte_arriva_da_evento_o_salute() {
        let t = Instant::now();
        let evento = sc::GameEvent { r#type: sc::game_event::GameEventType::ActorDead as i32 };
        let f = Frame { events: Some(sc::EventsFrame { events: vec![evento] }), ..Default::default() };
        assert_eq!(passo(&mut Motore::default(), &f, t), Some(Morto));
        let vitals = sc::ActorVitals { health: Some(sc::Gauge { current: 0.0, max: 100.0 }), ..Default::default() };
        let f = Frame { actor: Some(sc::ActorFrame { vitals: Some(vitals), ..Default::default() }), ..Default::default() };
        assert_eq!(passo(&mut Motore::default(), &f, t), Some(Morto));
    }
}
