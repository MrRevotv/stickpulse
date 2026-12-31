//! La scheda di tastiere, mouse e altre periferiche comandate attraverso OpenRGB.
use super::{Finestra, pezzi::*, stato::*};
use crate::stile::*;
use eframe::egui::Ui;
use egui_phosphor::regular as segni;

impl Finestra {
    pub(super) fn openrgb(&mut self, ui: &mut Ui, v: &Vista) {
        let c = &mut self.config.openrgb;
        scheda(ui, |ui| {
            ui.heading("Tastiera e mouse");
            opzione(ui, &mut c.attivo, "Usa tastiera e mouse", "Mostrano le stesse situazioni dei joystick, su tutti i tasti");
            if !c.attivo {
                ui.add_space(4.0);
                ui.label(tenue("Serve OpenRGB, un programma gratuito che comanda le luci di molte marche."));
            }
        });
        if !c.attivo {
            return;
        }
        scheda(ui, |ui| {
            ui.heading("Collegamento");
            if v.openrgb.aperto {
                stato(ui, VERDE, "Collegato a OpenRGB");
                return;
            }
            stato(ui, GIALLO, "OpenRGB non risponde");
            ui.label("1. Installa e apri OpenRGB.");
            ui.label("2. Nella sua scheda SDK Server premi Start Server.");
            ui.label("3. Lascialo aperto: StickPulse si collega da solo.");
            ui.hyperlink_to(format!("{}  Scarica OpenRGB", segni::DOWNLOAD_SIMPLE), "https://openrgb.org");
            if let Some(e) = &v.openrgb.errore {
                ui.label(tenue(format!("Dettaglio: {e}")));
            }
        });
        if !v.openrgb.aperto {
            return;
        }
        scheda(ui, |ui| {
            ui.heading("Che cosa si colora");
            if v.openrgb.periferiche.is_empty() {
                ui.label("OpenRGB non ha trovato niente: controlla nella sua finestra se la tua tastiera e il tuo mouse sono compatibili.");
            }
            for p in &v.openrgb.periferiche {
                let mut usa = c.usa(p);
                if opzione(ui, &mut usa, &p.nome, p.che_cosa()) {
                    c.scegli(p, usa);
                }
            }
            ui.add_space(4.0);
            ui.label(tenue("Quando non succede niente tornano com'erano, oppure seguono il colore standard se ne hai scelto uno in Colori."));
            ui.label(tenue("Se i colori cambiano da soli chiudi il programma del produttore, che può contendersi le luci."));
        });
    }
}
