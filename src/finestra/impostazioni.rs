//! Avvio, aggiornamenti, collegamento al gioco e ripristino.
use super::{Finestra, pezzi::*, stato::Vista};
use crate::{
    aggiornamento::{AUTORE, Fase, PAGINA, VERSIONE},
    avvio::AVVIO,
    config::regole_di_partenza,
    stile::*,
};
use eframe::egui::{Button, Margin, TextEdit, Ui, vec2};
use egui_phosphor::regular as segni;

impl Finestra {
    pub(super) fn impostazioni(&mut self, ui: &mut Ui, v: &Vista) {
        scheda(ui, |ui| {
            ui.heading("Avvio e chiusura");
            let dove = if self.config.resta_acceso { "nascosto vicino all'orologio" } else { "ridotto a icona" };
            let spiega = &format!("Parte {dove} quando accendi il PC e aspetta il gioco");
            if opzione(ui, &mut self.con_windows, "Avvia con Windows", spiega) {
                if let Err(e) = AVVIO.imposta(self.con_windows, &self.exe) {
                    self.avviso = Some((ROSSO, format!("Avvio con Windows non cambiato: {e}")));
                }
                self.con_windows = AVVIO.attivo();
            }
            let spiega = "La X lo mette tra le icone vicino all'orologio. Per chiuderlo: tasto destro sull'icona, Esci";
            opzione(ui, &mut self.config.resta_acceso, "Resta acceso quando chiudi la finestra", spiega);
        });
        scheda(ui, |ui| self.aggiornamenti(ui, v));
        scheda(ui, |ui| {
            ui.heading("Star Citizen");
            ui.label("Il gioco viene trovato da solo. Serve la sua telemetria, e Game Telemetry attiva in Opzioni, Comms, FOIP, VR & Head Tracking.");
            ui.add_space(4.0);
            let spiega = "Aggiunge due righe al file user.cfg del gioco, se mancano, e le rimette quando spariscono. Spegnendola le toglie";
            opzione(ui, &mut self.config.accendi_telemetria, "Tieni accesa la telemetria del gioco", spiega);
            self.telemetria(ui, v);
            ui.add_space(4.0);
            ui.label("Cartella StarCitizen");
            let campo = TextEdit::singleline(&mut self.config.cartella_gioco).hint_text("Trovata da sola");
            ui.add(campo.desired_width(480.0).margin(Margin::symmetric(12, 8)));
            altro(ui, "indirizzo", "Altre opzioni", |ui| {
                ui.label("Indirizzo della telemetria");
                ui.add(TextEdit::singleline(&mut self.config.indirizzo).desired_width(220.0).margin(Margin::symmetric(12, 8)));
                ui.label(tenue("Di solito è 127.0.0.1:2942 e non va cambiato."));
            });
        });
        scheda(ui, |ui| {
            ui.heading("Prove e ripristino");
            ui.horizontal(|ui| {
                self.bottone_simulatore(ui);
                ui.spacing_mut().interact_size.y = 36.0;
                ui.menu_button(format!("{}  Rimetti i colori di partenza", segni::ARROW_COUNTER_CLOCKWISE), |ui| {
                    ui.set_min_width(300.0);
                    ui.label("Si perdono colori, ordine e soglie delle situazioni.");
                    if ui.add(Button::new("Sì, rimettili").min_size(vec2(0.0, 36.0))).clicked() {
                        self.ricorda("Colori di partenza rimessi".into());
                        self.config.regole = regole_di_partenza();
                        self.config.standard = None;
                        ui.close();
                    }
                });
            });
        });
        scheda(ui, |ui| {
            ui.heading("Informazioni");
            ui.label(format!("StickPulse {VERSIONE}, sviluppato da {AUTORE}"));
            ui.horizontal(|ui| {
                ui.hyperlink_to(format!("{}  Progetto su GitHub", segni::GITHUB_LOGO), PAGINA);
                ui.add_space(12.0);
                ui.hyperlink_to(format!("{}  Segnala un problema", segni::WARNING), format!("{PAGINA}/issues"));
            });
            ui.label(tenue("Legge soltanto la telemetria del gioco, che resta su questo PC. Su Internet contatta solo GitHub, per gli aggiornamenti, e Codeberg, se chiedi di scaricare OpenRGB."));
            ui.label(tenue(
                "Progetto gratuito, indipendente e non ufficiale: non è approvato né supportato da Roberts Space Industries, Cloud Imperium Games, VIRPIL Controls, WINWING, VKB, Logitech, Philips Hue o OpenRGB.",
            ));
        });
    }

    fn telemetria(&self, ui: &mut Ui, v: &Vista) {
        let t = &v.telemetria;
        let (colore, testo) = if t.versioni.is_empty() {
            (GIALLO, "Non trovo Star Citizen: indica qui sotto la sua cartella".into())
        } else if let Some(e) = t.errore.as_ref().filter(|_| !t.spente.is_empty()) {
            (ROSSO, format!("Non riesco a cambiare {e}"))
        } else if t.spente.is_empty() {
            (VERDE, format!("Accesa in {}", t.versioni.join(", ")))
        } else {
            (GIALLO, format!("Spenta in {}", t.spente.join(", ")))
        };
        stato(ui, colore, &testo);
    }

    fn aggiornamenti(&mut self, ui: &mut Ui, v: &Vista) {
        ui.heading("Aggiornamenti");
        let spiega = "Scarica le versioni nuove da GitHub senza interromperti: partono al riavvio successivo";
        opzione(ui, &mut self.config.aggiorna_da_solo, "Aggiorna da solo", spiega);
        let (colore, testo) = match &v.aggiornamento {
            Fase::Fermo => (TENUE, format!("Hai la {VERSIONE}")),
            Fase::Cerco => (TENUE, "Controllo…".into()),
            Fase::Aggiornato => (VERDE, format!("Hai l'ultima versione, la {VERSIONE}")),
            Fase::NessunaRelease => (TENUE, format!("Hai la {VERSIONE}. Su GitHub non c'è ancora nessuna versione")),
            Fase::Disponibile(n) => (GIALLO, format!("È uscita la {n}")),
            Fase::Scarico(n) => (TENUE, format!("Scarico la {n}…")),
            Fase::Pronto(n) => (VERDE, format!("La {n} è installata, manca solo il riavvio")),
            Fase::Errore(e) => (ROSSO, e.clone()),
        };
        stato(ui, colore, &testo);
        match &v.aggiornamento {
            Fase::Pronto(_) => {
                if principale(ui, "Riavvia adesso").clicked() {
                    self.riavvia(ui);
                }
            }
            f => {
                let fermo = !matches!(f, Fase::Cerco | Fase::Scarico(_));
                let testo = if matches!(f, Fase::Disponibile(_)) { "Scarica e installa" } else { "Controlla adesso" };
                if ui.add_enabled(fermo, Button::new(testo).min_size(vec2(0.0, 36.0))).clicked() {
                    self.condiviso.lock().unwrap().cerca_aggiornamento = true;
                }
            }
        }
    }
}
