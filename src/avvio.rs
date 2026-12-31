//! L'avvio insieme a Windows: una voce nel registro dell'utente, senza permessi di amministratore.
use std::path::Path;
use windows_registry::{CURRENT_USER, Key, Result};

/// L'argomento con cui Windows apre il programma: parte nascosto vicino all'orologio, o ridotto a icona se l'utente non vuole.
pub const RIDOTTO: &str = "--ridotto";

const NOME: &str = "StickPulse";
const VOCI: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Qui Gestione attività segna le voci che l'utente ha spento.
const CONSENSI: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

pub struct Avvio {
    voci: &'static str,
    consensi: &'static str,
}

pub const AVVIO: Avvio = Avvio { voci: VOCI, consensi: CONSENSI };

fn comando(exe: &Path) -> String {
    format!("\"{}\" {RIDOTTO}", exe.display())
}

fn togli(chiave: &Key) -> Result<()> {
    if chiave.get_value(NOME).is_ok() { chiave.remove_value(NOME) } else { Ok(()) }
}

impl Avvio {
    fn voce(&self) -> Option<String> {
        CURRENT_USER.open(self.voci).ok()?.get_string(NOME).ok()
    }

    pub fn attivo(&self) -> bool {
        // Il primo byte è dispari quando la voce è spenta.
        let spenta = CURRENT_USER.open(self.consensi).and_then(|k| k.get_value(NOME));
        self.voce().is_some() && !spenta.is_ok_and(|v| v.first().is_some_and(|b| b & 1 == 1))
    }

    pub fn imposta(&self, acceso: bool, exe: &Path) -> Result<()> {
        let voci = CURRENT_USER.create(self.voci)?;
        if acceso {
            voci.set_string(NOME, comando(exe))?;
        } else {
            togli(&voci)?;
        }
        togli(&CURRENT_USER.create(self.consensi)?)
    }

    /// Se il programma è stato spostato, la voce deve seguirlo.
    pub fn segui(&self, exe: &Path) {
        let Some(voce) = self.voce() else { return };
        let vecchio = voce.trim_start_matches('"').split('"').next().unwrap_or_default();
        if !Path::new(vecchio).exists()
            && let Ok(voci) = CURRENT_USER.create(self.voci)
        {
            let _ = voci.set_string(NOME, comando(exe));
        }
    }
}

#[cfg(test)]
mod prove {
    use super::*;

    /// In una chiave a parte, non in quella vera di Windows.
    #[test]
    fn si_accende_si_spegne_e_segue_il_programma() {
        const PROVA: &str = r"Software\StickPulse-prova";
        let a = Avvio { voci: r"Software\StickPulse-prova\Run", consensi: r"Software\StickPulse-prova\Consensi" };
        let _ = CURRENT_USER.remove_tree(PROVA);
        let qui = std::env::current_exe().unwrap();
        assert!(!a.attivo());
        a.imposta(false, &qui).unwrap();
        a.imposta(true, &qui).unwrap();
        assert!(a.attivo());
        assert_eq!(a.voce(), Some(format!("\"{}\" --ridotto", qui.display())));

        // Spento e riacceso da Gestione attività, poi riacceso da qui.
        let consensi = CURRENT_USER.create(a.consensi).unwrap();
        for (byte, atteso) in [(3, false), (2, true), (3, false)] {
            consensi.set_bytes(NOME, windows_registry::Type::Bytes, &[byte, 0, 0, 0]).unwrap();
            assert_eq!(a.attivo(), atteso);
        }
        a.imposta(true, &qui).unwrap();
        assert!(a.attivo());

        // Un'altra copia non ruba il posto a quella che c'è ancora, ma prende quello di una sparita.
        let altro = Path::new(r"C:\Una cartella\StickPulse.exe");
        a.segui(altro);
        assert_eq!(a.voce(), Some(comando(&qui)));
        a.imposta(true, altro).unwrap();
        a.segui(&qui);
        assert_eq!(a.voce(), Some(comando(&qui)));

        a.imposta(false, &qui).unwrap();
        assert!(!a.attivo() && a.voce().is_none());
        a.segui(&qui);
        assert!(a.voce().is_none());
        CURRENT_USER.remove_tree(PROVA).unwrap();
    }
}
