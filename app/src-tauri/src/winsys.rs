//! Fonctions Windows : session verrouillée, fenêtre active, saisie clavier.
//! Sur les autres systèmes, ces fonctions ne font rien.

#[cfg(windows)]
mod imp {
    use windows_sys::Win32::System::StationsAndDesktops::{CloseDesktop, OpenInputDesktop, DESKTOP_SWITCHDESKTOP};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, VK_CONTROL, VK_MENU,
        VK_SHIFT,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowTextW, SetForegroundWindow};

    /// Vrai quand l'écran de verrouillage de Windows est affiché.
    pub fn session_locked() -> bool {
        unsafe {
            let desk = OpenInputDesktop(0, 0, DESKTOP_SWITCHDESKTOP);
            if desk.is_null() {
                return true;
            }
            CloseDesktop(desk);
            false
        }
    }

    pub fn foreground_window() -> (isize, String) {
        unsafe {
            let hwnd = GetForegroundWindow();
            let mut buf = [0u16; 512];
            let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
            (hwnd as isize, String::from_utf16_lossy(&buf[..n.max(0) as usize]))
        }
    }

    pub fn focus_window(hwnd: isize) {
        unsafe {
            SetForegroundWindow(hwnd as _);
        }
    }

    fn key(vk: u16, scan: u16, flags: u32) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 } },
        }
    }

    fn send(inputs: &[INPUT]) {
        unsafe {
            SendInput(inputs.len() as u32, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32);
        }
    }

    /// Relâche Ctrl/Alt/Maj encore enfoncées après le raccourci.
    pub fn release_modifiers() {
        send(&[key(VK_CONTROL, 0, KEYEVENTF_KEYUP), key(VK_MENU, 0, KEYEVENTF_KEYUP), key(VK_SHIFT, 0, KEYEVENTF_KEYUP)]);
    }

    /// Tape un texte caractère par caractère (indépendant de la disposition du clavier).
    pub fn type_text(text: &str) {
        for unit in text.encode_utf16() {
            send(&[key(0, unit, KEYEVENTF_UNICODE), key(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)]);
            std::thread::sleep(std::time::Duration::from_millis(4));
        }
    }

    pub fn press(vk: u16) {
        send(&[key(vk, 0, 0), key(vk, 0, KEYEVENTF_KEYUP)]);
    }

    /// Copie un secret dans le presse-papier en demandant à Windows de ne pas le
    /// garder dans l'historique (Win+V) ni l'envoyer au presse-papier cloud.
    pub fn copy_secret(text: &str) -> bool {
        use windows_sys::Win32::Foundation::GlobalFree;
        use windows_sys::Win32::System::DataExchange::{
            CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
        };
        use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
        const CF_UNICODETEXT: u32 = 13;

        unsafe fn put(format: u32, bytes: &[u8]) -> bool {
            let h = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1));
            if h.is_null() {
                return false;
            }
            let p = GlobalLock(h) as *mut u8;
            if p.is_null() {
                GlobalFree(h);
                return false;
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
            GlobalUnlock(h);
            if SetClipboardData(format, h as _).is_null() {
                GlobalFree(h);
                return false;
            }
            true
        }
        fn wide(s: &str) -> Vec<u16> {
            s.encode_utf16().chain(std::iter::once(0)).collect()
        }

        unsafe {
            let mut opened = false;
            for _ in 0..10 {
                if OpenClipboard(std::ptr::null_mut()) != 0 {
                    opened = true;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            if !opened {
                return false;
            }
            EmptyClipboard();
            let utf16: Vec<u8> = wide(text).iter().flat_map(|c| c.to_le_bytes()).collect();
            let ok = put(CF_UNICODETEXT, &utf16);
            let zero = 0u32.to_le_bytes();
            let f = RegisterClipboardFormatW(wide("ExcludeClipboardContentFromMonitorProcessing").as_ptr());
            if f != 0 {
                put(f, &zero);
            }
            let f = RegisterClipboardFormatW(wide("CanIncludeInClipboardHistory").as_ptr());
            if f != 0 {
                put(f, &zero);
            }
            let f = RegisterClipboardFormatW(wide("CanUploadToCloudClipboard").as_ptr());
            if f != 0 {
                put(f, &zero);
            }
            CloseClipboard();
            ok
        }
    }

    pub const TAB: u16 = windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_TAB;
    pub const ENTER: u16 = windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_RETURN;
}

#[cfg(not(windows))]
mod imp {
    pub fn session_locked() -> bool {
        false
    }
    pub fn foreground_window() -> (isize, String) {
        (0, String::new())
    }
    pub fn focus_window(_hwnd: isize) {}
    pub fn release_modifiers() {}
    pub fn type_text(_text: &str) {}
    pub fn press(_vk: u16) {}
    pub fn copy_secret(_text: &str) -> bool {
        false
    }
    pub const TAB: u16 = 9;
    pub const ENTER: u16 = 13;
}

pub use imp::*;
