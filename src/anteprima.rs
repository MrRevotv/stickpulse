//! Solo per lo sviluppo: la finestra con dispositivi e dati finti, senza toccare USB, gioco, rete o registro.
//! `cargo run -- --anteprima dispositivi`: il nome è quello della pagina, poi gli stati che interessano,
//! per esempio `inizio-vuoto`, `colori-aggiungi`, `colori-luci-openrgb-hue-diverse`, `colori-scudi-diverse-aperti`, `dispositivi-vkb`, `strip-esp32-pausa` (tutti in fondo a questo file). Le impostazioni finiscono in %APPDATA%: usarne uno finto.
//! Con STICKPULSE_FOTO=file.png (e STICKPULSE_ALTA=altezza) si fotografa da nascosta e si chiude, senza disturbare.
use crate::{
    Gioco, Joystick, Stato, Tipo,
    aggiornamento::Fase,
    config::{Colore, Condizione, Config, Controller, Scheda, Tasto, regole_di_partenza},
    finestra::{self, AltraLuce, Finestra, Pagina, Per},
    hue, logitech::Logitech,
    openrgb,
    reazioni::{Eccezione, Luce, Reazione},
    sc, stile, striscia,
};
use std::time::{Duration, Instant};

pub fn apri(pagina: &str) -> eframe::Result {
    let ha = |parola: &str| pagina.split('-').any(|p| p == parola);
    let mut config = Config { ultima_versione: crate::aggiornamento::VERSIONE.into(), ..Default::default() };
    let dispositivi = [
        (0x4391, "R-VPC Stick MT-50CM3", Tipo::Virpil),
        (0x8390, "L-VPC Stick MT-50CM3", Tipo::Virpil),
        (0x0259, "VPC Control Panel #1", Tipo::PannelloVirpil),
        (0xBC2A, "WINCTRL URSA MINOR Combat Joystick R", Tipo::Ursa),
        (0x0D67, "Flight Switch Panel", Tipo::Logitech(Logitech::Switch)),
        (0x0D06, "Flight Multi Panel", Tipo::Logitech(Logitech::Multi)),
        (0x0200, "VKBsim Gladiator EVO R", Tipo::Vkb),
    ];
    // "vuoto" mostra il primo avvio, senza niente di collegato.
    let vuoto = ha("vuoto");
    config.led_visti = !vuoto && !ha("passi");
    config.gioco_visto = config.led_visti;
    if !vuoto {
        config.pannelli = dispositivi.iter().filter(|d| d.2.da_scegliere()).map(|d| d.0).collect();
        config.striscia.attiva = !ha("spenta");
        config.striscia.controller = if ha("esp32") { Controller::Esp32 } else { Controller::Miboxer };
        let situazioni: Vec<_> = regole_di_partenza().into_iter().filter(|r| [Condizione::ScudiBassi, Condizione::Missile].contains(&r.quando)).collect();
        for (pid, n) in [(0x0259, 2), (0x0259, 5), (0x0D06, 1)] {
            let mut situazioni = situazioni.clone();
            if pid == 0x0D06 {
                situazioni.iter_mut().for_each(|r| r.colore = Colore(3, 3, 3));
            }
            config.tasti.push(Tasto { pid, led: (Scheda::OnBoard, n), riposo: None, situazioni });
        }
    }
    if ha("pochi") {
        config.pannelli.clear();
    }
    config.openrgb.attivo = ha("openrgb");
    if ha("disegno") {
        config.openrgb.usa_personale("Corsair K70 RGB", true);
        if let Some(p) = config.openrgb.personale_mut("Corsair K70 RGB") {
            let z = tastiera();
            (0..z.led).for_each(|i| p.colora_led(0, z.led as usize, i as usize, [(i * 2) as u8, 40, 255 - (i * 2) as u8]));
        }
        for (led, colore) in config.led.clone().into_iter().zip([Colore(0, 3, 0), Colore(3, 0, 3)]) {
            [0x8390, 0x4391].iter().for_each(|pid| config.personale_mut(*pid).colora(led, Some(colore)));
        }
    }
    config.openrgb.scelte = vec![("MSI MAG X870".into(), ha("tutte") || ha("diverse"))];
    // Ogni luce a modo suo.
    if ha("diverse") {
        config.openrgb.scelte.push(("Corsair K70 RGB".into(), true));
        let pc = |nome: &str| Luce::Pc(nome.into());
        let r = |luce, segue, eccezioni| Reazione { luce, segue, lampeggia: false, eccezioni };
        config.reazioni = vec![
            r(Luce::Strip, true, vec![(Condizione::ScudiBassi, Eccezione::Colore(Colore(0, 1, 3))), (Condizione::Missile, Eccezione::Ignora)]),
            r(pc("MSI MAG X870"), true, vec![(Condizione::ScudiBassi, Eccezione::Ignora)]),
            r(pc("Logitech G502 X Plus"), false, vec![]),
        ];
    }
    if ha("bianco") {
        config.regole.iter_mut().filter(|r| r.quando == Condizione::ScudiBassi).for_each(|r| r.colore = Colore(3, 3, 3));
    }
    if ha("tanti") {
        config.regole.iter_mut().filter(|r| r.quando == Condizione::ScudiBassi).for_each(|r| {
            (r.alterna, r.altri) = (Colore(3, 0, 0), vec![Colore(0, 0, 3), Colore(3, 3, 3)]);
        });
    }
    config.navi.attivo = !ha("spento");
    config.hue.attivo = ha("hue");
    config.hue.aree = vec!["1".into()];
    let condiviso = Stato::nuovo(config.clone());
    if !vuoto {
        let mut s = condiviso.lock().unwrap();
        s.joystick = dispositivi.iter().filter(|d| !ha("pochi") || d.2 == Tipo::Virpil || d.2 == Tipo::Vkb).map(|&(pid, nome, tipo)| Joystick { pid, nome: nome.into(), tipo }).collect();
        let power = sc::VehiclePowerState { powerplants: true, engines: true, weapons: true, sensors: true, coolers: true, shield_generators: true, ..Default::default() };
        let volo = sc::VehicleFlight {
            state: Some(sc::VehicleFlightState { gear: Some(sc::VehicleComponentDeploymentState::Retracted as i32), ..Default::default() }),
            instruments: Some(sc::VehicleFlightInstruments {
                speed: 212.0,
                hydrogen_fuel: 0.82,
                quantum_fuel: Some(0.64),
                g_meter: Some(sc::Gauge { current: 1.2, max: 4.0 }),
                boost: Some(sc::VehicleThrusterBoost { reserves: 0.9, ..Default::default() }),
                ..Default::default()
            }),
            ..Default::default()
        };
        let nave = sc::VehicleState {
            class_name: "RSI_Constellation_Andromeda".into(),
            r#type: sc::VehicleType::Spaceship as i32,
            health: Some(0.93),
            shields: Some(sc::VehicleShields { level: 0.22, faces: vec![] }),
            master_mode: Some(sc::VehicleMasterModeState { mode: sc::VehicleMasterMode::Scm as i32, spooled: true }),
            power: Some(power),
            flight: Some(volo),
            ..Default::default()
        };
        s.frame = Some(sc::TelemetryStreamResponse { vehicle: Some(sc::VehicleFrame { state: Some(nave) }), ..Default::default() });
        s.gioco = Gioco::Collegato;
        s.attiva = Some(Condizione::ScudiBassi);
        s.evento = Some(Colore(3, 3, 0));
        s.colore = s.evento;
    }
    stati(&condiviso, &ha);
    let nome = pagina.to_string();
    finestra::apri(condiviso, config, None, Default::default(), false, move |f| prepara(f, &nome))
}

/// Una mappa come quelle delle tastiere, con qualche buco.
fn tastiera() -> openrgb::Zona {
    let mut n = 0;
    let mappa = (0..6 * 21).map(|i| {
        let buco = matches!(i % 21, 14) || i / 21 == 5 && matches!(i % 21, 3..=5 | 7..=9);
        n += !buco as u32;
        if buco { u32::MAX } else { n - 1 }
    });
    let mappa: Vec<u32> = mappa.collect();
    openrgb::Zona { nome: "Keyboard".into(), minimo: n, massimo: n, led: n, larga: 21, mappa, ..Default::default() }
}

/// Quello che arriva dagli altri thread.
fn stati(condiviso: &crate::Condiviso, ha: &impl Fn(&str) -> bool) {
    let mut s = condiviso.lock().unwrap();
    if !ha("vuoto") && !ha("persa") {
        s.collegamenti.miboxer = striscia::Linea::aperta("192.168.1.40".into());
        s.collegamenti.usb = striscia::Linea::aperta("COM3".into());
        s.collegamenti.scheda = Some(striscia::Scheda { rete: striscia::Rete::Collegata, segnale: -58, ip: [192, 168, 1, 50].into() });
    }
    if ha("calmo") || ha("passi") {
        (s.attiva, s.evento, s.colore, s.frame, s.gioco) = (None, None, None, None, Gioco::Spento);
    }
    if ha("openrgb") && !ha("persa") {
        let periferiche = [("Logitech G502 X Plus", 6), ("Corsair K70 RGB", 5), ("MSI MAG X870", 0)];
        let zone = |tipo| match tipo {
            0 => vec![openrgb::Zona::finta("JRAINBOW1", 200, 24)],
            5 => vec![tastiera()],
            _ => vec![],
        };
        let periferiche = periferiche.map(|(nome, tipo)| openrgb::Periferica { nome: nome.into(), tipo, zone: zone(tipo), led: vec![] }).to_vec();
        s.openrgb = openrgb::Collegamento { aperto: true, periferiche };
    }
    if ha("persa") {
        s.programma_openrgb = openrgb::programma::Fase::Manca;
    }
    if ha("abbina") {
        s.hue.abbina = Some(Instant::now() + Duration::from_secs(30));
    } else if ha("hue") && !ha("persa") {
        let aree = [("1", "Studio"), ("2", "Salotto"), ("3", "Camera")].map(|(id, nome)| hue::Area { id: id.into(), nome: nome.into() });
        s.hue = hue::Collegamento { dove: Some("192.168.1.20".into()), associato: true, aree: aree.to_vec(), ..Default::default() };
    }
    s.telemetria.versioni = vec!["LIVE".into(), "PTU".into()];
    if ha("spentissima") {
        s.telemetria.spente = s.telemetria.versioni.clone();
    }
    s.telemetria.da_riaprire = ha("riapri");
    if ha("errori") {
        s.gioco = Gioco::SenzaPassphrase;
        s.errore_led = Some("VPC Control Panel #1: hid_send_feature_report: (0x0000001F) Un dispositivo collegato al sistema non funziona.".into());
        (s.attiva, s.evento, s.colore, s.frame) = (None, None, None, None);
    }
    if ha("aggiornato") {
        s.aggiornamento = Fase::Pronto("1.3.0".into());
    }
    if ha("prova") {
        let r = regole_di_partenza().swap_remove(1);
        (s.evento, s.colore) = (Some(r.colore), Some(r.colore));
        s.prova = Some((r, Instant::now() + Duration::from_secs(60)));
    }
    if ha("ricerca") {
        s.trova = Some(((Scheda::Extra, 3), Instant::now()));
    }
}

/// Il punto della finestra da mostrare.
fn prepara(f: &mut Finestra, nome: &str) {
    let ha = |parola: &str| nome.split('-').any(|p| p == parola);
    f.pagina = match nome.split('-').next().unwrap_or("") {
        "colori" => Pagina::Colori,
        "dispositivi" => Pagina::Dispositivi,
        "strip" => Pagina::Striscia,
        "navi" => Pagina::Navi,
        "dati" => Pagina::Dati,
        "impostazioni" => Pagina::Impostazioni,
        _ => Pagina::Inizio,
    };
    if ha("openrgb") {
        f.altra_luce = AltraLuce::OpenRgb;
    }
    if ha("hue") {
        f.altra_luce = AltraLuce::Hue;
    }
    (f.per_luci, f.diversi) = (ha("luci"), ha("aperti"));
    if ha("casa") {
        f.casa = Some("DRAK");
    }
    if ha("standard") {
        f.scelta = None;
    }
    if ha("scudi") {
        (f.scelta, f.in_vista) = (Some(Condizione::ScudiBassi), true);
    }
    if ha("aggiungi") {
        f.chiedi_situazione(Per::Joystick);
    }
    for (parola, pid) in [("virpil", 0x4391), ("pannello", 0x0259), ("ursa", 0xBC2A), ("switch", 0x0D67), ("multi", 0x0D06), ("vkb", 0x0200)] {
        if ha(parola) {
            (f.aperto, f.in_vista) = (Some(pid), true);
        }
    }
    if ha("ricerca") {
        (f.ricerca, f.in_vista) = (Some(6), true);
    }
    if ha("tasto") {
        f.tasto = f.aperto.map(|pid| (pid, (Scheda::OnBoard, if pid == 0x0259 { 2 } else { 1 })));
        f.situazione = Some(Condizione::Missile);
    }
    if ha("annulla") {
        f.ricorda("Scudi bassi tolta".into());
    }
    if ha("avviso") {
        f.avviso = Some((stile::VERDE, "Aggiornato alla versione 1.3.0".into()));
    }
    if ha("pausa") {
        f.metti_in_pausa();
    }
}
