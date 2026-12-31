//! Quando Windows si spegne chiude i programmi senza passare dalla fine di `main`.
//! Una finestra nascosta riceve l'avviso e lascia il tempo di spegnere la strip e di liberare i joystick.
use crate::{Condiviso, area, hue, led, miboxer, openrgb};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    ptr::{null, null_mut},
    sync::OnceLock,
    thread,
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Shell::{DefSubclassProc, SetWindowSubclass},
            WindowsAndMessaging::{
                AllowSetForegroundWindow, CreateWindowExW, DefWindowProcW, DispatchMessageW, FindWindowW, GetMessageW, GetWindowThreadProcessId,
                IsIconic, MSG, PostMessageW, RegisterClassW, SW_SHOWNOACTIVATE, ShowWindow, WM_APP, WM_CLOSE, WM_ENDSESSION, WNDCLASSW,
            },
        },
    },
    w,
};

static STATO: OnceLock<Condiviso> = OnceLock::new();
/// Windows aspetta al massimo cinque secondi.
const ATTESA: Duration = Duration::from_secs(4);
const NOME: *const u16 = w!("StickPulseArresto");
/// Lo manda una seconda copia del programma, prima di chiudersi.
const RIAPRI: u32 = WM_APP + 1;

unsafe extern "system" fn messaggi(finestra: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // Con w = 0 l'arresto è stato annullato.
    if m == WM_ENDSESSION && w != 0 {
        if let Some(c) = STATO.get() {
            if let Ok(mut s) = c.lock() {
                s.esci = true;
            }
            let inizio = Instant::now();
            while !(miboxer::finito() && led::finito() && openrgb::finito() && hue::finito()) && inizio.elapsed() < ATTESA {
                thread::sleep(Duration::from_millis(10));
            }
        }
        return 0;
    }
    if m == RIAPRI {
        area::riapri();
        return 0;
    }
    unsafe { DefWindowProcW(finestra, m, w, l) }
}

/// Fa riaprire la finestra della copia già accesa.
pub fn riapri_l_altra() {
    unsafe {
        let altra = FindWindowW(NOME, null());
        if altra.is_null() {
            return;
        }
        // Solo chi è appena stato aperto dall'utente può cedere il posto davanti.
        let mut processo = 0;
        GetWindowThreadProcessId(altra, &mut processo);
        AllowSetForegroundWindow(processo);
        PostMessageW(altra, RIAPRI, 0, 0);
    }
}

pub fn avvia(condiviso: Condiviso) {
    let _ = STATO.set(condiviso);
    thread::spawn(|| unsafe {
        let modulo = GetModuleHandleW(null());
        let classe = WNDCLASSW { lpfnWndProc: Some(messaggi), hInstance: modulo, lpszClassName: NOME, ..std::mem::zeroed() };
        RegisterClassW(&classe);
        // Una finestra vera, anche se mai mostrata: a quelle "solo messaggi" l'avviso non arriva.
        if CreateWindowExW(0, NOME, NOME, 0, 0, 0, 0, 0, null_mut(), null_mut(), modulo, null()).is_null() {
            return;
        }
        let mut m: MSG = std::mem::zeroed();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            DispatchMessageW(&m);
        }
    });
}

unsafe extern "system" fn chiusura(finestra: HWND, m: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    unsafe {
        if m == WM_CLOSE && IsIconic(finestra) != 0 {
            ShowWindow(finestra, SW_SHOWNOACTIVATE);
        }
        DefSubclassProc(finestra, m, w, l)
    }
}

/// Una finestra ridotta a icona non si ridisegna, e può restare aperta anche dopo aver ricevuto l'ordine di chiudersi.
/// Prima di chiuderla la si riapre, senza portarla davanti. Da chiamare dal thread della finestra.
pub fn chiudi_anche_ridotta(finestra: &impl HasWindowHandle) {
    if let Ok(h) = finestra.window_handle()
        && let RawWindowHandle::Win32(h) = h.as_raw()
    {
        unsafe { SetWindowSubclass(h.hwnd.get() as HWND, Some(chiusura), 1, 0) };
    }
}
