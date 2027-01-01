//! La scheda di tastiere, mouse, componenti del PC e altre periferiche comandate attraverso OpenRGB.
use super::{Finestra, luci::come_reagisce, pezzi::*, stato::*};
use crate::{openrgb::{Periferica, programma::Fase}, reazioni::Luce, stile::*};
use eframe::egui::{Slider, Ui};

const VISUAL_C: &str = "https://aka.ms/vs/17/release/vc_redist.x64.exe";

impl Finestra {
    pub(super) fn openrgb(&mut self, ui: &mut Ui, v: &Vista) {
        scheda(ui, |ui| {
            ui.heading("Tastiera, mouse e PC");
            opzione(ui, &mut self.config.openrgb.attivo, "Usa tastiera, mouse e PC", "Mostrano le stesse situazioni dei joystick, su tutti i LED");
            if !self.config.openrgb.attivo {
                ui.add_space(4.0);
                ui.label(tenue("Anche scheda madre, scheda video, ventole e monitor, se sono compatibili con OpenRGB."));
            }
        });
        if !self.config.openrgb.attivo {
            return;
        }
        scheda(ui, |ui| self.programma_openrgb(ui, v));
        if !v.openrgb.aperto {
            return;
        }
        scheda(ui, |ui| {
            ui.heading("Che cosa si colora");
            if v.openrgb.periferiche.is_empty() {
                ui.label("Non ho ancora trovato niente. La ricerca dura qualche secondo; poi prova a collegare tastiera e mouse con il cavo.");
            }
            if v.openrgb.periferiche.iter().any(|p| self.config.openrgb.usa(p)) {
                ui.label(tenue("Chi non segue il gioco resta come quando non succede niente. Chi non lampeggia cambia colore e resta fisso."));
            }
            for (i, p) in v.openrgb.periferiche.iter().enumerate() {
                ui.separator();
                let c = &mut self.config.openrgb;
                let mut usa = c.usa(p);
                if opzione(ui, &mut usa, forte(&p.nome), p.che_cosa()) {
                    c.scegli(p, usa);
                }
                if usa {
                    ui.push_id(("periferica", i), |ui| rientro(ui, |ui| self.periferica(ui, p)));
                }
            }
            ui.separator();
            ui.label(tenue("Quando non succede niente tornano com'erano, o prendono il colore scelto in Colori, alla voce Tutto il resto del tempo."));
            ui.label(tenue("Se i colori cambiano da soli chiudi il programma del produttore, che può contendersi le luci."));
        });
    }

    /// Quello che si può scegliere di una periferica usata.
    fn periferica(&mut self, ui: &mut Ui, p: &Periferica) {
        come_reagisce(ui, &mut self.config, &Luce::Pc(p.nome.clone()), false);
        let c = &mut self.config.openrgb;
        ui.horizontal(|ui| {
            ui.spacing_mut().slider_width = 260.0;
            let mut quanta = c.luminosita(&p.nome);
            if ui.add(Slider::new(&mut quanta, 1..=100).suffix("%")).changed() {
                c.imposta_luminosita(&p.nome, quanta);
            }
            ui.label("Luminosità");
        });
        if p.zone.iter().any(|z| z.regolabile()) {
            ui.label(tenue("Quanti LED ci sono su ogni connettore? Se non lo sai, aumenta finché si accendono tutti."));
        }
        for z in p.zone.iter().filter(|z| z.regolabile()) {
            ui.push_id(&z.nome, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().slider_width = 260.0;
                    let mut quanti = c.misura(p, &z.nome).unwrap_or(z.led);
                    if ui.add(Slider::new(&mut quanti, 0..=z.massimo).suffix(" LED")).changed() {
                        c.imposta_misura(p, &z.nome, quanti);
                    }
                    ui.label(&z.nome);
                });
            });
        }
        if p.zone.iter().any(|z| z.led > 0) {
            self.dipingi(ui, p);
        }
    }

    fn programma_openrgb(&mut self, ui: &mut Ui, v: &Vista) {
        ui.heading("Collegamento");
        if v.openrgb.aperto {
            stato(ui, VERDE, "Collegato a OpenRGB");
            return;
        }
        let scarica = match &v.programma_openrgb {
            Fase::Cerco | Fase::Avvio => {
                stato(ui, GIALLO, "Avvio OpenRGB…");
                None
            }
            Fase::Scarico => {
                stato(ui, GIALLO, "Scarico OpenRGB…");
                ui.label(tenue("Sono 22 MB. Puoi continuare a usare StickPulse."));
                None
            }
            Fase::Manca => {
                stato(ui, TENUE, "Serve OpenRGB, un programma gratuito");
                ui.label("StickPulse lo scarica una volta sola, lo avvia senza finestre né icone e lo chiude quando esce.");
                Some("Scarica e usa")
            }
            Fase::SenzaServer => {
                stato(ui, GIALLO, "OpenRGB è già aperto, ma non accetta collegamenti");
                ui.label("Chiudilo, e ci pensa StickPulse. Oppure, nella sua scheda SDK Server, premi Start Server.");
                None
            }
            Fase::SenzaVisualC => {
                stato(ui, ROSSO, "Manca un componente di Windows");
                ui.label("OpenRGB ha bisogno di Microsoft Visual C++. Installalo e poi riprova.");
                ui.hyperlink_to("Scarica Visual C++ da Microsoft", VISUAL_C);
                Some("Riprova")
            }
            Fase::Errore(e) => {
                stato(ui, ROSSO, e);
                Some("Scarica di nuovo")
            }
        };
        if scarica.is_some_and(|testo| principale(ui, testo).clicked()) {
            self.condiviso.lock().unwrap().programma_openrgb = Fase::Scarico;
        }
    }
}
