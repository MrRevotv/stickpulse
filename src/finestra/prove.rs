use super::{
    aggiungi::{Categoria, corrisponde},
    colori::{RIGA, TRA_RIGHE},
    stato::*,
    tasti::luci_carrello,
    *,
};
use crate::{
    Stato, Tipo,
    config::{Controller, SPENTO, Scheda, Tasto, Vibrazione, regole_di_partenza},
    hue,
    logitech::Logitech,
    openrgb,
};
use egui::{Event, Modifiers, PointerButton, Pos2, RawInput, Rect, pos2};

fn finestra() -> (egui::Context, Finestra) {
    let config = Config::default();
    let ctx = egui::Context::default();
    stile::applica(&ctx);
    (ctx, Finestra::nuova(Stato::nuovo(config.clone()), config, PathBuf::new()))
}

fn collega(f: &Finestra, joystick: &[Joystick]) {
    f.condiviso.lock().unwrap().joystick = joystick.to_vec();
}

fn dispositivo(pid: u16, tipo: Tipo) -> Joystick {
    Joystick { pid, nome: "prova".into(), tipo }
}

fn vista(f: &Finestra) -> Vista {
    Vista::guarda(&f.condiviso)
}

fn giro(ctx: &egui::Context, eventi: Vec<Event>, disegna: impl FnMut(&mut Ui)) {
    let schermo = Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 1600.0));
    let mut uscita = ctx.run_ui(RawInput { screen_rect: Some(schermo), events: eventi, ..Default::default() }, disegna);
    uscita.textures_delta.clear();
}

#[test]
fn trascinare_una_riga_cambia_la_priorita() {
    let attive = |f: &Finestra| f.config.regole.iter().filter(|r| r.attiva).map(|r| r.quando).collect::<Vec<_>>();
    for (da, a) in [(1, 3), (3, 1), (0, 4)] {
        let (ctx, mut f) = finestra();
        let v = vista(&f);
        let mut atteso = attive(&f);
        let mossa = atteso.remove(da);
        atteso.insert(a, mossa);
        let prima = std::cell::Cell::new(0.0);
        let mut passo = |eventi| {
            giro(&ctx, eventi, |ui| {
                prima.set(ui.cursor().top());
                f.righe(ui, &v);
            });
        };
        passo(vec![]);
        passo(vec![]);
        let y = |riga: usize| pos2(300.0, prima.get() + RIGA / 2.0 + (RIGA + TRA_RIGHE) * riga as f32);
        let (inizio, fine) = (y(da), y(a));
        let tasto = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        for eventi in [
            vec![Event::PointerMoved(inizio)],
            vec![tasto(inizio, true)],
            vec![Event::PointerMoved(inizio + vec2(0.0, 12.0))],
            vec![Event::PointerMoved(fine)],
            vec![Event::PointerMoved(fine)],
            vec![tasto(fine, false)],
            vec![],
        ] {
            passo(eventi);
        }
        assert_eq!(attive(&f), atteso, "da {da} a {a}");
    }
}

#[test]
fn le_luci_del_carrello_sono_tre() {
    let t = luci_carrello(7);
    assert_eq!(t.iter().map(|t| (t.pid, t.led.1, t.situazioni.len())).collect::<Vec<_>>(), [(7, 1, 2), (7, 2, 2), (7, 3, 2)]);
}

#[test]
fn tutte_le_pagine_si_disegnano() {
    let (ctx, mut f) = finestra();
    f.config.striscia.attiva = true;
    f.condiviso.lock().unwrap().collegamenti.usb.dove = Some("COM3".into());
    let (led, situazioni) = ((Scheda::OnBoard, 1), regole_di_partenza());
    f.situazione = Some(situazioni[3].quando);
    f.config.pannelli.push(1);
    f.config.tasti.push(Tasto { pid: 1, led, riposo: Some(SPENTO), situazioni });
    f.tasto = Some((1, led));
    f.config.regole.iter_mut().step_by(2).for_each(|r| r.vibrazione = Vibrazione::Impulsi);
    let tipi = [
        Tipo::Virpil,
        Tipo::PannelloVirpil,
        Tipo::Ursa,
        Tipo::Vkb,
        Tipo::Logitech(Logitech::Switch),
        Tipo::Logitech(Logitech::Multi),
    ];
    let pagine = [Pagina::Inizio, Pagina::Colori, Pagina::Dispositivi, Pagina::Striscia, Pagina::Dati, Pagina::Impostazioni];
    for joystick in tipi.map(|t| vec![dispositivo(1, t)]).into_iter().chain([vec![], tipi.map(|t| dispositivo(1, t)).to_vec()]) {
        collega(&f, &joystick);
        for (frame, pausa, controller, ricerca) in [
            (None, false, Controller::Esp32, None),
            (Some(Default::default()), false, Controller::Miboxer, Some(0)),
            (None, true, Controller::Miboxer, None),
        ] {
            f.config.striscia.controller = controller;
            {
                let mut s = f.condiviso.lock().unwrap();
                (s.frame, s.pausa, s.gioco) = (frame, pausa, Gioco::Collegato);
            }
            let v = vista(&f);
            for pagina in pagine {
                (f.pagina, f.aperto, f.ricerca) = (pagina, Some(1), ricerca);
                giro(&ctx, vec![], |ui| f.disegna(ui, &v));
            }
        }
    }
    // Le altre luci: spente, senza collegamento, mentre si abbina il bridge e collegate.
    let periferiche = vec![openrgb::Periferica { nome: "Tastiera".into(), tipo: 5 }];
    let aree = vec![hue::Area { id: "1".into(), nome: "Studio".into() }];
    let abbina = Some(Instant::now() + Duration::from_secs(30));
    for (attive, o, h) in [
        (false, Default::default(), Default::default()),
        (true, Default::default(), Default::default()),
        (true, openrgb::Collegamento { errore: Some("rotto".into()), ..Default::default() }, hue::Collegamento { abbina, ..Default::default() }),
        (
            true,
            openrgb::Collegamento { aperto: true, periferiche, ..Default::default() },
            hue::Collegamento { dove: Some("192.168.1.2".into()), associato: true, aree, ..Default::default() },
        ),
    ] {
        (f.config.openrgb.attivo, f.config.hue.attivo) = (attive, attive);
        let collegate = o.aperto;
        {
            let mut s = f.condiviso.lock().unwrap();
            (s.openrgb, s.hue, s.pausa) = (o, h, false);
        }
        let v = vista(&f);
        let nuovi = problemi(&f.config, &v).iter().filter(|p| matches!(p.bottone, Some((_, Azione::Luci(l))) if l != AltraLuce::Strip)).count();
        assert_eq!(nuovi, if attive && !collegate { 2 } else { 0 });
        for luce in [AltraLuce::Strip, AltraLuce::OpenRgb, AltraLuce::Hue] {
            (f.pagina, f.altra_luce) = (Pagina::Striscia, luce);
            giro(&ctx, vec![], |ui| f.disegna(ui, &v));
        }
        f.pagina = Pagina::Inizio;
        giro(&ctx, vec![], |ui| f.disegna(ui, &v));
    }
    f.pagina = Pagina::Colori;
    let v = vista(&f);
    for scelta in f.config.regole.iter().map(|r| Some(r.quando)).chain([None]).collect::<Vec<_>>() {
        f.scelta = scelta;
        f.chiedi_situazione(Per::Joystick);
        giro(&ctx, vec![], |ui| f.disegna(ui, &v));
        assert!(f.aggiunta.is_some());
    }
}

#[test]
fn ogni_situazione_ha_la_sua_categoria() {
    for r in regole_di_partenza() {
        let c = Categoria::di(r.quando);
        assert_eq!(c == Categoria::Sistemi, r.quando.sistema().is_some(), "{:?}", r.quando);
        assert!(corrisponde(c.nome(), r.quando) && corrisponde(r.quando.nome(), r.quando) && corrisponde("  ", r.quando));
    }
    for c in Categoria::TUTTE {
        assert!(regole_di_partenza().iter().any(|r| Categoria::di(r.quando) == c), "{c:?} è vuota");
    }
}

#[test]
fn la_ricerca_guarda_nome_e_categoria() {
    let trova = |t: &str| regole_di_partenza().iter().map(|r| r.quando).filter(|c| corrisponde(t, *c)).collect::<Vec<_>>();
    assert_eq!(trova("SCUDI bas"), [Condizione::ScudiBassi]);
    assert_eq!(trova("prossimita"), [Condizione::Prossimita]);
    assert_eq!(trova("carburante").len(), 2);
    assert_eq!(trova("modalità").len(), 7);
    assert!(trova("pizza").is_empty());
}

#[test]
fn aggiungere_accende_o_apre() {
    let (_, mut f) = finestra();
    f.metti(Per::Joystick, Condizione::Eva);
    assert!(f.scelta == Some(Condizione::Eva) && f.config.regole.iter().any(|r| r.quando == Condizione::Eva && r.attiva));
    let per = Per::Tasto(5, (Scheda::OnBoard, 2), Some(Logitech::Switch));
    f.metti(per, Condizione::Eva);
    f.metti(per, Condizione::Eva);
    assert_eq!((f.config.tasti.len(), f.config.tasti[0].situazioni.len()), (1, 1));
}

#[test]
fn i_nomi_si_leggono() {
    for (tipo, nome, atteso) in [
        (Tipo::Virpil, "RIGHT VPC Stick MT-50CM3", "VIRPIL MT-50CM3 destro"),
        (Tipo::Virpil, "LEFT VPC Stick WarBRD", "VIRPIL WarBRD sinistro"),
        (Tipo::Virpil, "L-VPC Stick MT-50CM3", "VIRPIL MT-50CM3 sinistro"),
        (Tipo::Virpil, "R-VPC Stick MT-50CM3", "VIRPIL MT-50CM3 destro"),
        (Tipo::Virpil, "VPC Throttle MT-50CM3", "Manetta VIRPIL MT-50CM3"),
        (Tipo::Virpil, "", "VIRPIL"),
        (Tipo::PannelloVirpil, "VPC Control Panel #1", "Pannello VIRPIL 1"),
        (Tipo::Ursa, "WINCTRL URSA MINOR Combat Joystick R", "Ursa Minor Combat destro"),
        (Tipo::Vkb, " VKBsim Gladiator EVO  L   ", "VKB Gladiator EVO sinistro"),
        (Tipo::Vkb, "VKB-Sim © Alex Oz 2021 VKB Gladiator EVO R", "VKB Gladiator EVO destro"),
        (Tipo::Logitech(Logitech::Multi), "Saitek Pro Flight Multi Panel", "Logitech Multi Panel"),
    ] {
        assert_eq!(nome_umano(tipo, nome), atteso);
    }
}

#[test]
fn i_primi_passi_dicono_che_cosa_manca() {
    let (_, mut f) = finestra();
    let fatti = |f: &Finestra| passi(&f.config, &vista(f)).map(|p| p.fatto);
    assert_eq!(fatti(&f), [false; 3]);
    // Un pannello parte spento: va acceso, e poi vanno scelti i tasti.
    collega(&f, &[dispositivo(9, Tipo::PannelloVirpil)]);
    assert_eq!(passi(&f.config, &vista(&f))[0].bottone.map(|b| b.1), Some(Azione::Apri(9)));
    f.config.pannelli.push(9);
    assert_eq!(fatti(&f), [true, false, false]);
    f.config.tasti = luci_carrello(9);
    assert_eq!(fatti(&f), [true, true, false]);
    // Con un VIRPIL bisogna guardare i LED.
    collega(&f, &[dispositivo(9, Tipo::PannelloVirpil), dispositivo(1, Tipo::Virpil)]);
    assert_eq!(passi(&f.config, &vista(&f))[1].bottone.map(|b| b.1), Some(Azione::CercaLed));
    f.config.led_visti = true;
    f.condiviso.lock().unwrap().gioco = Gioco::Collegato;
    assert_eq!(fatti(&f), [true; 3]);
    // A gioco chiuso non si ricomincia, ma se il gioco non va lo si dice.
    f.config.gioco_visto = true;
    f.condiviso.lock().unwrap().gioco = Gioco::Spento;
    assert_eq!(fatti(&f), [true; 3]);
    f.condiviso.lock().unwrap().gioco = Gioco::SenzaPassphrase;
    assert_eq!(problemi(&f.config, &vista(&f)).len(), 1);
}

#[test]
fn si_torna_indietro_solo_finche_non_cambia_altro() {
    let (ctx, mut f) = finestra();
    let v = vista(&f);
    f.ricorda("tolta".into());
    f.config.regole[0].attiva = false;
    giro(&ctx, vec![], |ui| f.disegna(ui, &v));
    assert!(f.annulla.as_ref().is_some_and(|a| a.prima.regole[0].attiva));
    f.config.luce_ursa = 1;
    giro(&ctx, vec![], |ui| f.disegna(ui, &v));
    assert!(f.annulla.is_none());
}

#[test]
fn premere_annulla_rimette_tutto() {
    let (ctx, mut f) = finestra();
    let v = vista(&f);
    f.ricorda("tolta".into());
    f.config.regole[0].attiva = false;
    for _ in 0..3 {
        giro(&ctx, vec![], |ui| f.disegna(ui, &v));
    }
    let messaggio = ctx.memory(|m| m.area_rect(Id::unique("annulla"))).unwrap();
    let dove = pos2(messaggio.right() - 40.0, messaggio.center().y);
    let tasto = |pressed| Event::PointerButton { pos: dove, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    for eventi in [vec![Event::PointerMoved(dove)], vec![tasto(true)], vec![tasto(false)], vec![]] {
        giro(&ctx, eventi, |ui| f.disegna(ui, &v));
    }
    assert!(f.annulla.is_none() && f.config.regole[0].attiva);
}

#[test]
fn dopo_un_aggiornamento_lo_dice() {
    let mut nuovo = Config::default();
    assert_eq!(benvenuto(&mut nuovo), None);
    let mut vecchio = Config { ultima_versione: "1.1.0".into(), ..Default::default() };
    assert!(benvenuto(&mut vecchio).is_some_and(|t| t.contains("Luci VIRPIL")));
    assert_eq!(benvenuto(&mut vecchio), None);
}
