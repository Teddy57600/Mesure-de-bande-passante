//! Mesure des débits : compteurs d'octets des cartes réseau Windows, lus à intervalle régulier.

use crate::public_ip::Target;
use std::collections::HashMap;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// Compteurs cumulés d'une carte, tels que Windows les expose.
#[derive(Clone, Debug)]
pub struct Counters {
    pub id: String,
    pub received: u64,
    pub sent: u64,
}

/// Un relevé : les débits couvrent l'intervalle `elapsed` qui se termine à `time`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sample {
    /// Secondes depuis l'époque Unix.
    pub time: f64,
    pub down: f64,
    pub up: f64,
    pub elapsed: f64,
    pub received: f64,
    pub sent: f64,
}

impl Sample {
    /// Plus de temps que l'intervalle mesuré depuis le relevé précédent : rien n'a été mesuré
    /// entre les deux (application fermée, compteurs remis à zéro).
    pub fn follows_gap(&self, previous: &Sample) -> bool {
        self.time - previous.time > self.elapsed * 1.5 + 1.0
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TrafficAverage {
    pub down: f64,
    pub up: f64,
    pub seconds: f64,
}

impl TrafficAverage {
    /// Moyenne pondérée par la durée réelle de chaque relevé, sur la période visible.
    pub fn in_window<'a>(samples: impl IntoIterator<Item = &'a Sample>, now: f64, seconds: i32) -> Self {
        let start = now - seconds as f64;
        let (mut received, mut sent, mut duration) = (0.0, 0.0, 0.0);
        for sample in samples {
            if sample.time <= start || sample.time > now || !sample.elapsed.is_finite() || sample.elapsed <= 0.0 {
                continue;
            }
            // L'intervalle à cheval sur le début de la période est limité à sa partie visible.
            let overlap = sample.elapsed.min(sample.time - start);
            received += sample.down * overlap;
            sent += sample.up * overlap;
            duration += overlap;
        }
        if duration > 0.0 { Self { down: received / duration, up: sent / duration, seconds: duration } } else { Self::default() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrafficPeak {
    pub rate: f64,
    pub reception: bool,
}

impl Default for TrafficPeak {
    fn default() -> Self {
        Self { rate: 0.0, reception: true }
    }
}

impl TrafficPeak {
    /// Réception et envoi sont comparés, jamais additionnés.
    pub fn in_window<'a>(samples: impl IntoIterator<Item = &'a Sample>, now: f64, seconds: i32) -> Self {
        let start = now - seconds as f64;
        let mut peak = Self::default();
        for sample in samples {
            if sample.time < start || sample.time > now {
                continue;
            }
            if sample.down > peak.rate {
                peak = Self { rate: sample.down, reception: true };
            }
            if sample.up > peak.rate {
                peak = Self { rate: sample.up, reception: false };
            }
        }
        peak
    }
}

/// Différences calculées carte par carte : l'ajout ou le retrait d'une interface
/// ne crée jamais de faux pic.
#[derive(Default)]
pub struct RateAccumulator {
    previous: HashMap<String, (u64, u64)>,
    pub total_down: f64,
    pub total_up: f64,
}

impl RateAccumulator {
    pub fn update(&mut self, readings: &[Counters], seconds: f64, now: f64) -> Sample {
        let (mut received, mut sent) = (0u64, 0u64);
        for counter in readings {
            if let Some(&(old_received, old_sent)) = self.previous.get(&counter.id) {
                // Un compteur qui recule (remise à zéro, redémarrage de la carte) repart d'une nouvelle base.
                if counter.received >= old_received {
                    received += counter.received - old_received;
                }
                if counter.sent >= old_sent {
                    sent += counter.sent - old_sent;
                }
            }
        }
        self.previous = readings.iter().map(|c| (c.id.clone(), (c.received, c.sent))).collect();
        if !(seconds > 0.0) || !seconds.is_finite() {
            return Sample { time: now, ..Sample::default() };
        }
        let (received, sent) = (received as f64, sent as f64);
        self.total_down += received;
        self.total_up += sent;
        Sample { time: now, down: received / seconds, up: sent / seconds, elapsed: seconds, received, sent }
    }

    pub fn reset(&mut self) {
        self.previous.clear();
        self.total_down = 0.0;
        self.total_up = 0.0;
    }
}

pub const IF_TYPE_ETHERNET: u32 = 6;
pub const IF_TYPE_LOOPBACK: u32 = 24;
pub const IF_TYPE_WIFI: u32 = 71;

/// Une carte réseau vue par Windows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Adapter {
    /// Identifiant Windows de la carte (GUID entre accolades), le même que dans la version C#.
    pub id: String,
    pub name: String,
    pub description: String,
    pub kind: u32,
    pub up: bool,
    pub has_gateway: bool,
    pub luid: u64,
    /// Index IPv4 de l'interface si elle a une adresse IPv4 utilisable (ni boucle locale ni 169.254) ; sinon 0.
    pub ipv4_index: u32,
}

/// Cartes mesurées pour un choix « auto », « all » ou un identifiant précis.
pub fn select<'a>(adapters: &'a [Adapter], selection: &str) -> Vec<&'a Adapter> {
    let active = adapters.iter().filter(|a| a.up && a.kind != IF_TYPE_LOOPBACK);
    match selection {
        "all" => active.collect(),
        "auto" => {
            // Choix stable : d'abord Ethernet ou Wi-Fi, puis une carte avec passerelle.
            let physical = |a: &Adapter| a.kind == IF_TYPE_ETHERNET || a.kind == IF_TYPE_WIFI;
            active
                .min_by(|a, b| {
                    physical(b).cmp(&physical(a)).then(b.has_gateway.cmp(&a.has_gateway)).then_with(|| a.id.cmp(&b.id))
                })
                .into_iter()
                .collect()
        }
        // Une carte précise indisponible affiche zéro : pas de bascule sur une autre.
        id => active.filter(|a| a.id == id).collect(),
    }
}

fn unix_now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

pub struct NetworkMonitor {
    adapters: Vec<Adapter>,
    last_refresh: Option<Instant>,
    last_sample: Option<Instant>,
    selection: String,
    accumulator: RateAccumulator,
    pub status: String,
    /// Identifiants des cartes mesurées, séparés par des virgules ; vide si aucune.
    pub active_adapter_key: String,
    /// Carte dont chercher l'IPv4 publique : seulement quand une seule carte est mesurée.
    pub public_ipv4_target: Option<Target>,
}

impl Default for NetworkMonitor {
    fn default() -> Self {
        Self {
            adapters: Vec::new(),
            last_refresh: None,
            last_sample: None,
            selection: "auto".into(),
            accumulator: RateAccumulator::default(),
            status: "Initialisation…".into(),
            active_adapter_key: String::new(),
            public_ipv4_target: None,
        }
    }
}

impl NetworkMonitor {
    pub fn total_down(&self) -> f64 {
        self.accumulator.total_down
    }

    pub fn total_up(&self) -> f64 {
        self.accumulator.total_up
    }

    pub fn reset(&mut self) {
        self.accumulator.reset();
        self.last_sample = None;
        self.last_refresh = None;
    }

    pub fn poll(&mut self, selection: &str) -> Sample {
        let now = Instant::now();
        if self.selection != selection {
            self.reset();
            self.selection = selection.to_string();
        }
        // La liste des cartes est relue toutes les cinq secondes ; les compteurs, à chaque relevé.
        if self.last_refresh.is_none_or(|at| now.duration_since(at).as_secs_f64() >= 5.0) {
            match os::adapters() {
                Some(adapters) => {
                    self.adapters = adapters;
                    self.last_refresh = Some(now);
                }
                None => {
                    self.status = "Mesure indisponible".into();
                    self.active_adapter_key.clear();
                    self.public_ipv4_target = None;
                    self.last_refresh = None;
                    self.last_sample = Some(now);
                    return self.accumulator.update(&[], 0.0, unix_now());
                }
            }
        }
        let selected = select(&self.adapters, selection);
        let counters: Vec<Counters> = selected
            .iter()
            .filter_map(|adapter| os::counters(adapter.luid).map(|(received, sent)| Counters { id: adapter.id.clone(), received, sent }))
            .collect();
        self.status = if counters.is_empty() {
            "Aucune interface active".into()
        } else if selection == "all" {
            format!("{} interfaces • cumul", counters.len())
        } else {
            selected[0].name.clone()
        };
        self.active_adapter_key = counters.iter().map(|c| c.id.as_str()).collect::<Vec<_>>().join(",");
        self.public_ipv4_target = (counters.len() == 1 && selected.len() == 1 && selected[0].ipv4_index != 0)
            .then(|| Target { adapter_id: selected[0].id.clone(), interface_index: selected[0].ipv4_index });
        let elapsed = self.last_sample.map_or(0.0, |at| now.duration_since(at).as_secs_f64());
        self.last_sample = Some(now);
        self.accumulator.update(&counters, elapsed, unix_now())
    }
}

/// Accès à l'API Windows (IP Helper).
pub mod os {
    use super::Adapter;
    use windows::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, ERROR_SUCCESS};
    use windows::Win32::NetworkManagement::IpHelper::{
        GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST, GetAdaptersAddresses,
        GetIfEntry2, IP_ADAPTER_ADDRESSES_LH, MIB_IF_ROW2,
    };
    use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;

    const AF_UNSPEC: u32 = 0;
    const AF_INET: u16 = 2;
    const AF_INET6: u16 = 23;

    /// Toutes les cartes connues de Windows ; `None` si la lecture échoue.
    pub fn adapters() -> Option<Vec<Adapter>> {
        let flags = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
        let mut size = 16 * 1024u32;
        // Tampon aligné sur 8 octets, comme l'exige la structure.
        let mut buffer: Vec<u64> = Vec::new();
        for _ in 0..4 {
            buffer.resize((size as usize).div_ceil(8), 0);
            let first = buffer.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH;
            let result = unsafe { GetAdaptersAddresses(AF_UNSPEC, flags, None, Some(first), &mut size) };
            if result == ERROR_BUFFER_OVERFLOW.0 {
                continue;
            }
            if result != ERROR_SUCCESS.0 {
                return None;
            }
            let mut list = Vec::new();
            let mut current = first as *const IP_ADAPTER_ADDRESSES_LH;
            while !current.is_null() {
                let entry = unsafe { &*current };
                list.push(Adapter {
                    id: unsafe { entry.AdapterName.to_string() }.unwrap_or_default(),
                    name: unsafe { entry.FriendlyName.to_string() }.unwrap_or_default(),
                    description: unsafe { entry.Description.to_string() }.unwrap_or_default(),
                    kind: entry.IfType,
                    up: entry.OperStatus == IfOperStatusUp,
                    has_gateway: unsafe { has_gateway(entry) },
                    luid: unsafe { entry.Luid.Value },
                    ipv4_index: if unsafe { has_usable_ipv4(entry) } { unsafe { entry.Anonymous1.Anonymous.IfIndex } } else { 0 },
                });
                current = entry.Next;
            }
            return Some(list);
        }
        None
    }

    /// Une passerelle dont l'adresse n'est pas « toutes à zéro ».
    unsafe fn has_gateway(entry: &IP_ADAPTER_ADDRESSES_LH) -> bool {
        let mut gateway = entry.FirstGatewayAddress;
        while !gateway.is_null() {
            let item = unsafe { &*gateway };
            let address = item.Address.lpSockaddr as *const u8;
            let length = item.Address.iSockaddrLength as usize;
            if !address.is_null() && length >= 2 {
                let bytes = unsafe { std::slice::from_raw_parts(address, length) };
                let family = u16::from_ne_bytes([bytes[0], bytes[1]]);
                let host = match family {
                    AF_INET if length >= 8 => &bytes[4..8],
                    AF_INET6 if length >= 24 => &bytes[8..24],
                    _ => &[][..],
                };
                if host.iter().any(|&b| b != 0) {
                    return true;
                }
            }
            gateway = item.Next;
        }
        false
    }

    /// Une adresse IPv4 qui n'est ni la boucle locale ni une adresse automatique 169.254.x.x.
    unsafe fn has_usable_ipv4(entry: &IP_ADAPTER_ADDRESSES_LH) -> bool {
        let mut unicast = entry.FirstUnicastAddress;
        while !unicast.is_null() {
            let item = unsafe { &*unicast };
            let address = item.Address.lpSockaddr as *const u8;
            if !address.is_null() && item.Address.iSockaddrLength >= 8 {
                let bytes = unsafe { std::slice::from_raw_parts(address, 8) };
                if u16::from_ne_bytes([bytes[0], bytes[1]]) == AF_INET && bytes[4] != 127 && !(bytes[4] == 169 && bytes[5] == 254) {
                    return true;
                }
            }
            unicast = item.Next;
        }
        false
    }

    /// Octets reçus et envoyés depuis le démarrage de la carte.
    pub fn counters(luid: u64) -> Option<(u64, u64)> {
        let mut row = MIB_IF_ROW2::default();
        row.InterfaceLuid.Value = luid;
        (unsafe { GetIfEntry2(&mut row) } == ERROR_SUCCESS).then_some((row.InOctets, row.OutOctets))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counters(id: &str, received: u64, sent: u64) -> Counters {
        Counters { id: id.into(), received, sent }
    }

    fn adapter(id: &str, kind: u32, up: bool, has_gateway: bool) -> Adapter {
        Adapter { id: id.into(), name: format!("Carte {id}"), description: String::new(), kind, up, has_gateway, luid: 0, ipv4_index: 0 }
    }

    #[test]
    fn debits_a_partir_des_compteurs() {
        let mut accumulator = RateAccumulator::default();
        let first = accumulator.update(&[counters("a", 1_000, 500)], 0.0, 10.0);
        assert_eq!((first.down, first.up, first.elapsed), (0.0, 0.0, 0.0));
        let second = accumulator.update(&[counters("a", 3_000, 1_500)], 2.0, 12.0);
        assert_eq!((second.down, second.up), (1_000.0, 500.0));
        assert_eq!((second.received, second.sent, second.elapsed, second.time), (2_000.0, 1_000.0, 2.0, 12.0));
        assert_eq!((accumulator.total_down, accumulator.total_up), (2_000.0, 1_000.0));
    }

    #[test]
    fn compteur_remis_a_zero_sans_faux_pic() {
        let mut accumulator = RateAccumulator::default();
        accumulator.update(&[counters("a", 9_000_000, 9_000_000)], 0.0, 0.0);
        let reset = accumulator.update(&[counters("a", 100, 9_000_500)], 1.0, 1.0);
        assert_eq!((reset.down, reset.up), (0.0, 500.0));
        let after = accumulator.update(&[counters("a", 600, 9_000_500)], 1.0, 2.0);
        assert_eq!(after.down, 500.0);
    }

    #[test]
    fn connexions_et_deconnexions() {
        let mut accumulator = RateAccumulator::default();
        accumulator.update(&[counters("a", 1_000, 0)], 0.0, 0.0);
        // Une carte qui apparaît avec un gros compteur ne compte pas pour ce relevé.
        let joined = accumulator.update(&[counters("a", 2_000, 0), counters("b", 50_000_000, 0)], 1.0, 1.0);
        assert_eq!(joined.down, 1_000.0);
        let both = accumulator.update(&[counters("a", 2_500, 0), counters("b", 50_000_500, 0)], 1.0, 2.0);
        assert_eq!(both.down, 1_000.0, "cumul des deux cartes");
        let left = accumulator.update(&[counters("b", 50_000_700, 0)], 1.0, 3.0);
        assert_eq!(left.down, 200.0);
        let none = accumulator.update(&[], 1.0, 4.0);
        assert_eq!(none.down, 0.0);
        let back = accumulator.update(&[counters("b", 60_000_000, 0)], 1.0, 5.0);
        assert_eq!(back.down, 0.0, "une carte qui revient repart d'une nouvelle base");
    }

    #[test]
    fn durees_invalides_et_remise_a_zero() {
        let mut accumulator = RateAccumulator::default();
        accumulator.update(&[counters("a", 0, 0)], 0.0, 0.0);
        for seconds in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            let sample = accumulator.update(&[counters("a", 1_000, 1_000)], seconds, 1.0);
            assert_eq!((sample.down, sample.up, sample.elapsed), (0.0, 0.0, 0.0));
        }
        assert_eq!(accumulator.total_down, 0.0);
        accumulator.update(&[counters("a", 2_000, 0)], 1.0, 2.0);
        assert_eq!(accumulator.total_down, 1_000.0);
        accumulator.reset();
        assert_eq!(accumulator.total_down, 0.0);
        assert_eq!(accumulator.update(&[counters("a", 9_000, 0)], 1.0, 3.0).down, 0.0);
    }

    #[test]
    fn moyenne_ponderee_sur_la_periode() {
        let samples = [
            Sample { time: 95.0, down: 400.0, up: 40.0, elapsed: 10.0, ..Sample::default() }, // 5 s visibles sur 10
            Sample { time: 100.0, down: 100.0, up: 10.0, elapsed: 5.0, ..Sample::default() },
            Sample { time: 80.0, down: 9_999.0, up: 9_999.0, elapsed: 1.0, ..Sample::default() }, // hors période
            Sample { time: 99.0, down: 9_999.0, up: 9_999.0, elapsed: 0.0, ..Sample::default() }, // sans durée
        ];
        let average = TrafficAverage::in_window(&samples, 100.0, 10);
        assert_eq!(average.seconds, 10.0);
        assert_eq!((average.down, average.up), (250.0, 25.0));
        assert_eq!(TrafficAverage::in_window(&samples[..0], 100.0, 10), TrafficAverage::default());
    }

    #[test]
    fn maximum_de_la_periode() {
        let samples = [
            Sample { time: 50.0, down: 90_000.0, up: 0.0, ..Sample::default() }, // hors période
            Sample { time: 95.0, down: 300.0, up: 700.0, ..Sample::default() },
            Sample { time: 99.0, down: 500.0, up: 100.0, ..Sample::default() },
        ];
        assert_eq!(TrafficPeak::in_window(&samples, 100.0, 10), TrafficPeak { rate: 700.0, reception: false });
        assert_eq!(TrafficPeak::in_window(&samples[2..], 100.0, 10), TrafficPeak { rate: 500.0, reception: true });
        assert_eq!(TrafficPeak::in_window(&samples[..1], 100.0, 10), TrafficPeak { rate: 0.0, reception: true });
    }

    #[test]
    fn interruption_de_la_courbe() {
        let previous = Sample { time: 100.0, elapsed: 1.0, ..Sample::default() };
        assert!(!Sample { time: 101.0, elapsed: 1.0, ..Sample::default() }.follows_gap(&previous));
        assert!(!Sample { time: 102.4, elapsed: 1.0, ..Sample::default() }.follows_gap(&previous));
        assert!(Sample { time: 103.0, elapsed: 1.0, ..Sample::default() }.follows_gap(&previous));
        // Une longue mesure après une veille n'est pas une coupure.
        assert!(!Sample { time: 160.0, elapsed: 60.0, ..Sample::default() }.follows_gap(&previous));
    }

    #[test]
    fn choix_de_la_carte() {
        let adapters = [
            adapter("{9-vpn}", 53, true, true),
            adapter("{5-wifi}", IF_TYPE_WIFI, true, false),
            adapter("{7-ethernet}", IF_TYPE_ETHERNET, true, true),
            adapter("{1-ethernet-debranche}", IF_TYPE_ETHERNET, false, true),
            adapter("{0-boucle}", IF_TYPE_LOOPBACK, true, false),
        ];
        let ids = |selection: &str| select(&adapters, selection).iter().map(|a| a.id.as_str()).collect::<Vec<_>>();
        assert_eq!(ids("auto"), ["{7-ethernet}"], "carte physique avec passerelle d'abord");
        assert_eq!(ids("all"), ["{9-vpn}", "{5-wifi}", "{7-ethernet}"]);
        assert_eq!(ids("{5-wifi}"), ["{5-wifi}"]);
        assert!(ids("{1-ethernet-debranche}").is_empty(), "pas de bascule sur une autre carte");
        assert!(ids("{inconnue}").is_empty());

        let without_gateway = [adapter("{b}", IF_TYPE_WIFI, true, false), adapter("{a}", IF_TYPE_ETHERNET, true, false)];
        assert_eq!(select(&without_gateway, "auto")[0].id, "{a}", "à égalité, l'ordre des identifiants départage");
        let only_virtual = [adapter("{v}", 53, true, false)];
        assert_eq!(select(&only_virtual, "auto")[0].id, "{v}");
        assert!(select(&[], "auto").is_empty());
    }

    #[test]
    fn lecture_reelle_des_cartes_windows() {
        let adapters = os::adapters().expect("lecture des cartes Windows");
        assert!(!adapters.is_empty());
        assert!(adapters.iter().all(|a| a.id.starts_with('{') && a.id.ends_with('}')));
        let mut monitor = NetworkMonitor::default();
        let first = monitor.poll("all");
        assert_eq!(first.elapsed, 0.0);
        std::thread::sleep(std::time::Duration::from_millis(60));
        let second = monitor.poll("all");
        assert!(second.elapsed > 0.05 && second.elapsed < 5.0);
        assert!(second.down.is_finite() && second.down >= 0.0 && second.up.is_finite() && second.up >= 0.0);
        assert_ne!(monitor.status, "Initialisation…");
    }
}
