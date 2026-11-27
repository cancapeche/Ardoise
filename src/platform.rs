//! Accès minimal à Windows : position de la fenêtre de Hearthstone (pour placer les éléments
//! d'overlay aux mêmes endroits que dans un tracker classique), fenêtre au premier plan,
//! position du curseur (survol des cartes quand l'overlay laisse passer les clics).
//! Sur les autres systèmes, ces fonctions renvoient `None`.

/// Rectangle en pixels physiques de l'écran.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WinRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[cfg(windows)]
mod imp {
    use super::WinRect;
    use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_MENU};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowW, GetClientRect, GetCursorPos, GetForegroundWindow, GetLayeredWindowAttributes,
        GetWindowLongPtrW, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IsIconic,
        SetLayeredWindowAttributes, SetWindowLongPtrW, GWL_EXSTYLE, LWA_COLORKEY, WS_EX_LAYERED,
    };

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn hs_window() -> Option<HWND> {
        unsafe {
            let class = wide("UnityWndClass");
            let title = wide("Hearthstone");
            let h = FindWindowW(class.as_ptr(), title.as_ptr());
            if h.is_null() {
                None
            } else {
                Some(h)
            }
        }
    }

    pub fn hs_client_rect() -> Option<WinRect> {
        let h = hs_window()?;
        unsafe {
            if IsIconic(h) != 0 {
                return None;
            }
            let mut r: RECT = std::mem::zeroed();
            if GetClientRect(h, &mut r) == 0 {
                return None;
            }
            let mut p = POINT { x: 0, y: 0 };
            ClientToScreen(h, &mut p);
            let w = (r.right - r.left) as f32;
            let hh = (r.bottom - r.top) as f32;
            if w < 100.0 || hh < 100.0 {
                return None;
            }
            Some(WinRect {
                x: p.x as f32,
                y: p.y as f32,
                w,
                h: hh,
            })
        }
    }

    /// Hearthstone (ou une fenêtre d'Ardoise) est au premier plan.
    pub fn hs_or_self_foreground() -> Option<bool> {
        unsafe {
            let fg = GetForegroundWindow();
            if fg.is_null() {
                return Some(false);
            }
            if Some(fg) == hs_window() {
                return Some(true);
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(fg, &mut pid);
            if pid == std::process::id() {
                return Some(true);
            }
            let mut buf = [0u16; 64];
            let n = GetWindowTextW(fg, buf.as_mut_ptr(), buf.len() as i32);
            let t = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
            Some(t.starts_with("Ardoise"))
        }
    }

    pub fn hs_running() -> bool {
        hs_window().is_some()
    }

    /// Fait clignoter le bouton de Hearthstone dans la barre des tâches (s'il n'est pas actif).
    pub fn flash_hs() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{FlashWindowEx, FLASHWINFO, FLASHW_ALL, FLASHW_TIMERNOFG};
        if let Some(h) = hs_window() {
            unsafe {
                let info = FLASHWINFO {
                    cbSize: std::mem::size_of::<FLASHWINFO>() as u32,
                    hwnd: h,
                    dwFlags: FLASHW_ALL | FLASHW_TIMERNOFG,
                    uCount: 3,
                    dwTimeout: 0,
                };
                FlashWindowEx(&info);
            }
        }
    }

    pub fn beep() {
        use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
        use windows_sys::Win32::UI::WindowsAndMessaging::MB_ICONASTERISK;
        unsafe {
            MessageBeep(MB_ICONASTERISK);
        }
    }

    fn main_window() -> Option<HWND> {
        unsafe {
            let title = wide("Ardoise");
            let h = FindWindowW(std::ptr::null(), title.as_ptr());
            (!h.is_null()).then_some(h)
        }
    }

    /// « Ranger » la fenêtre principale dans la zone de notification : elle quitte la barre des
    /// tâches et l'écran mais reste « visible » pour que les overlays continuent d'être dessinés.
    /// Renvoie la position d'origine (pixels physiques) pour la restaurer ensuite.
    pub fn stash_main_window() -> Option<(i32, i32)> {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SetWindowPos, ShowWindow, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SW_RESTORE, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
        };
        let h = main_window()?;
        unsafe {
            if IsIconic(h) != 0 {
                ShowWindow(h, SW_RESTORE);
            }
            let mut r: RECT = std::mem::zeroed();
            GetWindowRect(h, &mut r);
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
            SetWindowLongPtrW(h, GWL_EXSTYLE, (ex | WS_EX_TOOLWINDOW as isize) & !(WS_EX_APPWINDOW as isize));
            SetWindowPos(h, std::ptr::null_mut(), -32000, -32000, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            Some((r.left, r.top))
        }
    }

    pub fn unstash_main_window(pos: (i32, i32)) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SetForegroundWindow, SetWindowPos, SWP_NOSIZE, SWP_NOZORDER, WS_EX_TOOLWINDOW,
        };
        let Some(h) = main_window() else { return };
        unsafe {
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
            SetWindowLongPtrW(h, GWL_EXSTYLE, ex & !(WS_EX_TOOLWINDOW as isize));
            SetWindowPos(h, std::ptr::null_mut(), pos.0, pos.1, 0, 0, SWP_NOSIZE | SWP_NOZORDER);
            SetForegroundWindow(h);
        }
    }

    pub fn cursor() -> Option<(f32, f32)> {
        unsafe {
            let mut p = POINT { x: 0, y: 0 };
            if GetCursorPos(&mut p) == 0 {
                return None;
            }
            Some((p.x as f32, p.y as f32))
        }
    }

    pub fn left_button_down() -> bool {
        unsafe { (GetAsyncKeyState(VK_LBUTTON as i32) as u16 & 0x8000) != 0 }
    }
    pub fn alt_down() -> bool {
        unsafe { (GetAsyncKeyState(VK_MENU as i32) as u16 & 0x8000) != 0 }
    }

    pub fn colorkey_window(title: &str) -> Option<WinRect> {
        unsafe {
            let t = wide(title);
            let h = FindWindowW(std::ptr::null(), t.as_ptr());
            if h.is_null() {
                return None;
            }
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
            if ex & WS_EX_LAYERED as isize == 0 {
                SetWindowLongPtrW(h, GWL_EXSTYLE, ex | WS_EX_LAYERED as isize);
            }
            let (mut key, mut alpha, mut flags) = (0u32, 0u8, 0u32);
            let ok = GetLayeredWindowAttributes(h, &mut key, &mut alpha, &mut flags);
            if ok == 0 || flags & LWA_COLORKEY == 0 || key != 0 {
                // Noir pur (couleur de fond des overlays) = transparent et traversé par les clics.
                SetLayeredWindowAttributes(h, 0, 255, LWA_COLORKEY);
            }
            let mut r: RECT = std::mem::zeroed();
            if GetWindowRect(h, &mut r) == 0 {
                return None;
            }
            Some(WinRect {
                x: r.left as f32,
                y: r.top as f32,
                w: (r.right - r.left) as f32,
                h: (r.bottom - r.top) as f32,
            })
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::WinRect;
    pub fn hs_client_rect() -> Option<WinRect> {
        None
    }
    pub fn hs_or_self_foreground() -> Option<bool> {
        None
    }
    pub fn hs_running() -> bool {
        false
    }
    pub fn cursor() -> Option<(f32, f32)> {
        None
    }
    pub fn left_button_down() -> bool {
        false
    }
    pub fn alt_down() -> bool {
        false
    }
    pub fn colorkey_window(_title: &str) -> Option<WinRect> {
        None
    }
    pub fn flash_hs() {}
    pub fn beep() {}
    pub fn stash_main_window() -> Option<(i32, i32)> {
        None
    }
    pub fn unstash_main_window(_pos: (i32, i32)) {}
}

/// Zone cliente de la fenêtre du jeu (pixels physiques).
pub fn hs_client_rect() -> Option<WinRect> {
    imp::hs_client_rect()
}

/// `Some(true)` si Hearthstone ou Ardoise est la fenêtre active ; `None` si inconnu.
pub fn hs_or_self_foreground() -> Option<bool> {
    imp::hs_or_self_foreground()
}

pub fn hs_running() -> bool {
    imp::hs_running()
}

/// Position du curseur (pixels physiques).
pub fn cursor() -> Option<(f32, f32)> {
    imp::cursor()
}

/// Bouton gauche de la souris enfoncé (n'importe où à l'écran).
pub fn left_button_down() -> bool {
    imp::left_button_down()
}

/// Touche Alt enfoncée (n'importe où).
pub fn alt_down() -> bool {
    imp::alt_down()
}

/// Rend transparents (et traversés par les clics) les pixels noirs de la fenêtre d'overlay
/// portant ce titre, et renvoie son rectangle à l'écran (pixels physiques).
///
/// Certains pilotes OpenGL sous Windows ne gèrent pas les fenêtres à canal alpha : sans cela,
/// le fond « transparent » des overlays s'affiche en noir. La transparence par couleur clé
/// (fenêtre « layered ») fonctionne partout.
pub fn colorkey_window(title: &str) -> Option<WinRect> {
    imp::colorkey_window(title)
}

/// Fait clignoter Hearthstone dans la barre des tâches (début de tour).
pub fn flash_hs() {
    imp::flash_hs()
}

/// Petit son système (début de tour).
pub fn beep() {
    imp::beep()
}

/// Range la fenêtre principale (zone de notification) ; renvoie sa position d'origine.
pub fn stash_main_window() -> Option<(i32, i32)> {
    imp::stash_main_window()
}

/// Ressort la fenêtre principale rangée par `stash_main_window`.
pub fn unstash_main_window(pos: (i32, i32)) {
    imp::unstash_main_window(pos)
}
