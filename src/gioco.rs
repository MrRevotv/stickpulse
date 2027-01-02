//! Trova Star Citizen e, se l'utente vuole, accende la telemetria nello user.cfg delle versioni installate (LIVE, PTU…).
//!
//! Senza queste due righe il gioco non manda niente a nessuno. Se ci sono già, messe a mano o da un altro programma, non si
//! tocca nulla. Quello che c'è nel file resta com'è, byte per byte: si aggiungono in fondo le righe che mancano, sotto un
//! commento, così spegnendo si toglie solo quello che ha messo StickPulse. Il gioco legge il file solo quando si avvia.
use crate::{Condiviso, Gioco, processi};
use std::{
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;

pub const RIGHE: [&str; 2] = ["grpc.client.server.enabled", "server.game.telemetry.enabled"];
const EXE: &str = "StarCitizen.exe";
/// Solo ASCII: non si sa con che codifica è scritto il resto del file.
const SEGNO: &str = "; StickPulse: righe messe dal programma (si tolgono dalle sue impostazioni)";
const SEGNO_ERA: &str = "; StickPulse, prima era: ";
const COPIA: &str = "user.cfg.prima-di-stickpulse";
const BOM: &[u8] = b"\xef\xbb\xbf";
/// Ogni quanto si ricercano le versioni installate.
const RICERCA: Duration = Duration::from_secs(60);
/// Il gioco apre la telemetria solo dopo un po' che è partito: prima di così non vuol dire niente se è chiusa.
const CARICAMENTO: Duration = Duration::from_secs(90);

/// Com'è messa la telemetria negli user.cfg.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Telemetria {
    /// Le versioni installate: LIVE, PTU…
    pub versioni: Vec<String>,
    /// Quelle in cui è spenta.
    pub spente: Vec<String>,
    pub errore: Option<String>,
    /// Il gioco è aperto da un pezzo.
    pub aperto: bool,
    /// È stata accesa a gioco aperto: per farla partire va riaperto.
    pub da_riaprire: bool,
}

impl Telemetria {
    /// Se è spenta dove serve. Conta la LIVE: in una PTU che non si usa può restare spenta.
    pub fn spenta(&self) -> bool {
        !self.spente.is_empty() && (self.spente.len() == self.versioni.len() || self.spente.iter().any(|v| v.eq_ignore_ascii_case("LIVE")))
    }
}

/// Le versioni installate, ricordate tra una ricerca e l'altra.
#[derive(Default)]
pub struct Versioni {
    versioni: Vec<PathBuf>,
    cercate: Option<(String, Instant)>,
}

impl Versioni {
    /// Le cartelle delle versioni installate, cercandole di nuovo ogni tanto.
    pub fn guarda(&mut self, scelta: &str) -> &[PathBuf] {
        let valide = self.cercate.as_ref().is_some_and(|(s, t)| s == scelta && t.elapsed() < RICERCA) && self.versioni.iter().all(|v| v.is_dir());
        if !valide {
            self.versioni = if scelta.trim().is_empty() { trova() } else { versioni_in(Path::new(scelta.trim().trim_matches('"'))) };
            self.cercate = Some((scelta.into(), Instant::now()));
        }
        &self.versioni
    }
}

/// Un thread a parte, che va avanti anche mentre arrivano i dati del gioco o del simulatore.
pub fn avvia(condiviso: Condiviso) {
    thread::spawn(move || {
        let mut g = Guardiano::default();
        loop {
            g.controlla(&condiviso);
            thread::sleep(Duration::from_secs(1));
        }
    });
}

/// Quello che si ricorda tra un controllo e l'altro.
#[derive(Default)]
struct Guardiano {
    versioni: Versioni,
    aperto_da: Option<Instant>,
    da_riaprire: bool,
}

impl Guardiano {
    /// Guarda gli user.cfg e, se l'utente l'ha chiesto, li mette a posto.
    fn controlla(&mut self, condiviso: &Condiviso) {
        let (scelta, accendi, collegato) = {
            let s = condiviso.lock().unwrap();
            (s.config.cartella_gioco.clone(), s.config.accendi_telemetria, s.gioco == Gioco::Collegato)
        };
        let aperto = processi::aperto(EXE);
        self.aperto_da = if aperto { self.aperto_da.or_else(|| Some(Instant::now())) } else { None };
        let (mut t, cambiate) = sistema(self.versioni.guarda(&scelta), accendi);
        // Se i dati arrivano non c'è niente da riaprire.
        self.da_riaprire = aperto && accendi && !collegato && (self.da_riaprire || cambiate);
        t.da_riaprire = self.da_riaprire;
        t.aperto = self.aperto_da.is_some_and(|da| da.elapsed() > CARICAMENTO);
        condiviso.lock().unwrap().telemetria = t;
    }
}

/// Accende la telemetria dove manca, o toglie le righe di StickPulse. Dice anche se ha cambiato qualche file.
fn sistema(versioni: &[PathBuf], accendi: bool) -> (Telemetria, bool) {
    let (mut t, mut cambiate) = (Telemetria::default(), false);
    for v in versioni {
        let nome = v.file_name().unwrap_or_default().to_string_lossy().into_owned();
        match metti_a_posto(v, accendi) {
            Ok((accesa, cambiata)) => {
                cambiate |= cambiata;
                if !accesa {
                    t.spente.push(nome.clone());
                }
            }
            Err(e) => {
                let perche = match e.kind() {
                    io::ErrorKind::PermissionDenied => "Windows non lascia scrivere in quel file".into(),
                    _ => e.to_string(),
                };
                t.errore.get_or_insert(format!("{}: {perche}", v.join("user.cfg").display()));
                if !fs::read(v.join("user.cfg")).is_ok_and(|d| accesa(&d)) {
                    t.spente.push(nome.clone());
                }
            }
        }
        t.versioni.push(nome);
    }
    (t, cambiate)
}

/// Dice se alla fine la telemetria è accesa e se il file è cambiato.
fn metti_a_posto(versione: &Path, accendi: bool) -> io::Result<(bool, bool)> {
    let file = versione.join("user.cfg");
    // Se è un collegamento si scrive nel file vero.
    let file = fs::canonicalize(&file).unwrap_or(file);
    let (prima, esiste) = match fs::read(&file) {
        Ok(d) => (d, true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => (vec![], false),
        Err(e) => return Err(e),
    };
    if prima.contains(&0) {
        return if accendi { Err(io::Error::other("il file è in un formato che non riconosco")) } else { Ok((false, false)) };
    }
    let dopo = if accendi { con_telemetria(&prima) } else { senza_telemetria(&prima) };
    if dopo == prima {
        return Ok((accesa(&prima), false));
    }
    if esiste && fs::metadata(&file)?.permissions().readonly() {
        return Err(io::Error::other("il file è in sola lettura"));
    }
    let copia = file.with_file_name(COPIA);
    if !accendi && dopo.trim_ascii().is_empty() {
        // C'erano solo le nostre righe.
        fs::remove_file(&file)?;
    } else {
        if accendi && esiste {
            fs::write(&copia, &prima)?;
        }
        // Si scrive accanto e poi si sostituisce: il file non resta mai a metà.
        let nuovo = file.with_file_name("user.cfg.stickpulse-nuovo");
        let scritto = fs::write(&nuovo, &dopo).and_then(|()| fs::rename(&nuovo, &file));
        if scritto.is_err() {
            let _ = fs::remove_file(&nuovo);
        }
        scritto?;
    }
    // Tornato com'era, la copia non serve più.
    if !accendi && fs::read(&copia).is_ok_and(|c| c.trim_ascii_end() == dopo.trim_ascii_end()) {
        let _ = fs::remove_file(&copia);
    }
    Ok((accesa(&dopo), true))
}

/// Quale delle due righe è, e se è accesa. I commenti non contano.
fn voce(riga: &[u8]) -> Option<(usize, bool)> {
    let testo = String::from_utf8_lossy(riga);
    let (chiave, valore) = testo.split_once('=')?;
    let quale = RIGHE.iter().position(|r| chiave.trim().eq_ignore_ascii_case(r))?;
    let numero: String = valore.trim_start_matches([' ', '\t', '"']).chars().take_while(char::is_ascii_digit).collect();
    Some((quale, numero.parse::<u32>().is_ok_and(|n| n != 0)))
}

/// Il segno di inizio del file, se c'è, e le righe con il loro a capo.
fn spezza(dati: &[u8]) -> (&[u8], Vec<&[u8]>) {
    let (bom, corpo) = if dati.starts_with(BOM) { dati.split_at(BOM.len()) } else { (&[][..], dati) };
    (bom, corpo.split_inclusive(|b| *b == b'\n').collect())
}

/// La riga e il suo a capo.
fn a_capo(riga: &[u8]) -> (&[u8], &[u8]) {
    let fine = riga.iter().rposition(|b| !b"\r\n".contains(b)).map_or(0, |i| i + 1);
    riga.split_at(fine)
}

fn accesa(dati: &[u8]) -> bool {
    let voci: Vec<_> = spezza(dati).1.into_iter().filter_map(voce).collect();
    (0..RIGHE.len()).all(|i| voci.iter().any(|v| v.0 == i)) && voci.iter().all(|v| v.1)
}

fn con_telemetria(dati: &[u8]) -> Vec<u8> {
    let (bom, righe) = spezza(dati);
    let di_linux = dati.contains(&b'\n') && !dati.windows(2).any(|d| d == b"\r\n");
    let nuova_riga: &[u8] = if di_linux { b"\n" } else { b"\r\n" };
    let mut fuori = bom.to_vec();
    let mut viste = [false; RIGHE.len()];
    // Quante delle righe che seguono le ha messe StickPulse.
    let mut nostre = 0;
    for riga in righe {
        let Some((quale, accesa)) = voce(riga) else {
            nostre = if riga.starts_with(SEGNO.as_bytes()) { RIGHE.len() } else { riga.starts_with(SEGNO_ERA.as_bytes()) as usize };
            fuori.extend(riga);
            continue;
        };
        viste[quale] = true;
        let nostra = nostre > 0;
        nostre = nostre.saturating_sub(1);
        if accesa {
            fuori.extend(riga);
            continue;
        }
        let (testo, fine) = a_capo(riga);
        let fine = if fine.is_empty() { nuova_riga } else { fine };
        if !nostra {
            fuori.extend([SEGNO_ERA.as_bytes(), testo, fine].concat());
        }
        fuori.extend([RIGHE[quale].as_bytes(), b" = 1", fine].concat());
    }
    if viste.contains(&false) {
        if fuori.len() > bom.len() && !fuori.ends_with(b"\n") {
            fuori.extend(nuova_riga);
        }
        fuori.extend([SEGNO.as_bytes(), nuova_riga].concat());
        for (riga, _) in RIGHE.iter().zip(viste).filter(|(_, vista)| !vista) {
            fuori.extend([riga.as_bytes(), b" = 1", nuova_riga].concat());
        }
    }
    fuori
}

/// Senza quello che ci ha messo StickPulse: le righe degli altri restano.
fn senza_telemetria(dati: &[u8]) -> Vec<u8> {
    let (bom, righe) = spezza(dati);
    let mut fuori = bom.to_vec();
    let mut nostre = 0;
    for riga in righe {
        if nostre > 0 && voce(riga).is_some() {
            nostre -= 1;
        } else if let Some(era) = riga.strip_prefix(SEGNO_ERA.as_bytes()) {
            fuori.extend(era);
            nostre = 1;
        } else if riga.starts_with(SEGNO.as_bytes()) {
            nostre = RIGHE.len();
        } else {
            fuori.extend(riga);
            nostre = 0;
        }
    }
    fuori
}

/// Le versioni installate dentro una cartella: va bene StarCitizen, una sua versione o la cartella dei giochi del launcher.
fn versioni_in(cartella: &Path) -> Vec<PathBuf> {
    let versione = |p: &Path| p.join("Bin64").join(EXE).is_file();
    let madre = cartella.ancestors().take(2).find(|c| versione(c)).and_then(Path::parent);
    let radici = [madre.map(Path::to_path_buf), Some(cartella.to_path_buf()), Some(cartella.join("StarCitizen")), Some(cartella.join("Roberts Space Industries").join("StarCitizen"))];
    for radice in radici.into_iter().flatten() {
        let mut trovate: Vec<_> = fs::read_dir(radice).into_iter().flatten().flatten().map(|v| v.path()).filter(|p| versione(p)).collect();
        if !trovate.is_empty() {
            trovate.sort();
            return trovate;
        }
    }
    vec![]
}

/// Dove dice il launcher o, se non basta, nelle cartelle più comuni di tutti i dischi.
fn trova() -> Vec<PathBuf> {
    let registro = std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("rsilauncher").join("logs"));
    let testi = registro.and_then(|r| fs::read_dir(r).ok()).into_iter().flatten().flatten().map(|v| v.path());
    let testi = testi.filter(|p| p.extension().is_some_and(|e| e == "log")).filter_map(|p| fs::read(p).ok());
    let dal_launcher = unite(testi.flat_map(|t| nel_registro(&String::from_utf8_lossy(&t))));
    if dal_launcher.is_empty() { unite(comuni()) } else { dal_launcher }
}

fn unite(cartelle: impl Iterator<Item = PathBuf>) -> Vec<PathBuf> {
    let mut tutte: Vec<PathBuf> = vec![];
    for v in cartelle.flat_map(|c| versioni_in(&c)) {
        if !tutte.iter().any(|t| t.as_os_str().eq_ignore_ascii_case(&v)) {
            tutte.push(v);
        }
    }
    tutte
}

fn comuni() -> impl Iterator<Item = PathBuf> {
    const DISCO_FISSO: u32 = 3;
    let fisso = |d: &String| {
        let nome: Vec<u16> = d.encode_utf16().chain([0]).collect();
        // SAFETY: il nome finisce con uno zero.
        unsafe { GetDriveTypeW(nome.as_ptr()) == DISCO_FISSO }
    };
    let dischi = ('A'..='Z').map(|d| format!("{d}:\\")).filter(fisso);
    dischi.flat_map(|d| ["", "Program Files", "Program Files (x86)", "Games", "Giochi", "RSI", "Star Citizen"].map(|c| PathBuf::from(&d).join(c)))
}

/// Le cartelle StarCitizen nominate nel registro del launcher, senza doppioni. Lì le barre sono scritte doppie.
fn nel_registro(testo: &str) -> Vec<PathBuf> {
    const NOME: &str = "starcitizen";
    let mut trovate: Vec<String> = vec![];
    for riga in testo.lines() {
        // Le posizioni sono le stesse: cambiano solo le lettere ASCII.
        let minuscola = riga.to_ascii_lowercase();
        for (i, _) in minuscola.match_indices(NOME) {
            let fine = i + NOME.len();
            if riga[fine..].starts_with(|c: char| c.is_alphanumeric() || "._- ".contains(c)) && !riga[fine..].starts_with(" (") {
                continue;
            }
            let Some(disco) = riga[..i].rfind(":\\").filter(|d| *d > 0 && riga.as_bytes()[d - 1].is_ascii_alphabetic()) else { continue };
            if riga[disco + 1..i].contains(['"', '<', '>', '|', '*', '?', ':']) {
                continue;
            }
            let pezzi: Vec<_> = riga[disco - 1..fine].split('\\').filter(|p| !p.is_empty()).collect();
            let percorso = pezzi.join("\\");
            if !trovate.iter().any(|t| t.eq_ignore_ascii_case(&percorso)) {
                trovate.push(percorso);
            }
        }
    }
    trovate.into_iter().map(PathBuf::from).collect()
}

#[cfg(test)]
mod prove {
    use super::*;

    const DUE: &str = "grpc.client.server.enabled = 1\r\nserver.game.telemetry.enabled = 1\r\n";

    #[test]
    fn si_aggiunge_solo_quello_che_manca_e_si_torna_indietro() {
        assert_eq!(con_telemetria(b""), format!("{SEGNO}\r\n{DUE}").as_bytes());
        // Già accesa, a mano o da un altro programma: non si tocca.
        for gia in [DUE.to_string(), format!("; Un altro programma\r\n{DUE}"), "GRPC.Client.Server.Enabled=\"1\"\nserver.game.telemetry.enabled =1".into()] {
            assert!(accesa(gia.as_bytes()));
            assert_eq!(con_telemetria(gia.as_bytes()), gia.as_bytes());
            assert_eq!(senza_telemetria(gia.as_bytes()), gia.as_bytes());
        }
        for prima in [
            &b"g_language=italian_(italy)\r\ng_LanguageAudio=english"[..],
            b"r_VSync = 0\n",
            b"\xef\xbb\xbfcon = 1\r\n",
            b"\xef\xbb\xbf",
            b"; perch\xe9 no\r\n\r\n",
            b"grpc.client.server.enabled = 1\r\n",
            b"grpc.client.server.enabled = 0\r\nserver.game.telemetry.enabled = 0 ; spenta\r\naltro = 2\r\n",
            b"server.game.telemetry.enabled = 0",
            b"; grpc.client.server.enabled = 1\r\n-- server.game.telemetry.enabled = 1\r\n",
        ] {
            assert!(!accesa(prima), "{}", String::from_utf8_lossy(prima));
            let dopo = con_telemetria(prima);
            assert!(accesa(&dopo), "{}", String::from_utf8_lossy(&dopo));
            assert_eq!(con_telemetria(&dopo), dopo);
            assert_eq!(senza_telemetria(&dopo).trim_ascii_end(), prima.trim_ascii_end());
            assert_eq!(dopo.contains(&b'\r'), prima != b"r_VSync = 0\n");
        }
        // Quello che si aggiunge dopo resta, e una riga nostra spenta a mano si riaccende senza altri commenti.
        let mia = [&con_telemetria(b"a = 1\r\n")[..], b"b = 2\r\n"].concat();
        assert_eq!(senza_telemetria(&mia), b"a = 1\r\nb = 2\r\n");
        let spenta = String::from_utf8(mia.clone()).unwrap().replace("enabled = 1", "enabled = 0");
        assert_eq!(con_telemetria(spenta.as_bytes()), mia);
    }

    fn cartella(nome: &str, versioni: &[&str]) -> PathBuf {
        let base = std::env::temp_dir().join(format!("stickpulse-{nome}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        for v in versioni {
            let bin = base.join("RSI").join("StarCitizen").join(v).join("Bin64");
            fs::create_dir_all(&bin).unwrap();
            fs::write(bin.join(EXE), "").unwrap();
        }
        base
    }

    #[test]
    fn i_file_si_cambiano_solo_se_serve() {
        let base = cartella("cfg", &["EPTU", "LIVE", "PTU"]);
        let versioni = versioni_in(&base.join("RSI"));
        let file = |v: &str| base.join("RSI").join("StarCitizen").join(v).join("user.cfg");
        let traduzione = b"g_language=italian_(italy)\r\n";
        fs::write(file("LIVE"), traduzione).unwrap();
        fs::write(file("EPTU"), DUE).unwrap();

        // Finché l'utente non lo chiede si guarda e basta.
        let (t, cambiate) = sistema(&versioni, false);
        assert_eq!((&t.versioni[..], &t.spente[..]), (&["EPTU", "LIVE", "PTU"].map(String::from)[..], &["LIVE", "PTU"].map(String::from)[..]));
        assert!(t.spenta() && !cambiate && !file("PTU").exists());
        assert_eq!(fs::read(file("LIVE")).unwrap(), traduzione);

        let (t, cambiate) = sistema(&versioni, true);
        assert!(t.spente.is_empty() && !t.spenta() && t.errore.is_none() && cambiate);
        assert_eq!(fs::read(file("LIVE").with_file_name(COPIA)).unwrap(), traduzione);
        assert_eq!(fs::read(file("EPTU")).unwrap(), DUE.as_bytes());
        assert!(!file("EPTU").with_file_name(COPIA).exists());
        assert!(!sistema(&versioni, true).1);
        // Un'altra installazione (per esempio una traduzione) sostituisce il file: si rimette a posto.
        fs::write(file("LIVE"), traduzione).unwrap();
        assert!(sistema(&versioni, true).1);

        let (t, _) = sistema(&versioni, false);
        assert_eq!(t.spente, ["LIVE", "PTU"]);
        assert_eq!(fs::read(file("LIVE")).unwrap(), traduzione);
        assert!(!file("PTU").exists() && !file("LIVE").with_file_name(COPIA).exists());
        assert_eq!(fs::read(file("EPTU")).unwrap(), DUE.as_bytes());

        // Quello che non si può cambiare resta com'è e si dice.
        let mut permessi = fs::metadata(file("LIVE")).unwrap().permissions();
        permessi.set_readonly(true);
        fs::set_permissions(file("LIVE"), permessi.clone()).unwrap();
        let (t, _) = sistema(&versioni, true);
        assert!(t.errore.is_some_and(|e| e.contains("sola lettura")) && t.spente == ["LIVE"]);
        assert_eq!(fs::read(file("LIVE")).unwrap(), traduzione);
        #[allow(clippy::permissions_set_readonly_false)]
        permessi.set_readonly(false);
        fs::set_permissions(file("LIVE"), permessi).unwrap();
        fs::write(file("LIVE"), b"g\0_\0").unwrap();
        assert!(sistema(&versioni, true).0.errore.is_some());
        assert_eq!(fs::read(file("LIVE")).unwrap(), b"g\0_\0");
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn il_guardiano_segue_le_scelte_dell_utente() {
        let base = cartella("guardiano", &["LIVE"]);
        let file = base.join("RSI").join("StarCitizen").join("LIVE").join("user.cfg");
        let mut config = crate::config::Config::default();
        config.cartella_gioco = base.join("RSI").display().to_string();
        let condiviso = crate::Stato::nuovo(config);
        let mut g = Guardiano::default();
        let mut giro = |accendi| {
            condiviso.lock().unwrap().config.accendi_telemetria = accendi;
            g.controlla(&condiviso);
            condiviso.lock().unwrap().telemetria.clone()
        };
        assert!(giro(false).spenta() && !file.exists());
        assert!(!giro(true).spenta() && accesa(&fs::read(&file).unwrap()));
        fs::remove_file(&file).unwrap();
        assert!(!giro(true).spenta() && file.exists());
        assert!(giro(false).spenta() && !file.exists());
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn una_ptu_spenta_non_conta() {
        let t = |versioni: &[&str], spente: &[&str]| {
            let nomi = |n: &[&str]| n.iter().map(|n| n.to_string()).collect();
            Telemetria { versioni: nomi(versioni), spente: nomi(spente), ..Default::default() }.spenta()
        };
        assert!(t(&["LIVE"], &["LIVE"]) && t(&["LIVE", "PTU"], &["LIVE"]) && t(&["PTU"], &["PTU"]));
        assert!(!t(&["LIVE", "PTU"], &["PTU"]) && !t(&["LIVE"], &[]) && !t(&[], &[]));
    }

    #[test]
    fn il_gioco_si_trova_da_dove_capita() {
        let base = cartella("trova", &["LIVE", "PTU"]);
        let sc = base.join("RSI").join("StarCitizen");
        let attese = vec![sc.join("LIVE"), sc.join("PTU")];
        for scelta in [base.join("RSI"), sc.clone(), sc.join("LIVE"), sc.join("PTU").join("Bin64")] {
            assert_eq!(versioni_in(&scelta), attese, "{}", scelta.display());
        }
        assert!(versioni_in(&base).is_empty() && versioni_in(&base.join("niente")).is_empty());
        assert_eq!(unite([sc.clone(), sc.join("LIVE"), base.join("RSI")].into_iter()), attese);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn il_registro_del_launcher_dice_dove() {
        let testo = r#"{ "t":"Launching Star Citizen LIVE from (C:\\Program Files\\Roberts Space Industries\\StarCitizen\\LIVE)" }
            Installing at D:\\Giochi\\StarCitizen (statistics enabled)
            "libraryFolder": "C:\\Program Files\\roberts space industries\\STARCITIZEN",
            C:\\Users\\però\\AppData\\StarCitizen_Launcher.exe StarCitizen https://x/StarCitizen "E:\\a" "StarCitizen""#;
        let attese = [r"C:\Program Files\Roberts Space Industries\StarCitizen", r"D:\Giochi\StarCitizen"];
        assert_eq!(nel_registro(testo), attese.map(PathBuf::from));
        assert!(nel_registro("").is_empty());
    }

    /// Solo lettura: dice che cosa vede su questo PC.
    #[test]
    #[ignore = "guarda il gioco installato"]
    fn gioco_vero() {
        let versioni = trova();
        println!("{versioni:?}");
        for v in &versioni {
            println!("{}: accesa {}", v.display(), fs::read(v.join("user.cfg")).is_ok_and(|d| accesa(&d)));
        }
        println!("dal disco: {:?}, aperto: {}", unite(comuni()), processi::aperto(EXE));
    }
}
