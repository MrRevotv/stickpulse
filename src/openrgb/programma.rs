//! OpenRGB scaricato e tenuto acceso da StickPulse: senza finestra e senza icona, si chiude insieme a noi.
//! Se ce n'è già uno aperto dall'utente si usa quello, e non lo si tocca.
use crate::{Condiviso, aggiornamento, config::Config};
use sha2::{Digest, Sha256};
use std::{
    ffi::c_void,
    fs, io,
    os::windows::{io::AsRawHandle, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command},
    ptr::null,
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE},
    System::{
        Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS},
        JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JobObjectExtendedLimitInformation, SetInformationJobObject,
        },
    },
};

/// Una versione precisa, provata con StickPulse: cambiandola va cambiata anche l'impronta.
const VERSIONE: &str = "1.1";
const INDIRIZZO: &str = "https://codeberg.org/OpenRGB/OpenRGB/releases/download/release_1.1/OpenRGB_1.1_Windows_64_8e16de2.zip";
const IMPRONTA: &str = "63291726c6fc84eb479ef2ee752e97e1187f6ce9c49fd27eee40ded588a8172a";
const MASSIMO: u64 = 100 * 1024 * 1024;
const EXE: &str = "OpenRGB.exe";
/// Le librerie Microsoft che servono a OpenRGB e che lui non porta con sé.
const VISUAL_C: [&str; 4] = ["msvcp140.dll", "msvcp140_1.dll", "msvcp140_codecvt_ids.dll", "vcruntime140_1.dll"];
const SENZA_FINESTRA: u32 = 0x0800_0000;
/// Se si chiude prima di così non è riuscito a partire.
const PRESTO: Duration = Duration::from_secs(20);
const RIPROVA: Duration = Duration::from_secs(60);

/// A che punto è, quando non si è collegati.
#[derive(Clone, PartialEq, Debug, Default)]
pub enum Fase {
    #[default]
    Cerco,
    /// Non c'è: l'utente può chiedere di scaricarlo.
    Manca,
    /// Lo chiede la finestra, e resta così finché non è pronto.
    Scarico,
    Avvio,
    /// L'utente ne ha aperto uno suo, ma con il server spento.
    SenzaServer,
    SenzaVisualC,
    Errore(String),
}

/// Quando si chiude, anche perché StickPulse si è bloccato, Windows chiude i processi che contiene.
struct Recinto(HANDLE);

impl Recinto {
    fn intorno(figlio: &Child) -> io::Result<Recinto> {
        unsafe {
            let h = CreateJobObjectW(null(), null());
            if h.is_null() {
                return Err(io::Error::last_os_error());
            }
            let recinto = Recinto(h);
            let mut limiti: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            limiti.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let (dati, lungo) = ((&raw const limiti).cast::<c_void>(), size_of_val(&limiti) as u32);
            if SetInformationJobObject(h, JobObjectExtendedLimitInformation, dati, lungo) == 0
                || AssignProcessToJobObject(h, figlio.as_raw_handle()) == 0
            {
                return Err(io::Error::last_os_error());
            }
            Ok(recinto)
        }
    }
}

impl Drop for Recinto {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

struct Acceso {
    figlio: Child,
    da: Instant,
    _recinto: Recinto,
}

pub struct Programma {
    cartella: PathBuf,
    acceso: Option<Acceso>,
    scarico: Option<JoinHandle<Result<(), Fase>>>,
    /// Dopo un avvio non riuscito si aspetta un po'.
    non_prima: Option<Instant>,
}

impl Programma {
    pub fn nuovo() -> Programma {
        Programma::in_cartella(Config::cartella().join("openrgb"))
    }

    pub fn in_cartella(cartella: PathBuf) -> Programma {
        Programma { cartella, acceso: None, scarico: None, non_prima: None }
    }

    fn exe(&self) -> PathBuf {
        self.cartella.join(VERSIONE).join(EXE)
    }

    /// Da chiamare spesso: comincia lo scaricamento quando la finestra lo chiede, e ne raccoglie l'esito.
    /// Vero quando è appena finito bene.
    pub fn segui(&mut self, condiviso: &Condiviso) -> bool {
        if let Some(s) = self.scarico.take_if(|s| s.is_finished()) {
            let esito = s.join().unwrap_or_else(|_| Err(Fase::Errore("Installazione interrotta".into())));
            let bene = esito.is_ok();
            condiviso.lock().unwrap().programma_openrgb = esito.err().unwrap_or(Fase::Avvio);
            return bene;
        }
        if self.scarico.is_none() && condiviso.lock().unwrap().programma_openrgb == Fase::Scarico {
            // Windows non lascia sostituire un programma aperto.
            self.chiudi();
            self.non_prima = None;
            let cartella = self.cartella.clone();
            self.scarico = Some(thread::spawn(move || installa(&cartella)));
        }
        false
    }

    /// Nessuno risponde: se si può lo si accende. Dice a che punto si è.
    pub fn accendi(&mut self) -> Fase {
        if self.scarico.is_some() {
            return Fase::Scarico;
        }
        if let Some(a) = &mut self.acceso {
            match a.figlio.try_wait() {
                Ok(None) if a.da.elapsed() < RIPROVA => return Fase::Avvio,
                Ok(None) => return Fase::Errore("OpenRGB è acceso ma non risponde".into()),
                _ if a.da.elapsed() < PRESTO => self.non_prima = Some(Instant::now() + RIPROVA),
                _ => {}
            }
            self.acceso = None;
        }
        if aperto_dall_utente() {
            return Fase::SenzaServer;
        }
        if !self.exe().exists() {
            return Fase::Manca;
        }
        if !visual_c() {
            return Fase::SenzaVisualC;
        }
        if self.non_prima.is_some_and(|t| Instant::now() < t) {
            return Fase::Errore("OpenRGB si è chiuso subito dopo l'avvio".into());
        }
        match self.avvia() {
            Ok(a) => {
                self.acceso = Some(a);
                Fase::Avvio
            }
            Err(e) => Fase::Errore(format!("OpenRGB non parte: {e}")),
        }
    }

    fn avvia(&self) -> io::Result<Acceso> {
        let impostazioni = self.cartella.join("impostazioni");
        // Ne scrive uno a ogni avvio e non li toglie mai.
        let _ = fs::remove_dir_all(impostazioni.join("logs"));
        fs::create_dir_all(&impostazioni)?;
        let mut figlio = Command::new(self.exe())
            .args(["--server", "--noautoconnect", "--config"])
            .arg(&impostazioni)
            .current_dir(&self.cartella)
            .creation_flags(SENZA_FINESTRA)
            .spawn()?;
        match Recinto::intorno(&figlio) {
            Ok(_recinto) => Ok(Acceso { figlio, da: Instant::now(), _recinto }),
            Err(e) => {
                let _ = figlio.kill();
                Err(e)
            }
        }
    }

    pub fn chiudi(&mut self) {
        if let Some(mut a) = self.acceso.take() {
            let _ = a.figlio.kill();
            let _ = a.figlio.wait();
        }
    }
}

impl Drop for Programma {
    fn drop(&mut self) {
        self.chiudi();
    }
}

fn visual_c() -> bool {
    let windows = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    VISUAL_C.iter().all(|f| windows.join("System32").join(f).exists())
}

/// Da chiamare solo quando il nostro è chiuso: due insieme si contenderebbero le periferiche.
fn aperto_dall_utente() -> bool {
    unsafe {
        let foto = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if foto == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut p: PROCESSENTRY32W = std::mem::zeroed();
        p.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let (mut altro, mut trovato) = (Process32FirstW(foto, &mut p), false);
        while altro != 0 && !trovato {
            let lungo = p.szExeFile.iter().position(|c| *c == 0).unwrap_or(p.szExeFile.len());
            trovato = String::from_utf16_lossy(&p.szExeFile[..lungo]).eq_ignore_ascii_case(EXE);
            altro = Process32NextW(foto, &mut p);
        }
        CloseHandle(foto);
        trovato
    }
}

fn installa(cartella: &Path) -> Result<(), Fase> {
    if !visual_c() {
        return Err(Fase::SenzaVisualC);
    }
    let dati = aggiornamento::scarica(&aggiornamento::agente(true), INDIRIZZO, MASSIMO)
        .map_err(|e| Fase::Errore(format!("Download non riuscito: {e}")))?;
    if aggiornamento::impronta(&Sha256::digest(&dati)) != IMPRONTA {
        return Err(Fase::Errore("Il file scaricato non è quello atteso, non lo uso".into()));
    }
    estrai(cartella, &dati).map_err(|e| Fase::Errore(format!("Non riesco a installare OpenRGB: {e}")))
}

/// Si prepara tutto a parte: un'installazione lasciata a metà non deve sembrare buona.
fn estrai(cartella: &Path, dati: &[u8]) -> io::Result<()> {
    let (nuovo, finale) = (cartella.join("nuovo"), cartella.join(VERSIONE));
    via(&nuovo)?;
    fs::create_dir_all(&nuovo)?;
    let zip = nuovo.join("openrgb.zip");
    fs::write(&zip, dati)?;
    // Il tar di Windows capisce anche gli zip.
    let windows = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    let esito = Command::new(windows.join(r"System32\tar.exe"))
        .args(["-xf", "openrgb.zip"])
        .current_dir(&nuovo)
        .creation_flags(SENZA_FINESTRA)
        .status()?;
    if !esito.success() {
        return Err(io::Error::other("l'archivio non si apre"));
    }
    // Nell'archivio sta tutto dentro una cartella.
    let dentro = fs::read_dir(&nuovo)?.flatten().map(|f| f.path()).find(|f| f.join(EXE).exists());
    let dentro = dentro.ok_or_else(|| io::Error::other(format!("nell'archivio manca {EXE}")))?;
    via(&finale)?;
    // Un antivirus che sta guardando i file appena scritti può bloccarli per un momento.
    let mut prove = 0;
    while let Err(e) = fs::rename(&dentro, &finale) {
        prove += 1;
        if prove == 10 {
            return Err(e);
        }
        thread::sleep(Duration::from_millis(500));
    }
    let _ = via(&nuovo);
    Ok(())
}

fn via(cartella: &Path) -> io::Result<()> {
    match fs::remove_dir_all(cartella) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod prove {
    use super::*;

    fn cartella(nome: &str) -> PathBuf {
        let c = std::env::temp_dir().join(format!("stickpulse-openrgb-{nome}-{}", std::process::id()));
        via(&c).unwrap();
        fs::create_dir_all(&c).unwrap();
        c
    }

    #[test]
    fn un_archivio_sbagliato_non_si_installa() {
        let c = cartella("rotto");
        assert!(estrai(&c, b"non sono uno zip").is_err());
        assert!(!c.join(VERSIONE).exists());
        via(&c).unwrap();
    }

    #[test]
    fn un_archivio_buono_prende_il_posto_di_quello_di_prima() {
        let c = cartella("buono");
        let fonte = c.join("fonte");
        fs::create_dir_all(fonte.join("OpenRGB Windows 64-bit")).unwrap();
        fs::write(fonte.join("OpenRGB Windows 64-bit").join(EXE), "nuovo").unwrap();
        let tar = Path::new(&std::env::var_os("SystemRoot").unwrap()).join(r"System32\tar.exe");
        assert!(Command::new(tar).args(["-a", "-cf", "x.zip", "OpenRGB Windows 64-bit"]).current_dir(&fonte).status().unwrap().success());
        fs::create_dir_all(c.join(VERSIONE)).unwrap();
        fs::write(c.join(VERSIONE).join("avanzo"), "").unwrap();
        estrai(&c, &fs::read(fonte.join("x.zip")).unwrap()).unwrap();
        assert_eq!(fs::read(c.join(VERSIONE).join(EXE)).unwrap(), b"nuovo");
        assert!(!c.join(VERSIONE).join("avanzo").exists() && !c.join("nuovo").exists());
        via(&c).unwrap();
    }

    /// Anche se StickPulse si blocca, OpenRGB non deve restare acceso da solo.
    #[test]
    fn chiuso_il_recinto_si_chiude_il_processo() {
        let mut figlio = Command::new("ping").args(["-n", "30", "127.0.0.1"]).creation_flags(SENZA_FINESTRA).spawn().unwrap();
        let recinto = Recinto::intorno(&figlio).unwrap();
        thread::sleep(Duration::from_millis(200));
        assert!(figlio.try_wait().unwrap().is_none());
        drop(recinto);
        let inizio = Instant::now();
        while figlio.try_wait().unwrap().is_none() {
            assert!(inizio.elapsed() < Duration::from_secs(5));
            thread::sleep(Duration::from_millis(20));
        }
    }
}
