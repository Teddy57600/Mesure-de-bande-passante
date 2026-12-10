//! IPv4 publique de la carte mesurée, demandée à ipify en HTTPS par WinHTTP (rien à embarquer).
//! Les requêtes partent d'un autre fil ; le minuteur du widget ne fait que relever les réponses.
//!
//! Écart avec la version C# : WinHTTP ne permet pas de lier la requête à une carte. Elle suit donc
//! la route par défaut de Windows, et l'adresse n'est demandée que si la carte mesurée porte cette
//! route ; sinon rien n'est affiché, plutôt que l'adresse d'une autre carte.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

/// Carte dont on cherche l'adresse publique : une seule carte mesurée, avec une adresse IPv4.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub adapter_id: String,
    /// Index IPv4 de l'interface, tel que Windows le donne.
    pub interface_index: u32,
}

type Lookup = fn(&Target) -> Result<String, String>;

const RETRY_AFTER_FAILURE: Duration = Duration::from_secs(60);
const REFRESH_AFTER_SUCCESS: Duration = Duration::from_secs(600);

pub struct PublicIpv4 {
    lookup: Lookup,
    target: Option<Target>,
    /// Seule la réponse à la dernière demande compte.
    ticket: usize,
    pending: bool,
    next_attempt: Option<Instant>,
    pub address: Option<String>,
    pub last_error: Option<String>,
    results: (Sender<(usize, Result<String, String>)>, Receiver<(usize, Result<String, String>)>),
}

impl Default for PublicIpv4 {
    fn default() -> Self {
        Self::with(os::lookup)
    }
}

impl PublicIpv4 {
    pub fn with(lookup: Lookup) -> PublicIpv4 {
        PublicIpv4 { lookup, target: None, ticket: 0, pending: false, next_attempt: None, address: None, last_error: None, results: channel() }
    }

    /// À appeler à chaque mesure. Désactivé ou sans carte : plus aucune requête, adresse oubliée.
    pub fn update(&mut self, selected: Option<Target>, enabled: bool) {
        self.update_at(selected, enabled, Instant::now());
    }

    fn update_at(&mut self, selected: Option<Target>, enabled: bool, now: Instant) {
        let selected = selected.filter(|_| enabled);
        if selected != self.target {
            // Une réponse encore en route pour l'ancienne carte sera ignorée.
            self.ticket += 1;
            (self.target, self.pending, self.next_attempt, self.address, self.last_error) = (selected, false, None, None, None);
        }
        let Some(target) = self.target.clone() else { return };
        while let Ok((ticket, result)) = self.results.1.try_recv() {
            if ticket != self.ticket {
                continue;
            }
            self.pending = false;
            match result.and_then(|text| parse(&text).ok_or_else(|| "Réponse IPv4 invalide".to_string())) {
                Ok(address) => (self.address, self.last_error, self.next_attempt) = (Some(address), None, Some(now + REFRESH_AFTER_SUCCESS)),
                Err(error) => (self.address, self.last_error, self.next_attempt) = (None, Some(error), Some(now + RETRY_AFTER_FAILURE)),
            }
        }
        if self.pending || self.next_attempt.is_some_and(|at| now < at) {
            return;
        }
        self.pending = true;
        let (ticket, lookup, sender) = (self.ticket, self.lookup, self.results.0.clone());
        std::thread::spawn(move || {
            let _ = sender.send((ticket, lookup(&target)));
        });
    }
}

/// Adresse IPv4 publique valide, ou rien : les adresses privées, locales ou réservées sont refusées.
pub fn parse(text: &str) -> Option<String> {
    let value = text.trim();
    if value.len() > 15 {
        return None;
    }
    let parts: Vec<&str> = value.split('.').collect();
    if parts.len() != 4 || parts.iter().any(|part| part.is_empty() || part.len() > 3 || !part.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    let b: Vec<u8> = parts.iter().map(|part| part.parse::<u8>().ok()).collect::<Option<_>>()?;
    let reserved = matches!(b[0], 0 | 10 | 127)
        || b[0] >= 224
        || (b[0] == 169 && b[1] == 254)
        || (b[0] == 192 && b[1] == 168)
        || (b[0] == 172 && (16..=31).contains(&b[1]))
        || (b[0] == 100 && (64..=127).contains(&b[1]));
    (!reserved).then(|| format!("{}.{}.{}.{}", b[0], b[1], b[2], b[3]))
}

/// Requête réelle, par l'API Windows.
mod os {
    use super::Target;
    use std::ffi::c_void;
    use windows::Win32::NetworkManagement::IpHelper::GetBestInterface;
    use windows::Win32::Networking::WinHttp::{
        WINHTTP_ACCESS_TYPE_NO_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_OPTION_REDIRECT_POLICY, WINHTTP_OPTION_REDIRECT_POLICY_NEVER, WINHTTP_QUERY_FLAG_NUMBER,
        WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReadData,
        WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts,
    };
    use windows::core::{PCWSTR, w};

    /// Session, connexion ou requête WinHTTP, fermée à la fin de vie.
    struct Handle(*mut c_void);

    impl Handle {
        fn new(handle: *mut c_void, step: &str) -> Result<Handle, String> {
            if handle.is_null() { Err(format!("Requête impossible ({step}) : {}", windows::core::Error::from_thread().message())) } else { Ok(Handle(handle)) }
        }
    }

    impl Drop for Handle {
        fn drop(&mut self) {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }

    /// Index de l'interface qui porte la route IPv4 par défaut ; aucun paquet n'est envoyé.
    fn default_route_interface() -> Option<u32> {
        let mut index = 0;
        // Une adresse publique quelconque : seule la table de routage est consultée.
        (unsafe { GetBestInterface(u32::from_ne_bytes([1, 1, 1, 1]), &mut index) } == 0).then_some(index)
    }

    pub fn lookup(target: &Target) -> Result<String, String> {
        if default_route_interface() != Some(target.interface_index) {
            return Err("La carte mesurée ne porte pas la route par défaut.".into());
        }
        let failed = |error: windows::core::Error| format!("Requête impossible : {}", error.message());
        unsafe {
            // Sans mandataire ni redirection, comme la version C#.
            let session = Handle::new(WinHttpOpen(PCWSTR::null(), WINHTTP_ACCESS_TYPE_NO_PROXY, PCWSTR::null(), PCWSTR::null(), 0), "session")?;
            WinHttpSetTimeouts(session.0, 8000, 8000, 8000, 8000).map_err(failed)?;
            let connection = Handle::new(WinHttpConnect(session.0, w!("api.ipify.org"), 443, 0), "connexion")?;
            let request =
                Handle::new(WinHttpOpenRequest(connection.0, w!("GET"), w!("/"), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), WINHTTP_FLAG_SECURE), "requête")?;
            WinHttpSetOption(Some(request.0), WINHTTP_OPTION_REDIRECT_POLICY, Some(&WINHTTP_OPTION_REDIRECT_POLICY_NEVER.to_ne_bytes())).map_err(failed)?;
            WinHttpSendRequest(request.0, None, None, 0, 0, 0).map_err(failed)?;
            WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(failed)?;
            let (mut status, mut size) = (0u32, size_of::<u32>() as u32);
            WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                PCWSTR::null(),
                Some(&mut status as *mut u32 as *mut c_void),
                &mut size,
                std::ptr::null_mut(),
            )
            .map_err(failed)?;
            if !(200..300).contains(&status) {
                return Err(format!("Réponse HTTP {status}"));
            }
            let (mut bytes, mut count) = ([0u8; 64], 0usize);
            while count < bytes.len() {
                let mut read = 0u32;
                WinHttpReadData(request.0, bytes[count..].as_mut_ptr() as *mut c_void, (bytes.len() - count) as u32, &mut read).map_err(failed)?;
                if read == 0 {
                    break;
                }
                count += read as usize;
            }
            Ok(String::from_utf8_lossy(&bytes[..count]).into_owned())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(id: &str) -> Option<Target> {
        Some(Target { adapter_id: id.into(), interface_index: 7 })
    }

    /// Laisse au fil de la requête le temps de répondre, puis relève la réponse.
    fn settle(ip: &mut PublicIpv4, selected: Option<Target>, now: Instant) {
        for _ in 0..200 {
            ip.update_at(selected.clone(), true, now);
            if !ip.pending {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("réponse jamais arrivée");
    }

    #[test]
    fn adresses_acceptees_et_refusees() {
        assert_eq!(parse(" 203.0.113.7\n").as_deref(), Some("203.0.113.7"));
        assert_eq!(parse("8.8.8.8").as_deref(), Some("8.8.8.8"));
        assert_eq!(parse("172.32.0.1").as_deref(), Some("172.32.0.1"));
        for refused in [
            "", "abc", "1.2.3", "1.2.3.4.5", "256.1.1.1", "1.2.3.-4", "1..2.3", "0.1.2.3", "10.0.0.1", "127.0.0.1", "169.254.1.1", "192.168.1.1",
            "172.16.0.1", "172.31.255.255", "100.64.0.1", "100.127.0.1", "224.0.0.1", "255.255.255.255", "2001:db8::1", "<html>203.0.113.7</html>",
            "203.0.113.7 203.0.113.8",
        ] {
            assert_eq!(parse(refused), None, "{refused}");
        }
    }

    #[test]
    fn reponse_relevee_puis_rafraichie_toutes_les_dix_minutes() {
        static CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let mut ip = PublicIpv4::with(|_| {
            CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok("203.0.113.7\n".into())
        });
        let calls = || CALLS.load(std::sync::atomic::Ordering::SeqCst);
        let start = Instant::now();
        // Sans carte ou désactivé : aucune requête.
        ip.update_at(None, true, start);
        ip.update_at(target("{a}"), false, start);
        assert_eq!((calls(), ip.pending), (0, false));
        settle(&mut ip, target("{a}"), start);
        assert_eq!((ip.address.as_deref(), ip.last_error.as_deref(), calls()), (Some("203.0.113.7"), None, 1));
        // Pas de nouvelle requête avant dix minutes.
        ip.update_at(target("{a}"), true, start + Duration::from_secs(599));
        assert_eq!((calls(), ip.pending), (1, false));
        settle(&mut ip, target("{a}"), start + Duration::from_secs(601));
        assert_eq!(calls(), 2);
        // Désactiver oublie l'adresse et arrête les requêtes.
        ip.update_at(target("{a}"), false, start + Duration::from_secs(2000));
        assert_eq!((ip.address.as_deref(), calls()), (None, 2));
    }

    #[test]
    fn echec_reessaye_apres_une_minute_et_changement_de_carte() {
        let mut ip = PublicIpv4::with(|target| if target.adapter_id == "{a}" { Err("hors ligne".into()) } else { Ok("192.168.1.1".into()) });
        let start = Instant::now();
        settle(&mut ip, target("{a}"), start);
        assert_eq!((ip.address.as_deref(), ip.last_error.as_deref()), (None, Some("hors ligne")));
        ip.update_at(target("{a}"), true, start + Duration::from_secs(59));
        assert!(!ip.pending, "pas de nouvel essai avant une minute");
        ip.update_at(target("{a}"), true, start + Duration::from_secs(61));
        assert!(ip.pending);
        // Autre carte : l'état repart de zéro, la réponse en route pour l'ancienne est ignorée.
        settle(&mut ip, target("{b}"), start + Duration::from_secs(62));
        assert_eq!((ip.address.as_deref(), ip.last_error.as_deref()), (None, Some("Réponse IPv4 invalide")), "une adresse privée n'est pas publique");
    }
}
