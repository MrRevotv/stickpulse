// La strip LED di StickPulse: riceve un colore via Wi-Fi (UDP) o USB (seriale) e lo mostra su tutta la strip.
// I conti (luminosità, corrente, ordine dei colori) li fa il PC. Il formato è descritto in src/striscia.rs.
#include <Arduino.h>
#include <ESPmDNS.h>
#include <Preferences.h>
#include <WiFi.h>

constexpr int PIN_LED = 18;
constexpr int PIN_SPIA = 2;  // il LED blu di molte schede: acceso quando il PC comanda
constexpr uint16_t PORTA = 21325;
constexpr char NOME[] = "stickpulse-led";
constexpr uint16_t MASSIMO = 600;
constexpr uint32_t SENZA_PC = 2000;  // ms senza comandi, poi si spegne

enum Tipo : uint8_t { LUCI = 1, RISPOSTA = 2, RETE = 3 };
enum Rete : uint8_t { NESSUNA, CERCA, COLLEGATA, PASSWORD, NON_TROVATA };

Preferences memoria;
WiFiUDP udp;
String ssid, password;
volatile uint8_t rete = NESSUNA;
bool inAscolto = false;
uint32_t ultimoTentativo = 0;

uint32_t ultimaSeq = 0, ultimoComando = 0, ultimaScrittura = 0;
bool comandato = false, daScrivere = true;
uint16_t quanti = 0;
uint16_t raggiunti = MASSIMO;  // fin dove spegnere: all'avvio non si sa quanto è lunga la strip
uint8_t colore[3] = {0, 0, 0};
rmt_data_t segnali[MASSIMO * 24];

// Ricompone i pacchetti: 'S' 'P' tipo lunghezza dati... somma
struct Lettore {
  uint8_t dati[128];
  uint8_t tipo, lungo, letti, somma, passo = 0;

  bool leggi(uint8_t b) {
    switch (passo) {
      case 0: passo = b == 'S'; return false;
      case 1: passo = b == 'P' ? 2 : b == 'S'; return false;
      case 2: tipo = somma = b; passo = 3; return false;
      case 3:
        lungo = b; somma += b; letti = 0;
        passo = b > sizeof dati ? 0 : b ? 4 : 5;
        return false;
      case 4:
        dati[letti++] = b; somma += b;
        if (letti == lungo) passo = 5;
        return false;
      default: passo = 0; return b == somma;
    }
  }
};

Lettore daUsb;

void scrivi() {
  const uint16_t n = max(quanti, raggiunti);
  rmt_data_t *s = segnali;
  for (uint16_t i = 0; i < n; i++)
    for (uint8_t c : colore)
      for (uint8_t m = 0x80; m; m >>= 1) {
        const bool uno = i < quanti && (c & m);
        // Un passo è 0,1 us: 1 = 0,8 + 0,45 e 0 = 0,4 + 0,85, come da WS2812B.
        s->level0 = 1; s->duration0 = uno ? 8 : 4;
        s->level1 = 0; s->duration1 = uno ? 5 : 9;
        s++;
      }
  rmtWrite(PIN_LED, segnali, n * 24, 100);
  delayMicroseconds(300);  // la pausa con cui i LED mostrano il colore nuovo
  raggiunti = quanti;
  daScrivere = false;
  ultimaScrittura = millis();
}

void collega() {
  ultimoTentativo = millis();
  if (ssid.isEmpty()) return;
  WiFi.disconnect();
  WiFi.begin(ssid.c_str(), password.isEmpty() ? nullptr : password.c_str());
}

uint8_t risposta(const uint8_t *seq, uint8_t *p) {
  const IPAddress ip = WiFi.localIP();
  uint8_t corpo[10];
  memcpy(corpo, seq, 4);
  corpo[4] = rete;
  corpo[5] = rete == COLLEGATA ? (uint8_t)(int8_t)WiFi.RSSI() : 0;
  for (int i = 0; i < 4; i++) corpo[6 + i] = ip[i];
  p[0] = 'S'; p[1] = 'P'; p[2] = RISPOSTA; p[3] = sizeof corpo;
  uint8_t somma = RISPOSTA + sizeof corpo;
  for (uint8_t i = 0; i < sizeof corpo; i++) somma += p[4 + i] = corpo[i];
  p[14] = somma;
  return 15;
}

// Vero se è un comando a cui rispondere.
bool luci(const Lettore &l) {
  if (l.tipo != LUCI || l.lungo != 9) return false;
  uint32_t seq;
  memcpy(&seq, l.dati, 4);
  const uint32_t ora = millis();
  // Lo stesso comando arriva da Wi-Fi e USB: uno più vecchio non deve tornare sopra a uno nuovo.
  // Dopo un secondo di silenzio si accetta tutto, perché il PC può essere ripartito da capo.
  if (comandato && ora - ultimoComando < 1000 && (int32_t)(seq - ultimaSeq) < 0) return true;
  ultimaSeq = seq;
  ultimoComando = ora;
  if (!comandato) digitalWrite(PIN_SPIA, HIGH);
  comandato = true;
  const uint16_t n = min<uint16_t>(l.dati[4] | l.dati[5] << 8, MASSIMO);
  if (n != quanti || memcmp(colore, l.dati + 6, 3)) {
    quanti = n;
    memcpy(colore, l.dati + 6, 3);
    daScrivere = true;
  }
  return true;
}

// Nome e password arrivano solo dal cavo USB.
void nuovaRete(const Lettore &l) {
  if (l.lungo < 2 || l.dati[0] == 0 || l.dati[0] > 32 || l.dati[0] >= l.lungo) return;
  const uint8_t n = l.dati[0];
  ssid = String((const char *)l.dati + 1, n);
  password = String((const char *)l.dati + 1 + n, l.lungo - 1 - n);
  memoria.putString("ssid", ssid);
  memoria.putString("password", password);
  rete = CERCA;
  collega();
}

void setup() {
  pinMode(PIN_SPIA, OUTPUT);
  Serial.begin(115200);
  rmtInit(PIN_LED, RMT_TX_MODE, RMT_MEM_NUM_BLOCKS_8, 10000000);
  rmtSetEOT(PIN_LED, 0);
  scrivi();

  memoria.begin("stickpulse");
  ssid = memoria.getString("ssid", "");
  password = memoria.getString("password", "");
  WiFi.persistent(false);
  WiFi.setAutoReconnect(false);
  WiFi.setHostname(NOME);
  WiFi.onEvent([](arduino_event_id_t e, arduino_event_info_t info) {
    if (e == ARDUINO_EVENT_WIFI_STA_GOT_IP) {
      rete = COLLEGATA;
    } else if (e == ARDUINO_EVENT_WIFI_STA_DISCONNECTED) {
      switch (info.wifi_sta_disconnected.reason) {
        case WIFI_REASON_ASSOC_LEAVE: break;  // l'abbiamo chiesto noi
        case WIFI_REASON_NO_AP_FOUND: rete = NON_TROVATA; break;
        case WIFI_REASON_AUTH_FAIL:
        case WIFI_REASON_4WAY_HANDSHAKE_TIMEOUT:
        case WIFI_REASON_HANDSHAKE_TIMEOUT: rete = PASSWORD; break;
        default: rete = CERCA;
      }
    }
  });
  WiFi.mode(WIFI_STA);
  WiFi.setSleep(false);  // col risparmio energetico i pacchetti aspettano anche 100 ms o più
  if (!ssid.isEmpty()) rete = CERCA;
  collega();
}

void loop() {
  uint8_t p[15];

  while (Serial.available()) {
    if (!daUsb.leggi(Serial.read())) continue;
    if (daUsb.tipo == RETE) nuovaRete(daUsb);
    else if (luci(daUsb)) Serial.write(p, risposta(daUsb.dati, p));
  }

  if (rete == COLLEGATA && !inAscolto) {
    inAscolto = udp.begin(PORTA);
    MDNS.end();
    MDNS.begin(NOME);
  } else if (rete != COLLEGATA) {
    if (inAscolto) udp.stop();
    inAscolto = false;
    if (millis() - ultimoTentativo > 10000) collega();
  }
  while (inAscolto && udp.parsePacket() > 0) {
    Lettore l;
    while (udp.available())
      if (l.leggi(udp.read()) && luci(l)) {
        udp.beginPacket(udp.remoteIP(), udp.remotePort());
        udp.write(p, risposta(l.dati, p));
        udp.endPacket();
        break;
      }
  }

  if (comandato && millis() - ultimoComando > SENZA_PC) {
    comandato = false;
    digitalWrite(PIN_SPIA, LOW);
    memset(colore, 0, 3);
    daScrivere = true;
  }
  // Ogni tanto si riscrive comunque: rimette a posto un disturbo o una strip accesa dopo la scheda.
  if (daScrivere || millis() - ultimaScrittura > 500) scrivi();
}
