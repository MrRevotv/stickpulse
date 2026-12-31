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
| Tastiere, mouse e altre periferiche RGB | un colore su tutta la periferica | serve [OpenRGB](#tastiera-e-mouse-con-openrgb), che decide quali modelli funzionano |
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
3. **Attiva Game Telemetry in Star Citizen**: Opzioni, Comms, FOIP, VR & Head Tracking. Poi entra in gioco.

La pagina **Dati** mostra in diretta quello che arriva dal gioco.

Per vedere subito i colori senza giocare apri il **simulatore** da **Impostazioni**: è una finestra con un pulsante per ogni
situazione e un combattimento automatico di mezzo minuto.

## Situazioni e colori

In **Colori** c'è l'elenco delle situazioni che cambiano le luci. Per ognuna scegli colore, lampeggio e, dove serve, la soglia:
per esempio scudi sotto una certa percentuale.

- **Se ne succedono più insieme vince quella più in alto.** L'ordine si cambia trascinando le righe.
- **Sistemi della nave**: alimentazione, motori, scudi, armi, radar, raffreddamento e luci esterne possono dare un colore da
  accesi o da spenti. Durano a lungo, quindi tienili in basso. In NAV gli scudi risultano spenti, perché li spegne il gioco.
- **Vibrazione** (solo Ursa Minor): per ogni situazione un colpo solo, oppure a impulsi finché dura. Di partenza è spenta.
- **Pannelli**: hanno le loro regole. In **Dispositivi** scegli, tasto per tasto, quali situazioni lo colorano e come.

**Pausa** lascia liberi tutti i dispositivi. Usala prima di aprire il configuratore VIRPIL.

Chiudendo la finestra con la X, StickPulse resta acceso tra le icone vicino all'orologio: un clic la riapre, tasto destro ed
**Esci** lo chiude davvero. Se preferisci che la X lo chiuda, spegni **Resta acceso quando chiudi la finestra** in **Impostazioni**.

In **Impostazioni** puoi far partire StickPulse con Windows, già nascosto vicino all'orologio, e decidere se deve aggiornarsi da solo. Le
versioni nuove si scaricano mentre lo usi e partono al riavvio successivo.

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

## Tastiera e mouse con OpenRGB

[OpenRGB](https://openrgb.org) è un programma gratuito che comanda le luci di molte marche. Se un modello non compare lì,
StickPulse non può colorarlo.

1. Installa OpenRGB, aprilo e controlla che veda tastiera e mouse. Chiudi gli altri programmi che ne comandano le luci.
2. Nella scheda **SDK Server** di OpenRGB premi **Start Server**. Deve restare aperto mentre giochi.
3. In StickPulse apri **Altre luci**, scheda **Tastiera e mouse**, e accendi **Usa tastiera e mouse**.

Tastiere, tastierini e mouse si usano da subito; il resto, come RAM o scheda video, solo se lo scegli. Quando non succede niente
mostrano il colore standard, se ne hai scelto uno in **Colori**, altrimenti tornano com'erano.

## Philips Hue

1. In **Altre luci**, scheda **Philips Hue**, accendi **Usa le luci Hue** e premi **Collega il bridge**.
2. Entro 30 secondi premi il pulsante rotondo sul bridge. Serve solo la prima volta.
3. Scegli le stanze o le zone da usare.

Le Hue mostrano un colore fisso, senza lampeggi, e cambiano al massimo una volta al secondo: il bridge non regge di più. Quando
non succede niente tornano com'erano.

## Se qualcosa non va

| Problema | Che cosa fare |
|---|---|
| Resta in attesa di Star Citizen | Controlla che Game Telemetry sia attiva nelle opzioni del gioco, poi entra in partita: nei menu le luci non cambiano. |
| Non trova la cartella del gioco | Indicala in **Impostazioni**. |
| Il joystick è collegato ma non cambia colore | In **Dispositivi** controlla che sia acceso e che le sue luci siano scelte. Con un VIRPIL rifai la ricerca dei LED. |
| Una situazione non cambia colore | In **Colori** controlla che ci sia e che non ce ne sia un'altra più in alto. |
| I colori cambiano da soli o il pannello non risponde | Chiudi gli altri programmi che lo comandano, per esempio SimAppPro o quelli dei pannelli Logitech. |
| Un VKB resta con l'ultimo colore | Scollegalo e ricollegalo: è l'unico modo per rimettere i colori del profilo. |
| Il MiBoxer non si collega | Chiudi Smart Life sul telefono. Se lo hai riassociato all'app, leggi di nuovo la chiave. |
| Tastiera o mouse non si colorano | Controlla che OpenRGB sia aperto con **SDK Server** acceso e che da lì i colori cambino. |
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
| | Le luci Philips Hue |

Quello che non è stato provato segue la documentazione elencata in [Crediti](#crediti-e-licenze): dovrebbe funzionare, ma se ne hai
uno il tuo riscontro è utile.

- Uscendo, la luce degli Ursa Minor resta all'intensità scelta in **Dispositivi**.
- Il Logitech Radio Panel non ha luci da comandare.
- La telemetria può cambiare con una patch del gioco.

## Che cosa fa con i dati

- Legge la telemetria ufficiale del gioco, solo da questo PC. Non manda mai comandi al gioco e non ne modifica i file.
- Legge la passphrase della telemetria dal profilo del gioco e la usa solo per collegarsi al gioco stesso.
- I dati di gioco non escono dal PC. Su Internet contatta solo GitHub, per gli aggiornamenti.
- All'ESP32, al MiBoxer o al bridge Hue, nella rete di casa, arrivano solo i colori. OpenRGB li riceve su questo PC.
- La chiave del bridge Hue sta in `%APPDATA%\StickPulse\hue.json` e si usa solo nella rete di casa.
- La chiave del MiBoxer sta in
  `%APPDATA%\StickPulse\miboxer.json`: per leggerla lo script contatta Tuya una volta, StickPulse mai.
- La password del Wi-Fi per l'ESP32 passa dal cavo USB e resta nella scheda: StickPulse non la salva.
- Le impostazioni stanno in `%APPDATA%\StickPulse\config.json`. Per cancellare tutto spegni **Avvia con Windows**, poi elimina
  quella cartella e l'exe.

## Per chi sviluppa

Serve Rust con gli strumenti C++ di Visual Studio.

| Comando | A che cosa serve |
|---|---|
| `cargo run` | avvia il programma |
| `cargo run -- --simulatore` | apre il simulatore |
| `cargo run -- --anteprima colori` | apre una pagina con dispositivi e dati finti, senza toccare USB, rete o registro (solo in debug) |
| `cargo test` | le prove |
| `cargo test -- --ignored --nocapture scheda_vera` | misura il ritardo di un ESP32 collegato |

L'anteprima salva le impostazioni come il programma vero: prima di aprirla punta `APPDATA` a una cartella di prova.

| File | Che cosa fa |
|---|---|
| `src/config.rs` | impostazioni e regole di partenza |
| `src/regole.rs` | dai dati del gioco alla regola da mostrare |
| `src/led.rs` | trova i dispositivi USB e manda i colori, con i pacchetti VIRPIL |
| `src/vkb.rs`, `src/ursa.rs`, `src/logitech.rs` | pacchetti per VKB, Ursa Minor e pannelli Logitech |
| `src/striscia.rs`, `src/miboxer.rs` | comandi alla strip LED, con ESP32 e con MiBoxer |
| `src/openrgb.rs`, `src/hue.rs` | tastiere e mouse attraverso OpenRGB, luci Philips Hue |
| `src/telemetria.rs` | collegamento al gioco, lettura della passphrase |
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
- Comandi per tastiere e mouse: [SDK di OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB/-/blob/master/Documentation/OpenRGBSDK.md).
- Comandi delle Hue: [API di Philips Hue](https://developers.meethue.com).
- Protocollo dei MiBoxer (Tuya): documentato da [TinyTuya](https://github.com/jasonacox/tinytuya).
- Caratteri [Barlow](https://github.com/jpt/barlow) ([OFL](assets/OFL-Barlow.txt)), icone [Phosphor](https://phosphoricons.com).
- Librerie Rust: vedi [LICENZE-TERZE-PARTI.txt](LICENZE-TERZE-PARTI.txt).

This project is unofficial and independent. It is neither endorsed nor supported by Roberts Space Industries or Cloud
Imperium Games. Non è collegato nemmeno a VIRPIL Controls, VKB, WINWING, Logitech, MiBoxer, OpenRGB o Philips Hue (Signify). I nomi citati sono marchi dei rispettivi proprietari.
