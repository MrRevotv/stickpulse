# StickPulse

StickPulse colora le luci di joystick, pannelli, strip LED, tastiere, mouse e Philips Hue in base a quello che succede in Star Citizen: scudi bassi,
missile in arrivo, viaggio quantum, morte e altre 41 situazioni. Quando non succede niente tornano i tuoi colori.

![La finestra di StickPulse](assets/schermata.png)

È gratuito e per Windows. Sviluppato da **MrRevo**. Fino alla versione 1.1.1 si chiamava Luci VIRPIL: se lo usavi già,
scarica il file nuovo e le impostazioni vengono copiate da sole.

## Dispositivi

| Dispositivo | Che cosa fa | Da sapere |
|---|---|---|
| Joystick VIRPIL | LED a colori | 4 livelli per canale, cioè 64 colori |
| VIRPIL Control Panel | colore scelto tasto per tasto | parte spento |
| VKB della famiglia Gladiator | LED in cima all'impugnatura, accanto al cappello e sulla base | parte spento; quando non succede niente mostra un colore di riposo scelto da te; ai colori del profilo torna solo scollegandolo e ricollegandolo |
| WINWING (WINCTRL) Ursa Minor | una luce solo bianca, che cambia intensità e lampeggia; vibrazione | la luce non ha colori: è un limite del joystick |
| Logitech Flight Switch Panel | le tre luci del carrello: verde, rosso, giallo | parte spento |
| Logitech Flight Multi Panel | gli otto tasti, accesi o spenti | parte spento; mentre lo si usa le cifre dello schermo restano spente |
| Strip LED | un colore su tutta la strip | serve un controller [MiBoxer Wi-Fi](#strip-led-con-miboxer) o un [ESP32](#strip-led-con-esp32) |
| Tastiere, mouse, componenti del PC e altre periferiche RGB | un colore su tutta la periferica | con [OpenRGB](#tastiera-mouse-e-pc-con-openrgb), che StickPulse scarica da solo e che decide quali modelli funzionano |
| Luci Philips Hue | un colore fisso nelle stanze che scegli | serve il [bridge Hue](#philips-hue); niente lampeggi |

"Parte spento" vuol dire che StickPulse non lo tocca finché non lo accendi tu in **Dispositivi**. Così restano i colori messi
da te o da altri programmi. Che cosa è stato provato davvero è scritto in [Limiti](#limiti).

## Installazione

1. Scarica `stickpulse.exe` dall'[ultima release](https://github.com/MrRevotv/stickpulse/releases/latest).
2. Mettilo in una cartella tua, non in `Programmi`: lì non potrebbe aggiornarsi.
3. Aprilo. Non c'è niente da installare.

L'exe non è firmato, quindi al primo avvio Windows può mostrare un avviso di SmartScreen.

## Primo uso

La pagina **Inizio** ti accompagna in questi tre passi e poi mostra che cosa sta succedendo.

1. **Collega un dispositivo.** Joystick e pannelli vengono trovati da soli.
2. **Scegli le luci** in **Dispositivi**. Con un joystick VIRPIL la ricerca fa lampeggiare i LED uno alla volta e tu dici quali
   vedi. Pannelli e VKB vanno prima accesi.
3. **Accendi la telemetria del gioco.** Se è spenta premi **Accendila**: StickPulse aggiunge le due righe che servono al file
   `user.cfg`. Poi riapri Star Citizen, attiva **Game Telemetry** in Opzioni, Comms, FOIP, VR & Head Tracking ed entra in gioco.
   Non servono altri programmi.

La pagina **Dati** mostra in diretta quello che arriva dal gioco.

Per vedere subito i colori senza giocare apri il **simulatore** da **Impostazioni**: è una finestra con un pulsante per ogni
situazione e un combattimento automatico di mezzo minuto.

## Situazioni e colori

In **Colori** c'è l'elenco delle situazioni che cambiano le luci. Per ognuna scegli colore, lampeggio e, dove serve, la soglia:
per esempio scudi sotto una certa percentuale.

- **Se ne succedono più insieme vince quella più in alto.** L'ordine si cambia trascinando le righe.
- **Lampeggio a più colori**: di partenza i colori che si alternano sono due. Con **Aggiungi un colore** possono diventare fino a
  sei, e si vedono uno dopo l'altro.
- **Sistemi della nave**: alimentazione, motori, scudi, armi, radar, raffreddamento e luci esterne possono dare un colore da
  accesi o da spenti. Durano a lungo, quindi tienili in basso. In NAV gli scudi risultano spenti, perché li spegne il gioco.
- **Vibrazione** (solo Ursa Minor): per ogni situazione un colpo solo, oppure a impulsi finché dura. Di partenza è spenta.
- **Pannelli**: hanno le loro regole. In **Dispositivi** scegli, tasto per tasto, quali situazioni lo colorano e come.

**Pausa** lascia liberi tutti i dispositivi. Usala prima di aprire il configuratore VIRPIL.

Chiudendo la finestra con la X, StickPulse resta acceso tra le icone vicino all'orologio: un clic la riapre, tasto destro ed
**Esci** lo chiude davvero. Se preferisci che la X lo chiuda, spegni **Resta acceso quando chiudi la finestra** in **Impostazioni**.

In **Impostazioni** puoi far partire StickPulse con Windows, già nascosto vicino all'orologio, e decidere se deve aggiornarsi da solo. Le
versioni nuove si scaricano mentre lo usi e partono al riavvio successivo.

## Il colore della tua nave

Nella pagina **Navi** accendi **Usa il colore della nave**: quando ti siedi in una nave o in un veicolo terrestre le luci che scegli prendono il colore della
casa che l'ha costruita, e quando ti alzi tornano com'erano. Le situazioni di **Colori** vengono prima.

Ogni casa ha già un colore e puoi cambiarlo. Quelli di partenza si basano sugli schermi di bordo di ogni casa, raccolti dal progetto
[StarMFD](https://github.com/pand0r/StarMFD), resi più vivi per i LED; per Vanduul e Grey's Market li abbiamo scelti noi. Gli Ursa
Minor non ci sono, perché la loro luce è solo bianca, e i pannelli nemmeno.

## Strip LED con MiBoxer

Per strip analogiche, cioè non indirizzabili. Provato con il WL5.

1. Associa il controller all'app **Smart Life** e tienilo nella stessa rete del PC.
2. Leggi la sua chiave, una volta sola. Serve Python: `pip install tuya-device-sharing-sdk "qrcode[pil]"`, poi
   `python strumenti/chiave_miboxer.py`. Se riassoci il controller all'app la chiave cambia e va letta di nuovo.
3. In **Altre luci**, scheda **Strip LED**, accendi **Usa la strip** e scegli **MiBoxer Wi-Fi**. L'indirizzo lo trova da solo.

Chiudendo StickPulse o spegnendo il PC la strip si spegne; se preferisci può tornare com'era. Se il PC si blocca si spegne da
sola entro due minuti.

## Strip LED con ESP32

Per strip WS2812B e simili a 5 V. Tutta la strip mostra il colore della situazione in corso.

1. Collega i pezzi come nello [schema elettrico](firmware/schema.svg).
2. Con [PlatformIO](https://platformio.org) carica il programma sulla scheda: `pio run -t upload` nella cartella `firmware`.
3. Lascia il cavo USB collegato, apri **Altre luci**, scheda **Strip LED**, e accendi **Usa la strip**.
4. Scrivi nome e password del Wi-Fi e premi **Manda alla scheda**. L'ESP32 vede solo le reti a 2,4 GHz.
5. Dopo una decina di secondi la pagina dice quanto ritarda il Wi-Fi e se puoi staccare il cavo.

Imposta quanti LED hai e la corrente massima dell'alimentatore: la luminosità si abbassa da sola per non superarla. Quando
StickPulse si chiude la strip si spegne entro due secondi.

## I tuoi colori, a parte dal gioco

Di partenza tutte le luci reagiscono allo stesso modo. Per cambiarle apri **Colori**, scheda **Luci**: c'è una riga per ogni luce in
uso, con due interruttori.

- **Segue il gioco**: da spento la luce resta sempre come quando non succede niente.
- **Lampeggia**: da spento la luce cambia colore ma resta fissa. Così, per esempio, con un missile in arrivo lampeggiano i joystick
  mentre scheda madre e scheda video cambiano solo colore: basta premere **Solo i joystick**.

Gli stessi interruttori sono nella pagina di ogni luce. **Rimetti tutte uguali** torna al punto di partenza.

Per una sola situazione apri la situazione e premi **Colori diversi per luce**: ogni luce può fare come le altre, avere un colore suo
o non reagire.

I pannelli non ci sono, perché si regolano tasto per tasto. Le Philips Hue non lampeggiano mai.

Ogni dispositivo può anche avere colori scelti da te, che si vedono quando non succede niente, anche a gioco chiuso. Se non segue il
gioco si vedono sempre.

| Dispositivo | Dove | Che cosa si sceglie |
|---|---|---|
| VIRPIL e VKB | **Dispositivi** | un colore per ogni LED usato, diverso per ogni joystick |
| Pannelli | **Dispositivi** | un colore per ogni tasto |
| Ursa Minor | **Dispositivi** | l'intensità: la luce è solo bianca |
| Tastiera, mouse e PC | **Altre luci** | ogni LED, dipingendo la griglia, con qualunque colore, e la luminosità di ogni periferica, che vale anche per i colori del gioco |
| Strip LED, Philips Hue | **Altre luci** | un colore per tutta la strip o per tutte le stanze scelte |

Valgono finché StickPulse è aperto: uscendo, ogni dispositivo torna com'è scritto nella sua sezione.

## Tastiera, mouse e PC con OpenRGB

[OpenRGB](https://openrgb.org) è un programma gratuito che comanda le luci di molte marche: tastiere, mouse, schede madri, schede
video, ventole, monitor. Se un modello non compare lì, StickPulse non può colorarlo.

1. Chiudi i programmi dei produttori che comandano le stesse luci, per esempio iCUE, Synapse o G HUB.
2. In **Altre luci**, scheda **Tastiera, mouse e PC**, accendi **Usa tastiera, mouse e PC** e premi **Scarica e usa**. Sono 22 MB,
   si scaricano una volta sola.
3. Dopo qualche secondo compare quello che è stato trovato. Tastiere, tastierini e mouse si usano da subito; il resto solo se lo scegli.
4. Per ventole e strip attaccate a una scheda madre o a una centralina indica quanti LED ci sono: il connettore non lo sa.

StickPulse avvia OpenRGB senza finestre né icone e lo chiude quando esce. Se ne hai già uno aperto con **SDK Server** acceso usa
quello, e non lo chiude.

Quando non succede niente le luci mostrano i colori scelti da te o quello di **Colori**, alla voce **Tutto il resto del tempo**; altrimenti tornano com'erano.
Alcune centraline, come il Corsair Commander Pro, non dicono che cosa mostravano prima: quelle si spengono.

Le tastiere senza fili possono aver bisogno del cavo. La RAM e alcune schede madri richiedono il driver
[PawnIO](https://pawnio.eu) e un OpenRGB aperto da te come amministratore.

## Philips Hue

1. In **Altre luci**, scheda **Philips Hue**, accendi **Usa le luci Hue** e premi **Collega il bridge**.
2. Entro 30 secondi premi il pulsante rotondo sul bridge. Serve solo la prima volta.
3. Scegli le stanze o le zone da usare.

Le Hue mostrano un colore fisso, senza lampeggi, e cambiano al massimo una volta al secondo: il bridge non regge di più. Quando
non succede niente tornano com'erano, o prendono il colore scelto da te.

## Se qualcosa non va

| Problema | Che cosa fare |
|---|---|
| Resta in attesa di Star Citizen | In **Impostazioni** accendi **Tieni accesa la telemetria del gioco**, poi chiudi e riapri Star Citizen. Controlla che Game Telemetry sia attiva nelle opzioni del gioco ed entra in partita: nei menu le luci non cambiano. |
| Non riesce a cambiare `user.cfg` | Aggiungi a mano `grpc.client.server.enabled = 1` e `server.game.telemetry.enabled = 1`, una per riga, al file `user.cfg` nella cartella della versione che usi, per esempio `StarCitizen\LIVE`. |
| Non trova la cartella del gioco | Indicala in **Impostazioni**. |
| Il joystick è collegato ma non cambia colore | In **Dispositivi** controlla che sia acceso e che le sue luci siano scelte. Con un VIRPIL rifai la ricerca dei LED. |
| Una situazione non cambia colore | In **Colori** controlla che ci sia e che non ce ne sia un'altra più in alto. |
| Una luce resta ferma mentre le altre reagiscono | In **Colori**, scheda **Luci**, controlla i suoi interruttori e se ha eccezioni. |
| I colori cambiano da soli o il pannello non risponde | Chiudi gli altri programmi che lo comandano, per esempio SimAppPro o quelli dei pannelli Logitech. |
| Un VKB resta con l'ultimo colore | Scollegalo e ricollegalo: è l'unico modo per rimettere i colori del profilo. |
| Il MiBoxer non si collega | Chiudi Smart Life sul telefono. Se lo hai riassociato all'app, leggi di nuovo la chiave. |
| Tastiera, mouse o PC non si colorano | In **Altre luci** controlla che siano scelti e che i connettori non abbiano 0 LED. Una tastiera senza fili prova a collegarla con il cavo. |
| Il bridge Hue non si trova | Deve essere nella stessa rete del PC. |
| La strip mostra un colore per un altro | Con l'ESP32 cambia l'ordine dei colori in **Altre luci**, scheda **Strip LED**. Con il MiBoxer scambia i fili sui morsetti, a corrente staccata. |

Se non basta [apri una segnalazione](https://github.com/MrRevotv/stickpulse/issues), indicando il modello del dispositivo.

## Limiti

| Provato su dispositivi veri | Non ancora provato |
|---|---|
| Due basi VIRPIL VPC MongoosT-50CM3 | VIRPIL Control Panel e altri dispositivi VIRPIL |
| La vibrazione degli Ursa Minor | I VKB |
| Il controller MiBoxer WL5 | I pannelli Logitech |
| Una scheda ESP32 | Tastiere e mouse con OpenRGB |
| Con OpenRGB: scheda madre MSI X670E, scheda video Sapphire RX 7900 XTX, Corsair Commander Pro | Le luci Philips Hue |

Quello che non è stato provato segue la documentazione elencata in [Crediti](#crediti-e-licenze): dovrebbe funzionare, ma se ne hai
uno il tuo riscontro è utile.

- OpenRGB dice di aver mostrato un colore anche quando la periferica è rimasta spenta: vale quello che vedi.
- Uscendo, la luce degli Ursa Minor resta all'intensità scelta in **Dispositivi**.
- Il Logitech Radio Panel non ha luci da comandare.
- La telemetria può cambiare con una patch del gioco.

## Che cosa fa con i dati

- Legge la telemetria ufficiale del gioco, solo da questo PC. Non manda mai comandi al gioco.
- L'unico file del gioco che può cambiare è `user.cfg`, e solo se premi **Accendila** o lo scegli in **Impostazioni**: aggiunge le
  righe della telemetria che mancano, lascia com'è tutto il resto e tiene una copia in `user.cfg.prima-di-stickpulse`. Spegnendo
  l'opzione le toglie.
- Legge la passphrase della telemetria dal profilo del gioco e la usa solo per collegarsi al gioco stesso.
- I dati di gioco non escono dal PC. Su Internet contatta solo GitHub, per gli aggiornamenti, e Codeberg, se chiedi di scaricare OpenRGB.
- All'ESP32, al MiBoxer o al bridge Hue, nella rete di casa, arrivano solo i colori. OpenRGB li riceve su questo PC.
- La chiave del bridge Hue sta in `%APPDATA%\StickPulse\hue.json` e si usa solo nella rete di casa.
- La chiave del MiBoxer sta in
  `%APPDATA%\StickPulse\miboxer.json`: per leggerla lo script contatta Tuya una volta, StickPulse mai.
- La password del Wi-Fi per l'ESP32 passa dal cavo USB e resta nella scheda: StickPulse non la salva.
- OpenRGB sta in `%APPDATA%\StickPulse\openrgb`.
- Le impostazioni stanno in `%APPDATA%\StickPulse\config.json`. Per cancellare tutto spegni **Avvia con Windows** e
  **Tieni accesa la telemetria del gioco**, poi elimina quella cartella e l'exe.

## Per chi sviluppa

Serve Rust con gli strumenti C++ di Visual Studio.

| Comando | A che cosa serve |
|---|---|
| `cargo run` | avvia il programma |
| `cargo run -- --simulatore` | apre il simulatore |
| `cargo run -- --anteprima colori` | apre una pagina con dispositivi e dati finti, senza toccare USB, rete o registro (solo in debug) |
| `cargo test` | le prove |
| `cargo test -- --ignored --nocapture scheda_vera` | misura il ritardo di un ESP32 collegato |
| `cargo test -- --ignored --nocapture openrgb_vero` | scarica OpenRGB nella cartella `STICKPULSE_PROVA` e colora per qualche secondo tutto quello che trova |

L'anteprima salva le impostazioni come il programma vero: prima di aprirla punta `APPDATA` a una cartella di prova.

| File | Che cosa fa |
|---|---|
| `src/config.rs` | impostazioni e regole di partenza |
| `src/regole.rs` | dai dati del gioco alla regola da mostrare |
| `src/reazioni.rs` | come reagisce ogni luce: se segue il gioco, se lampeggia, le eccezioni |
| `src/led.rs` | trova i dispositivi USB e manda i colori, con i pacchetti VIRPIL |
| `src/vkb.rs`, `src/ursa.rs`, `src/logitech.rs` | pacchetti per VKB, Ursa Minor e pannelli Logitech |
| `src/striscia.rs`, `src/miboxer.rs` | comandi alla strip LED, con ESP32 e con MiBoxer |
| `src/openrgb.rs`, `src/hue.rs` | periferiche attraverso OpenRGB, luci Philips Hue |
| `src/openrgb/programma.rs` | scarica OpenRGB, lo accende di nascosto e lo chiude |
| `src/telemetria.rs` | collegamento al gioco, lettura della passphrase |
| `src/gioco.rs` | trova il gioco e accende la telemetria nello `user.cfg` |
| `src/arresto.rs`, `src/avvio.rs` | spegnimento e avvio insieme a Windows |
| `src/area.rs` | l'icona vicino all'orologio e che cosa fa la X |
| `src/aggiornamento.rs` | aggiornamento dalle release di GitHub |
| `src/finestra.rs`, `src/finestra/` | la finestra e le sue pagine |
| `src/stile.rs`, `src/disegni.rs` | colori, caratteri e pezzi comuni; illustrazioni dei dispositivi |
| `src/simulatore.rs` | finto Star Citizen con i pulsanti (porta 2943) |
| `src/anteprima.rs` | la finestra con dati finti, per lavorare all'interfaccia |
| `proto/` | schema della telemetria (Star Citizen SDK 5.0.4) |
| `firmware/` | programma per l'ESP32 e schema elettrico |
| `strumenti/` | legge la chiave di un MiBoxer |

Per pubblicare una versione aggiorna `version` in `Cargo.toml`, fai il commit e invia un tag uguale, per esempio `v1.2.0`.
GitHub Actions prova, compila e pubblica; i programmi già installati si aggiornano da soli.

## Crediti e licenze

- Schema della telemetria: [Star Citizen SDK](https://github.com/cig-oss/starcitizen-sdk), con la
  [sua licenza](proto/LICENSE-StarCitizen-SDK.txt) (solo uso non commerciale).
- Formato dei pacchetti LED: documentato da [Virpil-Communicator](https://github.com/charliefoxtwo/Virpil-Communicator).
- Comandi degli Ursa Minor: documentati da [winctrl-xplane-plugin](https://github.com/rswilem/winctrl-xplane-plugin),
  [ursa-minor-ffb](https://github.com/rtroncoso/ursa-minor-ffb) e [WinctrlConfig](https://github.com/f3nr1l/WinctrlConfig).
- Comandi dei VKB: documentati da [pyvkb](https://github.com/ventorvar/pyvkb),
  [JoystickGobloon](https://github.com/h0useRus/JoystickGobloon) e
  [MobiFlight](https://github.com/MobiFlight/MobiFlight-Connector).
- [OpenRGB](https://openrgb.org) (GPL 2) è un programma separato: si scarica dal suo sito ufficiale e non fa parte di StickPulse.
- Comandi per tastiere e mouse: [SDK di OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB/-/blob/master/Documentation/OpenRGBSDK.md).
- Comandi delle Hue: [API di Philips Hue](https://developers.meethue.com).
- Protocollo dei MiBoxer (Tuya): documentato da [TinyTuya](https://github.com/jasonacox/tinytuya).
- Caratteri [Barlow](https://github.com/jpt/barlow) ([OFL](assets/OFL-Barlow.txt)), icone [Phosphor](https://phosphoricons.com).
- Librerie Rust: vedi [LICENZE-TERZE-PARTI.txt](LICENZE-TERZE-PARTI.txt).

This project is unofficial and independent. It is neither endorsed nor supported by Roberts Space Industries or Cloud
Imperium Games. Non è collegato nemmeno a VIRPIL Controls, VKB, WINWING, Logitech, MiBoxer, OpenRGB o Philips Hue (Signify). I nomi citati sono marchi dei rispettivi proprietari.
