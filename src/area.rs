//! L'icona vicino all'orologio. Finché c'è, la X nasconde la finestra e il programma resta acceso.
//! Tutto gira sul thread della finestra, tranne `riapri`.
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    ptr::{null, null_mut},
    sync::{
        OnceLock,
        atomic::{AtomicBool, AtomicPtr, Ordering::Relaxed},
    },
};
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
        Graphics::Dwm::{DWMWA_CLOAK, DwmSetWindowAttribute},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Shell::{
                DefSubclassProc, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
                SetWindowSubclass, Shell_NotifyIconW,
            },
            WindowsAndMessaging::{
                AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, GetSystemMetrics, HICON, IMAGE_ICON, IsIconic, IsWindowVisible, LR_SHARED, LoadImageW,
                MF_STRING, PostMessageW, RegisterWindowMessageW, SM_CXSMICON, SM_CYSMICON, SW_HIDE, SW_MINIMIZE, SW_RESTORE, SW_SHOW,
                SetForegroundWindow, SetMenuDefaultItem, ShowWindow, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, WM_APP,
                WM_CLOSE, WM_CONTEXTMENU, WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP,
            },
        },
    },
    w,
};

/// Quello che succede sull'icona.
const ICONA: u32 = WM_APP + 1;
const RIAPRI: u32 = WM_APP + 2;
const APRI: usize = 1;
const ESCI: usize = 2;

static FINESTRA: AtomicPtr<std::ffi::c_void> = AtomicPtr::new(null_mut());
static ACCESA: AtomicBool = AtomicBool::new(false);
static SPIEGATA: AtomicBool = AtomicBool::new(false);
/// Scelto "Esci": la prossima chiusura è vera.
static USCITA: AtomicBool = AtomicBool::new(false);
/// Partito nascosto: eframe mostra la finestra dopo il primo disegno, e lì va nascosta.
static NASCOSTA: AtomicBool = AtomicBool::new(false);

fn dati(finestra: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: finestra, uID: 1, ..Default::default() }
}

fn scrivi(dove: &mut [u16], testo: &str) {
    let ultimo = dove.len() - 1;
    for (d, c) in dove[..ultimo].iter_mut().zip(testo.encode_utf16()) {
        *d = c;
    }
}

/// Mette l'icona, o la conferma se c'è già. Falso se la barra di Windows non risponde.
fn metti(finestra: HWND) -> bool {
    let mut d = dati(finestra);
    d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    d.uCallbackMessage = ICONA;
    scrivi(&mut d.szTip, "StickPulse");
    unsafe {
        // 1 è il numero che build.rs dà all'icona dell'exe.
        let (x, y) = (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON));
        d.hIcon = LoadImageW(GetModuleHandleW(null()), 1 as _, IMAGE_ICON, x, y, LR_SHARED) as HICON;
        Shell_NotifyIconW(NIM_MODIFY, &d) != 0 || Shell_NotifyIconW(NIM_ADD, &d) != 0
    }
}

/// La prima volta si dice dov'è finito il programma.
fn spiega(finestra: HWND) {
    if SPIEGATA.swap(true, Relaxed) {
        return;
    }
    let mut d = dati(finestra);
    d.uFlags = NIF_INFO;
    d.dwInfoFlags = NIIF_INFO;
    scrivi(&mut d.szInfoTitle, "StickPulse è acceso");
    scrivi(&mut d.szInfo, "Lo trovi tra le icone vicino all'orologio. Per chiuderlo: tasto destro, Esci. Puoi cambiarlo in Impostazioni.");
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &d) };
}

/// Una finestra velata per Windows è aperta, ma non si vede né sullo schermo né nella barra.
fn vela(finestra: HWND, si: bool) {
    let si = si as i32;
    unsafe { DwmSetWindowAttribute(finestra, DWMWA_CLOAK as u32, (&raw const si).cast(), size_of::<i32>() as u32) };
}

fn mostra(finestra: HWND) {
    if NASCOSTA.swap(false, Relaxed) {
        vela(finestra, false);
    }
    unsafe {
        ShowWindow(finestra, if IsIconic(finestra) != 0 { SW_RESTORE } else { SW_SHOW });
        SetForegroundWindow(finestra);
    }
}

fn menu(finestra: HWND) {
    unsafe {
        let m = CreatePopupMenu();
        AppendMenuW(m, MF_STRING, APRI, w!("Apri StickPulse"));
        AppendMenuW(m, MF_STRING, ESCI, w!("Esci"));
        SetMenuDefaultItem(m, APRI as u32, 0);
        let mut p = POINT::default();
        GetCursorPos(&mut p);
        // Senza questi due passi il menu resta aperto quando si preme altrove.
        SetForegroundWindow(finestra);
        let scelta = TrackPopupMenu(m, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, p.x, p.y, 0, finestra, null());
        PostMessageW(finestra, WM_NULL, 0, 0);
        DestroyMenu(m);
        match scelta as usize {
            APRI => mostra(finestra),
            ESCI => {
                USCITA.store(true, Relaxed);
                PostMessageW(finestra, WM_CLOSE, 0, 0);
            }
            _ => {}
        }
    }
}

/// Windows lo manda quando la barra riparte, e le icone vanno rimesse.
fn barra_nuova() -> u32 {
    static N: OnceLock<u32> = OnceLock::new();
    *N.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) })
}

unsafe extern "system" fn messaggi(finestra: HWND, m: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    match m {
        WM_CLOSE if ACCESA.load(Relaxed) && !USCITA.load(Relaxed) => {
            // Senza icona non si saprebbe come riaprirla: allora resta nella barra.
            let icona = metti(finestra);
            unsafe { ShowWindow(finestra, if icona { SW_HIDE } else { SW_MINIMIZE }) };
            if icona {
                spiega(finestra);
            }
            return 0;
        }
        ICONA => {
            match l as u32 {
                WM_LBUTTONUP => mostra(finestra),
                WM_RBUTTONUP | WM_CONTEXTMENU => menu(finestra),
                _ => {}
            }
            return 0;
        }
        RIAPRI => {
            mostra(finestra);
            return 0;
        }
        _ if m == barra_nuova() && ACCESA.load(Relaxed) => {
            metti(finestra);
        }
        _ => {}
    }
    unsafe { DefSubclassProc(finestra, m, w, l) }
}

/// Da chiamare una volta, dal thread della finestra e dopo `arresto::chiudi_anche_ridotta`.
pub fn segui(finestra: &impl HasWindowHandle, spiegata: bool) {
    if let Ok(h) = finestra.window_handle()
        && let RawWindowHandle::Win32(h) = h.as_raw()
    {
        let h = h.hwnd.get() as HWND;
        SPIEGATA.store(spiegata, Relaxed);
        FINESTRA.store(h, Relaxed);
        unsafe { SetWindowSubclass(h, Some(messaggi), 2, 0) };
    }
}

/// Mette o toglie l'icona, e con lei quello che fa la X.
pub fn accendi(si: bool) {
    let finestra = FINESTRA.load(Relaxed);
    if finestra.is_null() || ACCESA.swap(si, Relaxed) == si {
        return;
    }
    if si {
        metti(finestra);
    } else {
        unsafe { Shell_NotifyIconW(NIM_DELETE, &dati(finestra)) };
    }
}

/// Da chiamare prima che la finestra si veda: parte nascosta. Falso se l'icona non c'è, e allora non si nasconde.
pub fn parti_nascosta() -> bool {
    let finestra = FINESTRA.load(Relaxed);
    let si = !finestra.is_null() && ACCESA.load(Relaxed) && metti(finestra);
    if si {
        NASCOSTA.store(true, Relaxed);
        vela(finestra, true);
        spiega(finestra);
    }
    si
}

/// Da chiamare a ogni giro: finisce il lavoro di `parti_nascosta` appena eframe ha aperto la finestra.
pub fn nascondi_all_avvio() {
    let finestra = FINESTRA.load(Relaxed);
    if NASCOSTA.load(Relaxed) && unsafe { IsWindowVisible(finestra) } != 0 {
        unsafe { ShowWindow(finestra, SW_HIDE) };
        vela(finestra, false);
        NASCOSTA.store(false, Relaxed);
    }
}

/// Se il messaggio della prima volta è già stato mostrato.
pub fn spiegata() -> bool {
    SPIEGATA.load(Relaxed)
}

/// Riporta davanti la finestra, da qualsiasi thread.
pub fn riapri() {
    let finestra = FINESTRA.load(Relaxed);
    if !finestra.is_null() {
        unsafe { PostMessageW(finestra, RIAPRI, 0, 0) };
    }
}
