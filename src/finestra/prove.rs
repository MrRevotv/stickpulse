use super::{
    aggiungi::{Categoria, corrisponde},
    colori::{RIGA, TRA_RIGHE},
    luci::{Lampeggiano, RIGA_LUCE, eccezioni, interruttori, luci},
    stato::*,
    tasti::luci_carrello,
    *,
};
use crate::{
    Stato, Tipo,
    config::{Colore, Controller, Effetto, SPENTO, Scheda, Tasto, Vibrazione, regole_di_partenza},
    hue,
    logitech::Logitech,
    openrgb,
    reazioni::{Eccezione, Luce, Reazione},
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

/// Tenendo premuto si colorano tutti i LED su cui si passa, e solo quelli.
#[test]
fn si_dipingono_i_led_trascinando() {
    let (ctx, mut f) = finestra();
    let p = openrgb::Periferica { nome: "Tastiera".into(), tipo: 5, zone: vec![openrgb::Zona::finta("Tasti", 9, 9)], led: vec![] };
    f.config.openrgb.usa_personale("Tastiera", true);
    f.pennello = [1, 2, 3];
    let fondo = std::cell::Cell::new(0.0);
    let passo = |f: &mut Finestra, eventi| {
        giro(&ctx, eventi, |ui| {
            f.dipingi(ui, &p);
            fondo.set(ui.cursor().top() - ui.spacing().item_spacing.y);
        });
    };
    passo(&mut f, vec![]);
    passo(&mut f, vec![]);
    // I nove LED stanno in una riga sola, in fondo, larghi 28.
    let led = |n: usize| pos2(28.0 * n as f32 + 20.0, fondo.get() - 14.0);
    let tasto = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    let eventi =
        [vec![Event::PointerMoved(led(2))], vec![tasto(led(2), true)], vec![Event::PointerMoved(led(3))], vec![Event::PointerMoved(led(4))], vec![tasto(led(4), false)], vec![Event::PointerMoved(led(7))], vec![]];
    for e in eventi {
        passo(&mut f, e);
    }
    let disegno = f.config.openrgb.personale("Tastiera").unwrap();
    let colorati: Vec<usize> = (0..9).filter(|i| disegno.led(0, *i) == [1, 2, 3]).collect();
    assert_eq!(colorati, [2, 3, 4]);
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
    let pagine = [Pagina::Inizio, Pagina::Colori, Pagina::Dispositivi, Pagina::Striscia, Pagina::Navi, Pagina::Dati, Pagina::Impostazioni];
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
    let periferiche = vec![openrgb::Periferica { nome: "Tastiera".into(), tipo: 5, zone: vec![openrgb::Zona::finta("Strip", 60, 9)], led: vec![] }];
    let aree = vec![hue::Area { id: "1".into(), nome: "Studio".into() }];
    let abbina = Some(Instant::now() + Duration::from_secs(30));
    for (attive, o, h) in [
        (false, Default::default(), Default::default()),
        (true, Default::default(), Default::default()),
        (true, Default::default(), hue::Collegamento { abbina, ..Default::default() }),
        (
            true,
            openrgb::Collegamento { aperto: true, periferiche },
            hue::Collegamento { dove: Some("192.168.1.2".into()), associato: true, aree, ..Default::default() },
        ),
    ] {
        (f.config.openrgb.attivo, f.config.hue.attivo) = (attive, attive);
        f.config.openrgb.usa_personale("Tastiera", true);
        f.config.hue.riposo = attive.then_some(Colore(0, 3, 0));
        let collegate = o.aperto;
        {
            let mut s = f.condiviso.lock().unwrap();
            (s.openrgb, s.hue, s.pausa) = (o, h, false);
            s.programma_openrgb = openrgb::programma::Fase::Manca;
        }
        let v = vista(&f);
        let nuovi = problemi(&f.config, &v).iter().filter(|p| matches!(p.bottone, Some((_, Azione::Luci(l))) if l != AltraLuce::Strip)).count();
        assert_eq!(nuovi, if attive && !collegate { 2 } else { 0 });
        use openrgb::programma::Fase::*;
        // Finché ci sta pensando StickPulse non è un problema.
        for (fase, problema) in
            [(Cerco, 0), (Avvio, 0), (Scarico, 0), (Manca, 1), (SenzaServer, 1), (SenzaVisualC, 1), (Errore("rotto".into()), 1)]
        {
            f.condiviso.lock().unwrap().programma_openrgb = fase;
            let v = vista(&f);
            let suoi = problemi(&f.config, &v).iter().filter(|p| matches!(p.bottone, Some((_, Azione::Luci(AltraLuce::OpenRgb))))).count();
            assert_eq!(suoi, if attive && !collegate { problema } else { 0 });
            (f.pagina, f.altra_luce) = (Pagina::Striscia, AltraLuce::OpenRgb);
            giro(&ctx, vec![], |ui| f.disegna(ui, &v));
        }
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
fn la_telemetria_spenta_si_accende_con_un_bottone() {
    let (_, mut f) = finestra();
    let bottone = |f: &Finestra| passi(&f.config, &vista(f))[2].bottone.map(|b| b.1);
    let quanti = |f: &Finestra| problemi(&f.config, &vista(f)).len();
    let telemetria = |f: &Finestra, cambia: fn(&mut crate::gioco::Telemetria)| cambia(&mut f.condiviso.lock().unwrap().telemetria);
    assert_eq!(bottone(&f), Some(Azione::Vai(Pagina::Impostazioni)));
    telemetria(&f, |t| t.versioni = vec!["LIVE".into()]);
    assert_eq!(bottone(&f), None);
    telemetria(&f, |t| t.spente = vec!["LIVE".into()]);
    assert_eq!(bottone(&f), Some(Azione::Accendi));
    // Chi ha già giocato lo vede solo se il gioco è aperto e non si collega.
    f.config.gioco_visto = true;
    assert_eq!((bottone(&f), quanti(&f)), (None, 0));
    telemetria(&f, |t| t.aperto = true);
    assert_eq!(problemi(&f.config, &vista(&f))[0].bottone.map(|b| b.1), Some(Azione::Accendi));
    f.condiviso.lock().unwrap().gioco = Gioco::Collegato;
    assert_eq!(quanti(&f), 0);
    f.condiviso.lock().unwrap().gioco = Gioco::Spento;
    f.fai(Azione::Accendi);
    assert!(f.config.accendi_telemetria);
    telemetria(&f, |t| (t.spente, t.da_riaprire) = (vec![], true));
    assert!(problemi(&f.config, &vista(&f))[0].testo.contains("Riapri"));
    // Se non si può scrivere si dice quali righe aggiungere.
    telemetria(&f, |t| (t.spente, t.errore) = (vec!["LIVE".into()], Some("sola lettura".into())));
    assert!(problemi(&f.config, &vista(&f))[0].rimedio.contains("server.game.telemetry.enabled = 1"));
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

/// Un clic in un punto di quello che si disegna.
fn clic(ctx: &egui::Context, dove: Pos2, mut disegna: impl FnMut(&mut Ui)) {
    let tasto = |pressed| Event::PointerButton { pos: dove, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    for eventi in [vec![], vec![Event::PointerMoved(dove)], vec![tasto(true)], vec![tasto(false)], vec![]] {
        giro(ctx, eventi, &mut disegna);
    }
}

fn pc(nome: &str) -> Luce {
    Luce::Pc(nome.into())
}

/// Due joystick uguali, uno spento, un pannello, la strip, due periferiche di cui una non usata, le Hue.
fn con_tante_luci() -> (egui::Context, Finestra) {
    let (ctx, mut f) = finestra();
    collega(&f, &[(1, Tipo::Virpil), (1, Tipo::Virpil), (2, Tipo::Ursa), (3, Tipo::Vkb), (4, Tipo::PannelloVirpil)].map(|(p, t)| dispositivo(p, t)));
    f.config.pannelli.push(4);
    (f.config.striscia.attiva, f.config.openrgb.attivo, f.config.hue.attivo) = (true, true, true);
    let periferica = |nome: &str, tipo| openrgb::Periferica { nome: nome.into(), tipo, ..Default::default() };
    let periferiche = vec![periferica("Tastiera", 5), periferica("Scheda", 0)];
    f.condiviso.lock().unwrap().openrgb = openrgb::Collegamento { aperto: true, periferiche };
    (ctx, f)
}

#[test]
fn le_luci_sono_quelle_in_uso() {
    let (_, mut f) = con_tante_luci();
    let quali = |f: &Finestra| luci(&f.config, &vista(f)).into_iter().map(|l| l.0).collect::<Vec<_>>();
    assert_eq!(quali(&f), [Luce::Joystick(1), Luce::Joystick(2), Luce::Strip, pc("Tastiera"), Luce::Hue]);
    f.config.scegli_uso(2, false, false);
    f.config.scegli_uso(3, true, true);
    f.config.openrgb.scelte = vec![("Tastiera".into(), false), ("Scheda".into(), true)];
    (f.config.striscia.attiva, f.config.hue.attivo) = (false, false);
    assert_eq!(quali(&f), [Luce::Joystick(1), Luce::Joystick(3), pc("Scheda")]);
    f.config.openrgb.attivo = false;
    assert_eq!(quali(&f).len(), 2);
    assert!(quali(&finestra().1).is_empty());
}

#[test]
fn le_situazioni_e_le_luci_si_disegnano() {
    let (ctx, vuota) = finestra();
    let (_, tante) = con_tante_luci();
    for (mut f, quante) in [(vuota, 0), (tante, 5)] {
        (f.pagina, f.diversi) = (Pagina::Colori, true);
        assert_eq!(luci(&f.config, &vista(&f)).len(), quante);
        for (segue, lampeggia) in [(true, true), (true, false), (false, true)] {
            let quando = f.scelta.unwrap();
            for (e, luce) in [Eccezione::Ignora, Eccezione::Colore(Colore(0, 3, 0))].into_iter().zip([Luce::Strip, Luce::Joystick(1)]) {
                f.config.imposta_reazione(Reazione { luce, segue, lampeggia, eccezioni: vec![(quando, e)] });
            }
            for pausa in [false, true] {
                f.condiviso.lock().unwrap().pausa = pausa;
                let v = vista(&f);
                for per_luci in [false, true] {
                    f.per_luci = per_luci;
                    giro(&ctx, vec![], |ui| f.disegna(ui, &v));
                }
            }
        }
    }
}

#[test]
fn una_scelta_rapida_cambia_solo_il_lampeggio() {
    let (ctx, mut f) = con_tante_luci();
    let tutte = luci(&f.config, &vista(&f));
    let quando = f.scelta.unwrap();
    f.config.imposta_reazione(Reazione { luce: Luce::Strip, segue: false, lampeggia: true, eccezioni: vec![(quando, Eccezione::Ignora)] });
    let posto = std::cell::Cell::new(Rect::NOTHING);
    let premi = |f: &mut Finestra, quale: usize| {
        let mut disegna = |ui: &mut Ui| {
            posto.set(ui.available_rect_before_wrap());
            f.scelta_rapida(ui, &tutte);
        };
        giro(&ctx, vec![], &mut disegna);
        let r = posto.get();
        clic(&ctx, pos2(r.left() + r.width() * (quale as f32 + 0.5) / 3.0, r.top() + 17.0), disegna);
    };
    for (i, q) in [(1, Lampeggiano::Joystick), (2, Lampeggiano::Nessuna), (0, Lampeggiano::Tutte), (1, Lampeggiano::Joystick)] {
        premi(&mut f, i);
        assert_eq!(Lampeggiano::adesso(&f.config, &tutte), Some(q));
        let strip = f.config.reazione(&Luce::Strip);
        assert!(!strip.segue && strip.eccezioni.len() == 1);
        // Le Hue non lampeggiano mai: non c'è niente da salvare.
        assert!(f.config.reazioni.iter().all(|r| r.luce != Luce::Hue));
    }
    let lampeggia = |l: &Luce| f.config.reazione(l).lampeggia;
    assert_eq!([Luce::Joystick(1), Luce::Joystick(2), Luce::Strip, pc("Tastiera")].map(|l| lampeggia(&l)), [true, true, false, false]);
    // Regolate una per una non corrispondono a niente.
    f.config.imposta_reazione(Reazione { lampeggia: false, ..Reazione::di_partenza(Luce::Joystick(1)) });
    assert_eq!(Lampeggiano::adesso(&f.config, &tutte), None);
    assert!(Lampeggiano::voci(&tutte[..1]).is_empty() && Lampeggiano::voci(&tutte[..2]).len() == 2);
}

#[test]
fn gli_interruttori_di_una_riga() {
    let (ctx, mut f) = con_tante_luci();
    let v = vista(&f);
    let area = std::cell::Cell::new(Rect::NOTHING);
    let premi = |f: &mut Finestra, luce: &Luce, dove: &dyn Fn(Rect) -> Pos2| {
        let mut disegna = |ui: &mut Ui| {
            area.set(Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), RIGA_LUCE)));
            f.riga_luce(ui, &v, luce, "prova");
        };
        giro(&ctx, vec![], &mut disegna);
        clic(&ctx, dove(area.get()), disegna);
    };
    let (segue, lampeggia) = (|a| interruttori(a)[0].center(), |a| interruttori(a)[1].center());
    let strip = |f: &Finestra| f.config.reazione(&Luce::Strip);
    premi(&mut f, &Luce::Strip, &lampeggia);
    assert!(strip(&f).segue && !strip(&f).lampeggia);
    premi(&mut f, &Luce::Strip, &segue);
    assert!(!strip(&f).segue);
    // Chi non segue il gioco non ha niente da far lampeggiare.
    premi(&mut f, &Luce::Strip, &lampeggia);
    assert!(!strip(&f).lampeggia);
    premi(&mut f, &Luce::Strip, &segue);
    premi(&mut f, &Luce::Strip, &lampeggia);
    premi(&mut f, &Luce::Hue, &lampeggia);
    assert!(f.config.reazioni.is_empty());
    // Il nome porta alla pagina della luce.
    premi(&mut f, &Luce::Joystick(2), &|a| a.left_center() + vec2(80.0, 0.0));
    assert_eq!((f.pagina, f.aperto), (Pagina::Dispositivi, Some(2)));
    premi(&mut f, &pc("Tastiera"), &|a| a.left_center() + vec2(80.0, 0.0));
    assert_eq!((f.pagina, f.altra_luce), (Pagina::Striscia, AltraLuce::OpenRgb));
}

#[test]
fn i_disegni_mostrano_quello_che_fa_ogni_luce() {
    let (_, mut f) = con_tante_luci();
    let quando = Condizione::Missile;
    let (rosso, verde) = (Colore(3, 0, 0), Colore(0, 3, 0));
    let evento = |f: &Finestra, l: &Luce| vista(f).evento_per(&f.config, l);
    let (stick, strip) = (Luce::Joystick(1), Luce::Strip);
    assert_eq!(evento(&f, &strip), None);
    f.condiviso.lock().unwrap().attiva = Some(quando);
    f.config.imposta_reazione(Reazione { luce: strip.clone(), segue: true, lampeggia: false, eccezioni: vec![(quando, Eccezione::Colore(verde))] });
    assert_eq!((evento(&f, &stick), evento(&f, &strip)), (Some(rosso), Some(verde)));
    f.condiviso.lock().unwrap().passo = 1;
    assert_eq!((evento(&f, &stick), evento(&f, &strip)), (Some(SPENTO), Some(verde)));
    assert_eq!(eccezioni(&f.config, &strip), [quando]);
    // Chi non segue il gioco si accende solo se si prova la luce in sé.
    f.config.imposta_reazione(Reazione { segue: false, ..Reazione::di_partenza(strip.clone()) });
    let prova = f.config.regole.iter().find(|r| r.quando == quando).unwrap().clone();
    for (grezza, atteso) in [(false, None), (true, Some(SPENTO)), (false, None)] {
        if grezza { f.prova_luci(&prova) } else { f.prova(&prova) }
        assert_eq!(evento(&f, &strip), atteso);
    }
    let v = vista(&f);
    assert_eq!(mostra(&f.config, &v, &dispositivo(1, Tipo::Virpil)), quando.nome());
    f.config.imposta_reazione(Reazione { segue: false, ..Reazione::di_partenza(stick.clone()) });
    assert_eq!(mostra(&f.config, &v, &dispositivo(1, Tipo::Virpil)), "Colori del profilo VIRPIL");
    f.condiviso.lock().unwrap().pausa = true;
    assert_eq!(evento(&f, &pc("Tastiera")), None);
}

/// Le tre scelte di una luce dentro una situazione.
#[test]
fn un_eccezione_si_mette_e_si_toglie() {
    let (ctx, mut f) = finestra();
    collega(&f, &[dispositivo(1, Tipo::Virpil)]);
    f.config.striscia.attiva = true;
    f.diversi = true;
    let (v, r) = (vista(&f), f.config.regole[1].clone());
    let (fine, alto) = (std::cell::Cell::new(Rect::NOTHING), std::cell::Cell::new(0.0));
    for (quale, atteso) in [(2, Some(Eccezione::Ignora)), (1, Some(Eccezione::Colore(r.colore))), (0, None)] {
        let mut disegna = |ui: &mut Ui| {
            f.per_luce(ui, &v, r.quando, r.colore);
            fine.set(ui.min_rect());
        };
        giro(&ctx, vec![], &mut disegna);
        // La riga della strip è l'ultima, finché non si apre la sua tavolozza: il punto si prende la prima volta.
        if alto.get() == 0.0 {
            alto.set(fine.get().bottom() - 17.0);
        }
        let area = fine.get();
        let dove = pos2(area.left() + area.width() * (quale as f32 + 0.5) / 3.0, alto.get());
        clic(&ctx, dove, disegna);
        assert_eq!(f.config.reazione(&Luce::Strip).eccezione(r.quando), atteso);
        assert_eq!(f.config.reazione(&Luce::Joystick(1)).eccezione(r.quando), None);
    }
}

#[test]
fn le_luci_della_nave_sono_quelle_a_colori() {
    let (_, mut f) = con_tante_luci();
    let v = vista(&f);
    let quali: Vec<_> = super::navi::colorabili(&f.config, &v).into_iter().map(|l| l.0).collect();
    assert_eq!(quali, [Luce::Joystick(1), Luce::Strip, pc("Tastiera"), Luce::Hue]);
    let nave = crate::sc::VehicleState { class_name: "AEGS_Gladius".into(), ..Default::default() };
    {
        let mut s = f.condiviso.lock().unwrap();
        s.gioco = Gioco::Collegato;
        s.frame = Some(crate::sc::TelemetryStreamResponse { vehicle: Some(crate::sc::VehicleFrame { state: Some(nave) }), ..Default::default() });
    }
    f.config.navi.attivo = true;
    let (v, stick) = (vista(&f), dispositivo(1, Tipo::Virpil));
    assert_eq!((luce(&f.config, &v, &stick), mostra(&f.config, &v, &stick)), (Some(schermo(Colore(0, 3, 3))), "Colore della nave".into()));
    assert!(mostra(&f.config, &v, &dispositivo(2, Tipo::Ursa)).starts_with("Luce al"));
    f.config.navi.scegli(&Luce::Joystick(1), false);
    assert_eq!(luce(&f.config, &v, &stick), None);
}

#[test]
fn il_colore_aggiunto_si_distingue() {
    let mut r = regole_di_partenza().into_iter().find(|r| r.effetto == Effetto::Veloce).unwrap();
    while r.colori().len() < crate::config::Regola::MASSIMO_COLORI {
        let c = super::colori::nuovo_colore(&r, None);
        assert!(!r.colori().contains(&c));
        r.altri.push(c);
    }
    // Sui pannelli solo i colori che hanno, mai uguale a quelli accanto.
    let l = Logitech::Switch;
    (r.colore, r.alterna) = (l.colori().iter().find(|c| c.0 != SPENTO).unwrap().0, SPENTO);
    r.altri.clear();
    for _ in 0..4 {
        let c = super::colori::nuovo_colore(&r, Some(l));
        assert!(l.colori().iter().any(|v| v.0 == c) && c != r.colore && Some(&c) != r.colori().last());
        r.altri.push(c);
    }
}

/// Con il pulsante si arriva al massimo e non oltre; la X toglie quello giusto.
#[test]
fn i_colori_si_aggiungono_e_si_tolgono() {
    use crate::config::Regola;
    let (ctx, _) = finestra();
    let mut r = regole_di_partenza().into_iter().find(|r| r.effetto == Effetto::Veloce).unwrap();
    let area = std::cell::Cell::new(Rect::NOTHING);
    let premi = |r: &mut Regola, dove: fn(Rect) -> Pos2| {
        let mut disegna = |ui: &mut Ui| {
            super::colori::altri_colori(ui, r, None);
            area.set(ui.min_rect());
        };
        giro(&ctx, vec![], &mut disegna);
        giro(&ctx, vec![], &mut disegna);
        let punto = dove(area.get());
        clic(&ctx, punto, disegna);
    };
    for quanti in 3..=Regola::MASSIMO_COLORI {
        premi(&mut r, |a| a.left_bottom() + vec2(20.0, -18.0));
        assert_eq!(r.colori().len(), quanti);
    }
    let altri = r.altri.clone();
    // Arrivati al massimo il pulsante non c'è più: lì sotto resta la tavolozza dell'ultimo.
    premi(&mut r, |a| a.left_bottom() + vec2(20.0, -18.0));
    assert_eq!(r.altri, altri);
    premi(&mut r, |a| a.right_top() + vec2(-17.0, 22.0));
    assert_eq!(r.altri, altri[1..]);
}
