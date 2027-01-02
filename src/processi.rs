//! I programmi aperti sul PC.
use windows_sys::Win32::{
    Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
    System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS},
};

/// Se c'è un programma aperto con questo nome, per esempio "OpenRGB.exe".
pub fn aperto(exe: &str) -> bool {
    unsafe {
        let foto = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if foto == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut p: PROCESSENTRY32W = std::mem::zeroed();
        p.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let (mut altro, mut trovato) = (Process32FirstW(foto, &mut p), false);
        while altro != 0 && !trovato {
            let lungo = p.szExeFile.iter().position(|c| *c == 0).unwrap_or(p.szExeFile.len());
            trovato = String::from_utf16_lossy(&p.szExeFile[..lungo]).eq_ignore_ascii_case(exe);
            altro = Process32NextW(foto, &mut p);
        }
        CloseHandle(foto);
        trovato
    }
}
