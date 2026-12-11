//! Thème clair ou sombre de Windows, pour le réglage « Suivre Windows ».
//! Un diagnostic ou une capture ne le lit jamais : son rendu ne dépend pas du poste.

use crate::gdip::wide;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::core::PCWSTR;

static LIVE: AtomicBool = AtomicBool::new(false);

/// À appeler en usage normal seulement : sans cela, `effective` garde toujours le thème donné.
pub fn follow_windows() {
    LIVE.store(true, Ordering::Relaxed);
}

/// Vrai si Windows affiche les applications en mode sombre (Paramètres → Personnalisation → Couleurs).
fn system_dark() -> bool {
    let (key, name) = (wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), wide("AppsUseLightTheme"));
    let (mut light, mut size) = (1u32, size_of::<u32>() as u32);
    let result = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr()), RRF_RT_REG_DWORD, None, Some(&mut light as *mut u32 as *mut _), Some(&mut size))
    };
    result == ERROR_SUCCESS && light == 0
}

/// Thème à afficher : celui de Windows si le réglage le suit, sinon `dark` tel quel.
pub fn effective(follow: bool, dark: bool) -> bool {
    if follow && LIVE.load(Ordering::Relaxed) { system_dark() } else { dark }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sans_suivi_le_theme_donne_est_garde() {
        // Les tests n'appellent jamais `follow_windows` : comme un diagnostic, ils ne lisent pas Windows.
        assert!(effective(false, true) && effective(true, true));
        assert!(!effective(false, false) && !effective(true, false));
        // La lecture du registre ne plante pas, quel que soit le thème du poste.
        let _ = system_dark();
    }
}
