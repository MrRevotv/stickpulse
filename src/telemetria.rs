//! Si collega alla telemetria ufficiale di Star Citizen. Legge soltanto: non manda mai comandi al gioco.
use crate::{Condiviso, Gioco, config::SIMULATORE, regole::Motore, sc};
use sc::game_telemetry_service_client::GameTelemetryServiceClient as Client;
use std::{
    fs,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant, SystemTime},
};
use tokio::time::{sleep, timeout};
use tonic::{Code, Request, transport::{Channel, Endpoint}};

pub fn avvia(condiviso: Condiviso) {
    thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build();
        match rt {
            Ok(rt) => rt.block_on(async {
                let mut radice = None;
                loop {
                    let gioco = collega(&condiviso, &mut radice).await;
                    {
                        let mut s = condiviso.lock().unwrap();
                        s.frame = None;
                        s.motore = Motore::default();
                        s.gioco = gioco;
                    }
                    sleep(Duration::from_secs(3)).await;
                }
            }),
            Err(e) => condiviso.lock().unwrap().gioco = Gioco::Errore(e.to_string()),
        }
    });
}

/// Resta qui finché arrivano dati; poi dice perché si è fermata.
async fn collega(condiviso: &Condiviso, radice: &mut Option<PathBuf>) -> Gioco {
    let (indirizzo, scelta) = {
        let s = condiviso.lock().unwrap();
        (s.config.indirizzo.clone(), s.config.cartella_gioco.clone())
    };
    let Ok(punto) = Endpoint::from_shared(format!("http://{}", indirizzo.trim())) else {
        return Gioco::Errore(format!("Indirizzo non valido: {indirizzo}"));
    };
    let Ok(canale) = punto.connect_timeout(Duration::from_secs(2)).connect().await else {
        // Gioco spento: se è aperto il simulatore si usa quello, senza dargli la passphrase vera.
        let simulatore = Endpoint::from_shared(format!("http://{SIMULATORE}")).expect("indirizzo fisso");
        return match simulatore.connect_timeout(Duration::from_secs(1)).connect().await {
            Ok(canale) => ascolta(condiviso, canale, vec!["simulatore".into()], true).await,
            Err(_) => Gioco::Spento,
        };
    };

    // Quella scelta non si ricorda qui: se l'utente la cancella si torna a cercarla da soli.
    let cartella = if !scelta.trim().is_empty() {
        PathBuf::from(scelta.trim())
    } else {
        if radice.as_ref().is_none_or(|r| !r.is_dir()) {
            *radice = trova_gioco();
        }
        let Some(trovata) = radice.clone() else { return Gioco::SenzaCartella };
        trovata
    };
    let passphrase = passphrase(&cartella);
    if passphrase.is_empty() {
        return Gioco::SenzaPassphrase;
    }
    ascolta(condiviso, canale, passphrase, false).await
}

async fn ascolta(condiviso: &Condiviso, canale: Channel, passphrase: Vec<String>, simulato: bool) -> Gioco {
    for p in passphrase {
        let mut richiesta = Request::new(sc::TelemetryStreamRequest {});
        let Ok(valore) = format!("Bearer {p}").parse() else { continue };
        richiesta.metadata_mut().insert("authorization", valore);
        let mut client = Client::new(canale.clone());
        let mut flusso = match timeout(Duration::from_secs(5), client.telemetry_stream(richiesta)).await {
            Ok(Ok(r)) => r.into_inner(),
            Ok(Err(e)) if e.code() == Code::Unauthenticated => continue,
            Ok(Err(e)) => return Gioco::Errore(e.message().to_string()),
            Err(_) => return Gioco::Errore("Il gioco non risponde".into()),
        };
        loop {
            match timeout(Duration::from_secs(5), flusso.message()).await {
                Ok(Ok(Some(f))) => {
                    let mut s = condiviso.lock().unwrap();
                    s.motore.processa(&f, Instant::now());
                    s.frame = Some(f);
                    s.gioco = if simulato { Gioco::Simulatore } else { Gioco::Collegato };
                }
                Ok(Err(e)) if e.code() == Code::Unauthenticated => break,
                Ok(Ok(None) | Err(_)) => return Gioco::Spento,
                Err(_) => return Gioco::Errore("Il gioco ha smesso di mandare dati".into()),
            }
        }
    }
    Gioco::PassphraseSbagliata
}

fn trova_gioco() -> Option<PathBuf> {
    ('C'..='Z')
        .flat_map(|d| {
            ["Program Files\\Roberts Space Industries", "Roberts Space Industries", "Games", ""]
                .map(|c| PathBuf::from(format!("{d}:\\")).join(c).join("StarCitizen"))
        })
        .find(|p| p.is_dir())
}

fn dentro(p: &Path) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(p).into_iter().flatten().flatten().map(|v| v.path())
}

/// Le passphrase salvate dal gioco (LIVE, PTU…), dal profilo toccato per ultimo.
fn passphrase(radice: &Path) -> Vec<String> {
    let mut trovate: Vec<(SystemTime, String)> = dentro(radice)
        .flat_map(|versione| dentro(&versione.join("user").join("client")).collect::<Vec<_>>())
        .filter_map(|profilo| {
            let file = profilo.join("Profiles").join("default").join("attributes.xml");
            let quando = fs::metadata(&file).ok()?.modified().ok()?;
            let testo = String::from_utf8_lossy(&fs::read(&file).ok()?).into_owned();
            Some((quando, nel_profilo(&testo)?))
        })
        .collect();
    trovate.sort_by_key(|t| std::cmp::Reverse(t.0));
    let mut elenco: Vec<String> = vec![];
    for (_, p) in trovate {
        if !elenco.contains(&p) {
            elenco.push(p);
        }
    }
    elenco
}

fn nel_profilo(testo: &str) -> Option<String> {
    let dopo = testo.split_once("name=\"GameTelemetryPassphrase\"")?.1;
    let tag = dopo.split_once("/>").map_or(dopo, |t| t.0);
    let valore = tag.split_once("value=\"")?.1.split_once('"')?.0;
    let valore = valore
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&");
    let valore = valore.trim();
    (!valore.is_empty()).then(|| valore.to_string())
}

#[cfg(test)]
mod prove {
    use super::nel_profilo;

    #[test]
    fn legge_la_passphrase() {
        let x = r#"<A><Attr name="Altro" value="1"/><Attr name="GameTelemetryPassphrase" value="a&amp;b-c"/></A>"#;
        assert_eq!(nel_profilo(x).as_deref(), Some("a&b-c"));
        assert_eq!(nel_profilo(r#"<Attr name="GameTelemetryPassphrase" value=""/>"#), None);
        assert_eq!(nel_profilo("<A/>"), None);
    }
}
