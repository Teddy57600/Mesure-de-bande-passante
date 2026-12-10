//! « Lancer avec Windows » : une valeur dans la clé `Run` de l'utilisateur. Aucun droit
//! d'administrateur, rien hors du registre ; décocher l'option retire la valeur.
//! L'état est lu dans le registre, pas dans les réglages. Repris de `StartupRegistration.cs`.

use crate::gdip::wide;
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ, REG_VALUE_TYPE, RRF_RT_REG_BINARY, RRF_RT_REG_SZ,
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegGetValueW, RegOpenKeyExW, RegSetValueExW,
};
use windows::core::PCWSTR;

#[derive(Clone, Debug)]
pub struct Registration {
    run_key: String,
    approved_key: String,
    name: String,
    executable: String,
}

fn failure(code: WIN32_ERROR) -> String {
    format!("Registre : erreur {}", code.0)
}

/// Octets d'une valeur de la clé, si elle existe avec le type attendu.
fn read(key: &str, name: &str, text: bool) -> Option<Vec<u8>> {
    let (key, name) = (wide(key), wide(name));
    let mut data = vec![0u8; 2048];
    let mut size = data.len() as u32;
    let flags = if text { RRF_RT_REG_SZ } else { RRF_RT_REG_BINARY };
    let result = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr()), flags, None, Some(data.as_mut_ptr() as *mut _), Some(&mut size))
    };
    (result == ERROR_SUCCESS).then(|| {
        data.truncate(size as usize);
        data
    })
}

/// Clé ouverte en écriture, fermée à la fin de vie.
struct Key(HKEY);

impl Key {
    fn create(path: &str) -> Result<Key, String> {
        let (path, mut key) = (wide(path), HKEY::default());
        let result = unsafe {
            RegCreateKeyExW(HKEY_CURRENT_USER, PCWSTR(path.as_ptr()), None, PCWSTR::null(), REG_OPTION_NON_VOLATILE, KEY_SET_VALUE, None, &mut key, None)
        };
        if result == ERROR_SUCCESS { Ok(Key(key)) } else { Err(failure(result)) }
    }

    /// `None` si la clé n'existe pas.
    fn open(path: &str) -> Option<Key> {
        let (path, mut key) = (wide(path), HKEY::default());
        (unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(path.as_ptr()), None, KEY_SET_VALUE, &mut key) } == ERROR_SUCCESS).then_some(Key(key))
    }

    fn set(&self, name: &str, kind: REG_VALUE_TYPE, data: &[u8]) -> Result<(), String> {
        let name = wide(name);
        let result = unsafe { RegSetValueExW(self.0, PCWSTR(name.as_ptr()), None, kind, Some(data)) };
        if result == ERROR_SUCCESS { Ok(()) } else { Err(failure(result)) }
    }

    /// Une valeur déjà absente n'est pas une erreur.
    fn delete(&self, name: &str) -> Result<(), String> {
        let name = wide(name);
        let result = unsafe { RegDeleteValueW(self.0, PCWSTR(name.as_ptr())) };
        if result == ERROR_SUCCESS || result == ERROR_FILE_NOT_FOUND { Ok(()) } else { Err(failure(result)) }
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}

impl Registration {
    /// Inscription de cet exécutable ; son nom diffère de celui de la version C#, qui garde la sienne.
    pub fn for_this_program() -> Registration {
        Registration {
            run_key: r"Software\Microsoft\Windows\CurrentVersion\Run".into(),
            approved_key: r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run".into(),
            name: "MiniDebitRust".into(),
            executable: std::env::current_exe().map(|path| path.display().to_string()).unwrap_or_default(),
        }
    }

    fn command(&self) -> String {
        format!("\"{}\"", self.executable)
    }

    /// Vrai seulement si Windows lancera vraiment cet exécutable : une inscription laissée par une
    /// copie rangée ailleurs, ou désactivée dans les réglages de démarrage de Windows, compte pour absente.
    pub fn enabled(&self) -> bool {
        let Some(data) = read(&self.run_key, &self.name, true) else { return false };
        let units: Vec<u16> = data.chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])).take_while(|unit| *unit != 0).collect();
        if String::from_utf16_lossy(&units).trim().to_lowercase() != self.command().to_lowercase() {
            return false;
        }
        // Les réglages de Windows et le Gestionnaire des tâches notent ici leur interrupteur : premier octet impair = désactivé.
        read(&self.approved_key, &self.name, false).and_then(|state| state.first().copied()).is_none_or(|first| first & 1 == 0)
    }

    pub fn set(&self, enabled: bool) -> Result<(), String> {
        if self.executable.is_empty() {
            return Err("Chemin du programme inconnu.".into());
        }
        let run = Key::create(&self.run_key)?;
        if !enabled {
            return run.delete(&self.name);
        }
        let command: Vec<u8> = wide(&self.command()).iter().flat_map(|unit| unit.to_le_bytes()).collect();
        run.set(&self.name, REG_SZ, &command)?;
        // Cocher l'option annule aussi une désactivation faite dans les réglages de démarrage de Windows.
        Key::open(&self.approved_key).map_or(Ok(()), |approved| approved.delete(&self.name))
    }

    /// Marque l'inscription comme désactivée dans les réglages de Windows (essais seulement).
    #[cfg(test)]
    fn switch_off_in_windows(&self) {
        Key::create(&self.approved_key).unwrap().set(&self.name, windows::Win32::System::Registry::REG_BINARY, &[3, 0, 0, 0]).unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Registry::{REG_BINARY, RegDeleteTreeW};

    /// Clés jetables, propres au test : la vraie clé `Run` n'est jamais touchée.
    struct Sandbox(String);

    impl Sandbox {
        fn new(name: &str) -> Sandbox {
            Sandbox(format!(r"Software\MiniDebitRust-Test-{}-{name}", std::process::id()))
        }

        fn registration(&self, executable: &str) -> Registration {
            Registration {
                run_key: format!(r"{}\Run", self.0),
                approved_key: format!(r"{}\Approved", self.0),
                name: "MiniDebitRust".into(),
                executable: executable.into(),
            }
        }
    }

    impl Drop for Sandbox {
        fn drop(&mut self) {
            let path = wide(&self.0);
            unsafe {
                let _ = RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(path.as_ptr()));
            }
        }
    }

    #[test]
    fn inscription_et_retrait() {
        let sandbox = Sandbox::new("inscription");
        let startup = sandbox.registration(r"C:\Outils\MiniDebitRust.exe");
        assert!(!startup.enabled(), "rien d'inscrit au départ");
        startup.set(false).unwrap();
        startup.set(true).unwrap();
        assert!(startup.enabled());
        // La commande est le chemin entre guillemets ; la casse du chemin ne compte pas.
        let data = read(&startup.run_key, "MiniDebitRust", true).unwrap();
        let text: Vec<u16> = data.chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])).take_while(|unit| *unit != 0).collect();
        assert_eq!(String::from_utf16_lossy(&text), r#""C:\Outils\MiniDebitRust.exe""#);
        assert!(sandbox.registration(r"c:\outils\minidebitrust.EXE").enabled());
        // Une copie rangée ailleurs n'est pas celle que Windows lancera.
        assert!(!sandbox.registration(r"D:\Autre\MiniDebitRust.exe").enabled());
        startup.set(false).unwrap();
        assert!(!startup.enabled());
        assert!(read(&startup.run_key, "MiniDebitRust", true).is_none());
    }

    #[test]
    fn desactivation_dans_les_reglages_de_windows() {
        let sandbox = Sandbox::new("approbation");
        let startup = sandbox.registration(r"C:\Outils\MiniDebitRust.exe");
        startup.set(true).unwrap();
        startup.switch_off_in_windows();
        assert!(!startup.enabled(), "désactivé dans Windows : compte pour absent");
        // Cocher de nouveau l'option lève la désactivation.
        startup.set(true).unwrap();
        assert!(startup.enabled());
        assert!(read(&startup.approved_key, "MiniDebitRust", false).is_none());
        // Un premier octet pair laisse l'inscription active.
        Key::create(&startup.approved_key).unwrap().set("MiniDebitRust", REG_BINARY, &[2, 0, 0, 0]).unwrap();
        assert!(startup.enabled());
    }

    #[test]
    fn chemin_du_programme_inconnu() {
        let sandbox = Sandbox::new("inconnu");
        assert!(sandbox.registration("").set(true).is_err());
        assert!(read(&format!(r"{}\Run", sandbox.0), "MiniDebitRust", true).is_none());
    }

    #[test]
    fn inscription_de_ce_programme() {
        // Lecture seule : la vraie clé n'est pas modifiée par les tests.
        let startup = Registration::for_this_program();
        assert_eq!((startup.name.as_str(), startup.run_key.as_str()), ("MiniDebitRust", r"Software\Microsoft\Windows\CurrentVersion\Run"));
        assert!(startup.command().starts_with('"') && startup.command().ends_with(".exe\""));
    }
}
