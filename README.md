# StickPulse

Luci e vibrazione dei joystick in base a quello che succede in Star Citizen: scudi bassi, missile in arrivo,
viaggio quantum, morte e altre 26 situazioni. Il resto del tempo restano i tuoi colori.

| Joystick | Luci | Vibrazione |
|---|---|---|
| VIRPIL | LED a colori | no |
| WINWING (WINCTRL) Ursa Minor | bianca: cambia intensità e lampeggia | sì |

Fino alla versione 1.1.1 si chiamava Luci VIRPIL. Per passare a StickPulse scarica il file nuovo: le impostazioni vengono
copiate da sole.

![La finestra di StickPulse](assets/schermata.png)

Sviluppato da **MrRevo**. Gratuito.

## Installazione

1. Scarica `stickpulse.exe` dall'[ultima release](https://github.com/MrRevotv/stickpulse/releases/latest) e mettilo in una
   cartella tua (non in `Programmi`, dove non potrebbe aggiornarsi). Non c'è niente da installare.
2. In Star Citizen attiva **Game Telemetry**: Opzioni, Comms, FOIP, VR & Head Tracking.
3. Apri StickPulse e vai in **Joystick**. Con un VIRPIL premi **Cerca i miei LED**, con un Ursa Minor premi
   **Prova luce e vibrazione**.

L'exe non è firmato, quindi al primo avvio Windows può mostrare un avviso di SmartScreen.

## Come si usa

- **Colori**: per ogni situazione scegli colore, lampeggio e soglia. Se ne succedono più insieme vince quella più in alto:
  l'ordine si cambia trascinando le righe.
- **Vibrazione** (solo Ursa Minor): in **Colori**, per ogni situazione, un colpo solo oppure a impulsi finché dura. Di partenza
  è spenta.
- **Pausa**: lascia liberi i joystick. Usala prima di aprire il configuratore VIRPIL.
- **Simulatore** (in Impostazioni): fa succedere le cose senza giocare, per provare i colori.
- **Avvia con Windows** (in Impostazioni): parte ridotto a icona e aspetta il gioco.
- **Aggiornamenti**: le versioni nuove si scaricano da sole e partono al riavvio successivo. Si può disattivare.

## Che cosa fa con i dati

- Legge la telemetria ufficiale del gioco, solo da questo PC. Non manda mai comandi al gioco e non ne modifica i file.
- Legge la passphrase della telemetria dal profilo del gioco e la usa solo per collegarsi al gioco stesso.
- I dati di gioco non escono dal PC. In rete contatta solo GitHub, per gli aggiornamenti.
- Le impostazioni stanno in `%APPDATA%\StickPulse\config.json`. Per cancellare tutto spegni **Avvia con Windows**, poi elimina
  quella cartella e l'exe.

## Limiti

- Solo Windows. Provato con due basi VPC MongoosT-50CM3; altri dispositivi VIRPIL dovrebbero funzionare, ma non sono provati.
- Con gli Ursa Minor è stata provata la vibrazione. Uscendo la luce resta all'intensità scelta in **Joystick**; SimAppPro aperto insieme può cambiarla.
- I LED VIRPIL hanno 4 livelli per canale, cioè 64 colori.
- La telemetria può cambiare con una patch del gioco.

Problemi, domande e privacy: [apri una segnalazione](https://github.com/MrRevotv/stickpulse/issues).

## Per chi sviluppa

`cargo run` per avviarlo, `cargo run -- --simulatore` per il simulatore, `cargo test` per le prove. Serve Rust con gli
strumenti C++ di Visual Studio.

| File | Cosa fa |
|---|---|
| `src/config.rs` | impostazioni e regole di partenza |
| `src/regole.rs` | dai dati del gioco alla regola da mostrare |
| `src/led.rs`, `src/ursa.rs` | pacchetti USB verso i joystick VIRPIL e Ursa Minor |
| `src/telemetria.rs` | collegamento al gioco, lettura della passphrase |
| `src/avvio.rs` | avvio insieme a Windows |
| `src/aggiornamento.rs` | aggiornamento dalle release di GitHub |
| `src/finestra.rs`, `src/stile.rs` | interfaccia |
| `src/simulatore.rs` | finto Star Citizen con i pulsanti (porta 2943) |
| `proto/` | schema della telemetria (Star Citizen SDK 5.0.4) |

Per pubblicare una versione: aggiorna `version` in `Cargo.toml`, fai il commit e invia un tag uguale, per esempio `v1.2.0`.
GitHub Actions prova, compila e pubblica; i programmi già installati si aggiornano da soli.

## Crediti e licenze

- Schema della telemetria: [Star Citizen SDK](https://github.com/cig-oss/starcitizen-sdk), con la
  [sua licenza](proto/LICENSE-StarCitizen-SDK.txt) (solo uso non commerciale).
- Formato dei pacchetti LED: documentato da [Virpil-Communicator](https://github.com/charliefoxtwo/Virpil-Communicator).
- Comandi degli Ursa Minor: documentati da [winctrl-xplane-plugin](https://github.com/rswilem/winctrl-xplane-plugin),
  [ursa-minor-ffb](https://github.com/rtroncoso/ursa-minor-ffb) e [WinctrlConfig](https://github.com/f3nr1l/WinctrlConfig).
- Caratteri [Barlow](https://github.com/jpt/barlow) ([OFL](assets/OFL-Barlow.txt)), icone [Phosphor](https://phosphoricons.com).
- Librerie Rust: vedi [LICENZE-TERZE-PARTI.txt](LICENZE-TERZE-PARTI.txt).

This project is unofficial and independent. It is neither endorsed nor supported by Roberts Space Industries or Cloud
Imperium Games. Non è collegato nemmeno a VIRPIL Controls o WINWING. I nomi citati sono marchi dei rispettivi proprietari.
