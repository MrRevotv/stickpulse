//! Aggiornamento automatico dalle release di GitHub.
//! La versione nuova si scarica e si mette al posto dell'exe senza interrompere niente: parte al prossimo avvio.
use crate::Condiviso;
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};
use ureq::{
    Agent,
    tls::{RootCerts, TlsConfig, TlsProvider},
};

pub const VERSIONE: &str = env!("CARGO_PKG_VERSION");
pub const AUTORE: &str = env!("CARGO_PKG_AUTHORS");
pub const PAGINA: &str = env!("CARGO_PKG_REPOSITORY");
const FILE: &str = "stickpulse.exe";
const OGNI: Duration = Duration::from_secs(6 * 3600);
/// All'accensione del PC spesso la rete non c'è ancora. Vale solo finché non si è scaricato niente:
/// un problema dopo si ripeterebbe uguale, riscaricando tutto ogni volta.
const DOPO_UN_ERRORE: Duration = Duration::from_secs(5 * 60);
const MASSIMO: u64 = 200 * 1024 * 1024;

#[derive(Clone, PartialEq, Debug)]
pub enum Fase {
    Fermo,
    Cerco,
    Aggiornato,
    /// Il progetto su GitHub non ha ancora nessuna release (o non è pubblico).
    NessunaRelease,
    Disponibile(String),
    Scarico(String),
    /// Già al suo posto: basta riavviare.
    Pronto(String),
    Errore(String),
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Allegato>,
}

#[derive(Deserialize)]
struct Allegato {
    name: String,
    browser_download_url: String,
    /// "sha256:…", calcolato da GitHub.
    digest: Option<String>,
}

/// Da dove si scarica. Nelle prove è un server finto.
struct Fonte {
    api: String,
    scarichi: String,
}

impl Fonte {
    fn github() -> Fonte {
        Fonte {
            api: PAGINA.replace("https://github.com/", "https://api.github.com/repos/") + "/releases/latest",
            // Tutto quello che è dell'autore: così il repository può cambiare nome.
            scarichi: PAGINA.rsplit_once('/').map_or(PAGINA, |p| p.0).to_string() + "/",
        }
    }
}

pub fn avvia(condiviso: Condiviso, exe: PathBuf) {
    thread::spawn(move || {
        // Un attimo di respiro all'avvio; intanto la copia vecchia, se c'era, ha finito di chiudersi.
        thread::sleep(Duration::from_secs(2));
        let _ = fs::remove_file(accanto(&exe, "vecchio"));

        let agente = agente(true);
        let fonte = Fonte::github();
        let mut prossima = Instant::now();
        loop {
            let (da_solo, chiesto) = {
                let mut s = condiviso.lock().unwrap();
                let pronto = matches!(s.aggiornamento, Fase::Pronto(_));
                (s.config.aggiorna_da_solo && !pronto, std::mem::take(&mut s.cerca_aggiornamento) && !pronto)
            };
            if chiesto || da_solo && Instant::now() >= prossima {
                prossima = Instant::now() + OGNI;
                let di = |f: Fase| condiviso.lock().unwrap().aggiornamento = f;
                // Un clic quando si sa già che c'è una versione nuova vuol dire "scaricala".
                let installa = da_solo || matches!(condiviso.lock().unwrap().aggiornamento, Fase::Disponibile(_));
                di(Fase::Cerco);
                let esito = giro(&agente, &fonte, VERSIONE, &exe, installa, &di);
                if esito.is_err() && condiviso.lock().unwrap().aggiornamento == Fase::Cerco {
                    prossima = Instant::now() + DOPO_UN_ERRORE;
                }
                di(esito.unwrap_or_else(Fase::Errore));
            }
            thread::sleep(Duration::from_millis(300));
        }
    });
}

pub fn agente(solo_https: bool) -> Agent {
    // Usa TLS e certificati di Windows.
    let tls = TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build();
    Agent::config_builder()
        .tls_config(tls)
        .https_only(solo_https)
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_global(Some(Duration::from_secs(300)))
        .build()
        .into()
}

pub fn scarica(agente: &Agent, url: &str, massimo: u64) -> Result<Vec<u8>, ureq::Error> {
    let mut r = agente.get(url).header("User-Agent", "stickpulse").call()?;
    r.body_mut().with_config().limit(massimo).read_to_vec()
}

/// In esadecimale minuscolo.
pub fn impronta(byte: &[u8]) -> String {
    byte.iter().map(|b| format!("{b:02x}")).collect()
}

fn giro(
    agente: &Agent,
    fonte: &Fonte,
    attuale: &str,
    exe: &Path,
    installa: bool,
    di: &dyn Fn(Fase),
) -> Result<Fase, String> {
    let dati = match scarica(agente, &fonte.api, 1024 * 1024) {
        Ok(d) => d,
        Err(ureq::Error::StatusCode(404)) => return Ok(Fase::NessunaRelease),
        Err(e) => return Err(format!("GitHub non raggiungibile: {e}")),
    };
    let release: Release = serde_json::from_slice(&dati).map_err(|e| format!("Risposta di GitHub non valida: {e}"))?;
    let testo = release.tag_name.trim_start_matches(['v', 'V']);
    let nuova = Version::parse(testo).map_err(|_| format!("Versione non valida: {}", release.tag_name))?;
    if nuova <= Version::parse(attuale).map_err(|e| e.to_string())? {
        return Ok(Fase::Aggiornato);
    }
    let nuova = nuova.to_string();
    if !installa {
        return Ok(Fase::Disponibile(nuova));
    }

    let file = release.assets.iter().find(|a| a.name == FILE);
    let file = file.ok_or(format!("La versione {nuova} non contiene {FILE}"))?;
    if !file.browser_download_url.starts_with(&fonte.scarichi) {
        return Err("Indirizzo del file inatteso, non lo scarico".into());
    }
    let atteso = file.digest.as_deref().and_then(|d| d.strip_prefix("sha256:"));
    let atteso = atteso.ok_or("GitHub non dà l'impronta del file, non lo installo")?;
    // Se nella cartella del programma non si può scrivere, meglio saperlo prima di scaricare.
    let prova = accanto(exe, "nuovo");
    let scritto = fs::write(&prova, "").and_then(|()| fs::remove_file(&prova));
    scritto.map_err(|e| format!("Non posso scrivere accanto al programma: {e}"))?;
    di(Fase::Scarico(nuova.clone()));
    let dati = scarica(agente, &file.browser_download_url, MASSIMO).map_err(|e| format!("Download non riuscito: {e}"))?;
    if !impronta(&Sha256::digest(&dati)).eq_ignore_ascii_case(atteso) || !dati.starts_with(b"MZ") {
        return Err("Il file scaricato è rovinato, non lo installo".into());
    }
    sostituisci(exe, &dati).map_err(|e| format!("Non riesco a sostituire il programma: {e}"))?;
    Ok(Fase::Pronto(nuova))
}

fn accanto(exe: &Path, coda: &str) -> PathBuf {
    let mut nome = exe.as_os_str().to_owned();
    nome.push(format!(".{coda}"));
    nome.into()
}

/// Windows non lascia sovrascrivere un exe aperto, ma lascia rinominarlo.
fn sostituisci(exe: &Path, dati: &[u8]) -> io::Result<()> {
    let (nuovo, vecchio) = (accanto(exe, "nuovo"), accanto(exe, "vecchio"));
    fs::write(&nuovo, dati)?;
    match fs::remove_file(&vecchio) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    fs::rename(exe, &vecchio)?;
    fs::rename(&nuovo, exe).inspect_err(|_| {
        let _ = fs::rename(&vecchio, exe);
    })
}

#[cfg(test)]
mod prove {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
    };

    /// Un GitHub finto con una release, e un exe finto da aggiornare.
    fn prova(tag: &str, impronta: Option<&str>, installa: bool) -> (Result<Fase, String>, Vec<u8>) {
        let nuovo = b"MZ versione nuova".to_vec();
        let ascolto = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", ascolto.local_addr().unwrap());
        let giusta: String = Sha256::digest(&nuovo).iter().map(|b| format!("{b:02x}")).collect();
        let json = serde_json::json!({ "tag_name": tag, "assets": [{
            "name": FILE,
            "browser_download_url": format!("{base}/scarica/{FILE}"),
            "digest": format!("sha256:{}", impronta.unwrap_or(&giusta)),
        }]});
        thread::spawn(move || {
            for c in ascolto.incoming() {
                let mut c = c.unwrap();
                let mut b = [0; 2048];
                let n = c.read(&mut b).unwrap();
                let corpo = match String::from_utf8_lossy(&b[..n]) {
                    r if r.starts_with("GET /api") => json.to_string().into_bytes(),
                    _ => nuovo.clone(),
                };
                write!(c, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", corpo.len()).unwrap();
                c.write_all(&corpo).unwrap();
            }
        });
        let nome = format!("stickpulse-prova-{}-{base}", std::process::id()).replace([':', '/'], "_");
        let cartella = std::env::temp_dir().join(nome);
        fs::create_dir_all(&cartella).unwrap();
        let exe = cartella.join(FILE);
        fs::write(&exe, "vecchia").unwrap();
        let fonte = Fonte { api: format!("{base}/api"), scarichi: format!("{base}/scarica/") };
        let esito = giro(&agente(false), &fonte, "1.0.0", &exe, installa, &|_| {});
        let dopo = fs::read(&exe).unwrap();
        fs::remove_dir_all(cartella).unwrap();
        (esito, dopo)
    }

    #[test]
    fn installa_la_versione_nuova() {
        let (esito, exe) = prova("v1.10.0", None, true);
        assert_eq!(esito, Ok(Fase::Pronto("1.10.0".into())));
        assert_eq!(exe, b"MZ versione nuova");
    }

    #[test]
    fn non_torna_indietro_e_non_installa_se_non_deve() {
        assert_eq!(prova("v1.0.0", None, true), (Ok(Fase::Aggiornato), b"vecchia".to_vec()));
        assert_eq!(prova("v0.9.0", None, true), (Ok(Fase::Aggiornato), b"vecchia".to_vec()));
        assert_eq!(prova("v2.0.0", None, false), (Ok(Fase::Disponibile("2.0.0".into())), b"vecchia".to_vec()));
    }

    #[test]
    fn un_file_rovinato_non_si_installa() {
        let (esito, exe) = prova("v1.1.0", Some("00ff"), true);
        assert!(esito.unwrap_err().contains("rovinato"));
        assert_eq!(exe, b"vecchia");
    }

    /// Dove non si può scrivere non si comincia nemmeno a scaricare.
    #[test]
    fn senza_permesso_non_scarica() {
        let ascolto = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", ascolto.local_addr().unwrap());
        let json = serde_json::json!({ "tag_name": "v2.0.0", "assets": [
            { "name": FILE, "browser_download_url": format!("{base}/x"), "digest": "sha256:00" }] });
        thread::spawn(move || {
            let (mut c, _) = ascolto.accept().unwrap();
            let _ = c.read(&mut [0; 2048]).unwrap();
            let corpo = json.to_string();
            write!(c, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{corpo}", corpo.len()).unwrap();
        });
        let fonte = Fonte { api: format!("{base}/api"), scarichi: base };
        let exe = std::env::temp_dir().join("stickpulse-cartella-che-non-c-e").join(FILE);
        let esito = giro(&agente(false), &fonte, "1.0.0", &exe, true, &|f| panic!("{f:?}"));
        assert!(esito.unwrap_err().contains("accanto al programma"));
    }

    #[test]
    fn gli_indirizzi_sono_quelli_di_github() {
        let f = Fonte::github();
        assert_eq!(f.api, "https://api.github.com/repos/MrRevotv/stickpulse/releases/latest");
        assert_eq!(f.scarichi, "https://github.com/MrRevotv/");
    }
}
