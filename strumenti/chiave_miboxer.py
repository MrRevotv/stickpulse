"""Legge da Smart Life la chiave locale del MiBoxer e la salva in %APPDATA%\\StickPulse\\miboxer.json."""
import json, os, sys, time
from pathlib import Path
import qrcode
from tuya_sharing import LoginControl, Manager

# L'identificativo pubblico di Home Assistant: è quello per cui Tuya ha previsto l'accesso con il QR.
CLIENTE, SCHEMA = "HA_3y9q4ak7g4ephrvke", "haauthorize"

codice = input("Codice utente di Smart Life: ").strip()
accesso = LoginControl()
r = accesso.qr_code(CLIENTE, SCHEMA, codice)
if not r.get("success"):
    sys.exit(f"Tuya rifiuta il codice: {r.get('msg')}")
gettone = r["result"]["qrcode"]
foto = Path(__file__).with_name("qr.png")
qrcode.make("tuyaSmart--qrLogin?token=" + gettone).save(foto)
os.startfile(foto)
print("Inquadra il QR con Smart Life (+ in alto, poi Scansiona) e conferma. Aspetto due minuti...")
try:
    for _ in range(60):
        time.sleep(2)
        ok, dati = accesso.login_result(gettone, CLIENTE, codice)
        if ok:
            break
    else:
        sys.exit("Tempo scaduto: rilancia lo script.")
finally:
    foto.unlink(missing_ok=True)

info = {k: dati.get(k) for k in ("t", "uid", "expire_time", "access_token", "refresh_token")}
m = Manager(CLIENTE, codice, dati["terminal_id"], dati["endpoint"], info)
m.update_device_cache()
elenco = list(m.device_map.values())
if not elenco:
    sys.exit("Nessun dispositivo in questo account.")
for i, d in enumerate(elenco, 1):
    print(f"  {i}. {d.name}  ({d.product_name})")
d = elenco[int(input("Numero del MiBoxer: ")) - 1]
file = Path(os.environ["APPDATA"]) / "StickPulse" / "miboxer.json"
file.parent.mkdir(exist_ok=True)
file.write_text(json.dumps({"id": d.id, "chiave": d.local_key, "categoria": d.category,
                            "funzioni": sorted(d.function), "dp": {str(k): v.get("status_code") for k, v in (d.local_strategy or {}).items()}},
                           indent=2, ensure_ascii=False), encoding="utf-8")
try:
    m.unload()  # chiude l'accesso: serviva solo per la chiave
except Exception as e:
    print("Accesso non chiuso:", e)
print("Fatto: chiave salvata in", file)
