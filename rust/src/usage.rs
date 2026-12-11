//! Consommation : volumes reçus et envoyés par heure ou par jour, lus dans l'historique SQLite
//! par une connexion en lecture seule. Calculs repris de `Usage.cs`. Les heures passées viennent
//! des totaux par heure de la base, l'heure en cours des mesures (`Database::usage`).

use crate::history::{Database, Total};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Day,
    Week,
    Month,
    Quarter,
    Year,
}

pub const VIEWS: [View; 5] = [View::Day, View::Week, View::Month, View::Quarter, View::Year];

impl View {
    /// Nombre de barres : heures pour 24 h, mois du calendrier local pour 12 mois, jours sinon.
    pub fn count(self) -> usize {
        match self {
            View::Day => 24,
            View::Week => 7,
            View::Month => 30,
            View::Quarter => 90,
            View::Year => 12,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            View::Day => "24 h",
            View::Week => "7 j",
            View::Month => "30 j",
            View::Quarter => "90 j",
            View::Year => "12 mois",
        }
    }

    pub fn index(self) -> usize {
        VIEWS.iter().position(|view| *view == self).unwrap_or(0)
    }

    /// Nom de la période sur la ligne de commande (`--usage-view`).
    pub fn named(name: &str) -> Option<View> {
        ["day", "week", "month", "quarter", "year"].iter().position(|known| *known == name).map(|index| VIEWS[index])
    }
}

const HOUR_MS: i64 = 3_600_000;
const DAY_MS: i64 = 24 * HOUR_MS;

/// Date et heure civiles, sans fuseau.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Civil {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
}

impl Civil {
    /// Jours depuis le 1er janvier 1970 (calendrier grégorien).
    fn days(&self) -> i64 {
        let year = self.year as i64 - (self.month <= 2) as i64;
        let era = year.div_euclid(400);
        let year_of_era = year - era * 400;
        let month = self.month as i64;
        let day_of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + self.day as i64 - 1;
        era * 146_097 + year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year - 719_468
    }

    fn from_days(days: i64) -> Civil {
        let shifted = days + 719_468;
        let era = shifted.div_euclid(146_097);
        let day_of_era = shifted - era * 146_097;
        let year_of_era = (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
        let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let month_index = (5 * day_of_year + 2) / 153;
        let month = if month_index < 10 { month_index + 3 } else { month_index - 9 };
        Civil {
            year: (year_of_era + era * 400 + (month <= 2) as i64) as i32,
            month: month as u32,
            day: (day_of_year - (153 * month_index + 2) / 5 + 1) as u32,
            hour: 0,
            minute: 0,
        }
    }

    /// Millisecondes depuis l'époque Unix si cette date était en UTC.
    pub fn as_utc_ms(&self) -> i64 {
        self.days() * DAY_MS + self.hour as i64 * HOUR_MS + self.minute as i64 * 60_000
    }

    pub fn from_utc_ms(milliseconds: i64) -> Civil {
        let rest = milliseconds.rem_euclid(DAY_MS);
        Civil { hour: (rest / HOUR_MS) as u32, minute: (rest % HOUR_MS / 60_000) as u32, ..Civil::from_days(milliseconds.div_euclid(DAY_MS)) }
    }

    /// Minuit, `days` jours plus tard (ou plus tôt).
    pub fn midnight_plus(&self, days: i64) -> Civil {
        Civil::from_days(self.days() + days)
    }

    /// Premier jour du mois, à minuit, `months` mois plus tard (ou plus tôt).
    pub fn month_plus(&self, months: i64) -> Civil {
        let index = self.year as i64 * 12 + self.month as i64 - 1 + months;
        Civil { year: index.div_euclid(12) as i32, month: index.rem_euclid(12) as u32 + 1, day: 1, hour: 0, minute: 0 }
    }

    /// 0 = dimanche, comme `SYSTEMTIME`.
    pub fn weekday(&self) -> u32 {
        (self.days() + 4).rem_euclid(7) as u32
    }
}

/// Passage entre l'heure UTC et l'heure locale, heure d'été comprise.
pub trait Zone {
    fn local(&self, utc_ms: i64) -> Civil;
    fn utc(&self, local: Civil) -> i64;
}

/// Fuseau de l'utilisateur Windows.
pub struct WindowsZone;

impl Zone for WindowsZone {
    fn local(&self, utc_ms: i64) -> Civil {
        os::convert(Civil::from_utc_ms(utc_ms), false)
    }

    fn utc(&self, local: Civil) -> i64 {
        os::convert(local, true).as_utc_ms()
    }
}

/// Heures, jours ou mois du calendrier local, du plus ancien au plus récent ; le dernier contient « maintenant ».
pub fn ranges(view: View, now_ms: i64, zone: &dyn Zone) -> Vec<(i64, i64)> {
    let local = zone.local(now_ms);
    let count = view.count() as i64;
    if view == View::Day {
        // Pas d'une heure écoulée depuis l'heure locale en cours : un changement d'heure ne fusionne ni ne saute de barre.
        let hour = zone.utc(Civil { minute: 0, ..local });
        (0..count).map(|i| (hour + (i - count + 1) * HOUR_MS, hour + (i - count + 2) * HOUR_MS)).collect()
    } else if view == View::Year {
        // Mois entiers du calendrier : le mois en cours et les onze précédents.
        (0..count).map(|i| (zone.utc(local.month_plus(i - count + 1)), zone.utc(local.month_plus(i - count + 2)))).collect()
    } else {
        (0..count).map(|i| (zone.utc(local.midnight_plus(i - count + 1)), zone.utc(local.midnight_plus(i - count + 2)))).collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bucket {
    pub start: i64,
    pub end: i64,
    pub total: Total,
}

#[derive(Clone, Debug)]
pub struct Report {
    pub view: View,
    /// Instant de la lecture, en millisecondes UTC.
    pub time: i64,
    pub buckets: Vec<Bucket>,
    pub today: Total,
    pub week: Total,
    pub month: Total,
    pub error: Option<String>,
    pub load_milliseconds: f64,
}

impl Report {
    /// Total de la période affichée.
    pub fn period(&self) -> Total {
        let mut total = Total::default();
        for bucket in &self.buckets {
            total.add(&bucket.total);
        }
        total
    }
}

fn empty(view: View, now_ms: i64, zone: &dyn Zone, error: Option<String>) -> Report {
    let buckets = ranges(view, now_ms, zone).into_iter().map(|(start, end)| Bucket { start, end, total: Total::default() }).collect();
    Report { view, time: now_ms, buckets, today: Total::default(), week: Total::default(), month: Total::default(), error, load_milliseconds: 0.0 }
}

pub fn unavailable(view: View, now_ms: i64, zone: &dyn Zone, error: &str) -> Report {
    empty(view, now_ms, zone, Some(error.to_string()))
}

/// Lit les volumes d'une période ; à appeler hors du fil d'interface. Base absente : période vide.
pub fn load(path: &Path, view: View, now_ms: i64, zone: &dyn Zone) -> Report {
    if !path.is_file() {
        return empty(view, now_ms, zone, None);
    }
    let watch = std::time::Instant::now();
    let bars = ranges(view, now_ms, zone);
    let today = zone.local(now_ms);
    let tomorrow = zone.utc(today.midnight_plus(1));
    // Aujourd'hui, 7 derniers jours, 30 derniers jours : jours du calendrier local, aujourd'hui compris.
    let mut wanted: Vec<(i64, i64)> = [1, 7, 30].iter().map(|days| (zone.utc(today.midnight_plus(1 - days)), tomorrow)).collect();
    wanted.extend(&bars);
    match Database::open_read_only(path).and_then(|database| database.usage(&wanted, now_ms)) {
        Ok(totals) => Report {
            view,
            time: now_ms,
            buckets: bars.iter().zip(&totals[3..]).map(|(&(start, end), &total)| Bucket { start, end, total }).collect(),
            today: totals[0],
            week: totals[1],
            month: totals[2],
            error: None,
            load_milliseconds: watch.elapsed().as_secs_f64() * 1000.0,
        },
        Err(error) => empty(view, now_ms, zone, Some(error)),
    }
}

/// Données d'exemple reproductibles pour les captures de documentation, identiques à celles de
/// la version C# ; jamais mêlées à de vraies mesures.
pub fn demo(view: View, now_ms: i64, zone: &dyn Zone) -> Report {
    let buckets = ranges(view, now_ms, zone)
        .into_iter()
        .enumerate()
        .map(|(i, (start, end))| {
            // Une heure, un jour, ou la durée du mois.
            let hours = match view {
                View::Day => 1.0,
                View::Year => ((end - start) / HOUR_MS) as f64,
                _ => 24.0,
            };
            let wave = 0.35 + 0.65 * ((i as f64 * 1.37 + view.index() as f64).sin() * 0.5 + 0.5).powi(2);
            let received = wave * hours * 190e6;
            let sent = received * (0.08 + 0.1 * ((i as f64 * 2.1).sin() * 0.5 + 0.5));
            let total = Total { received, sent, peak_down: 2.5e6 + wave * 9e6, peak_up: 3e5 + wave * 9e5, seconds: hours * 3600.0, samples: (hours * 3600.0) as i64 };
            Bucket { start, end, total }
        })
        .collect();
    let scale = |days: f64| Total { received: days * 2.9e9, sent: days * 0.33e9, peak_down: 11.4e6, peak_up: 1.2e6, seconds: days * 86_400.0, samples: (days * 86_400.0) as i64 };
    Report { view, time: now_ms, buckets, today: scale(0.6), week: scale(6.6), month: scale(29.6), error: None, load_milliseconds: 0.0 }
}

/// Haut de l'axe des volumes : une valeur ronde dont les quarts le sont aussi (6 → 1,5 / 3 / 4,5).
pub fn axis_ceiling(value: f64) -> f64 {
    let value = value.max(1000.0) * 1.05;
    let power = 10f64.powf(value.log10().floor());
    [1.0, 1.2, 1.6, 2.0, 2.4, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0].iter().map(|step| step * power).find(|ceiling| *ceiling >= value).unwrap_or(10.0 * power)
}

/// Nom d'une barre : court sous l'axe, complet dans le détail du survol.
pub fn label(bucket: &Bucket, view: View, full: bool, zone: &dyn Zone) -> String {
    let start = zone.local(bucket.start);
    match (view, full) {
        (View::Day, false) => format!("{:02} h", start.hour),
        (View::Day, true) => format!("{}, {:02} h – {:02} h", os::format_date(start, "dddd d MMMM"), start.hour, zone.local(bucket.end).hour),
        (View::Year, false) => os::format_date(start, "MMM"),
        (View::Year, true) => os::format_date(start, "MMMM yyyy"),
        (_, true) => os::format_date(start, "dddd d MMMM yyyy"),
        (View::Week, false) => os::format_date(start, "ddd dd"),
        _ => format!("{:02}/{:02}", start.day, start.month),
    }
}

/// Instant au format ISO 8601 avec le décalage local, comme le format « O » de .NET.
pub fn iso(utc_ms: i64, zone: &dyn Zone) -> String {
    let minute = utc_ms - utc_ms.rem_euclid(60_000);
    let offset = zone.local(minute).as_utc_ms() - minute;
    let local = Civil::from_utc_ms(utc_ms + offset);
    let (seconds, fraction) = (utc_ms.rem_euclid(60_000) / 1000, utc_ms.rem_euclid(1000) * 10_000);
    let (sign, minutes) = (if offset < 0 { '-' } else { '+' }, offset.abs() / 60_000);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{seconds:02}.{fraction:07}{sign}{:02}:{:02}",
        local.year,
        local.month,
        local.day,
        local.hour,
        local.minute,
        minutes / 60,
        minutes % 60
    )
}

/// Une ligne par heure, par jour ou par mois : volumes en octets, pics en octets par seconde.
pub fn csv(report: &Report, zone: &dyn Zone) -> String {
    let mut csv = String::from("debut;fin;reception_octets;envoi_octets;pic_reception_octets_par_seconde;pic_envoi_octets_par_seconde;duree_mesuree_secondes;mesures\r\n");
    for bucket in &report.buckets {
        let total = &bucket.total;
        csv.push_str(&format!(
            "{};{};{:.0};{:.0};{:.3};{:.3};{:.3};{}\r\n",
            iso(bucket.start, zone),
            iso(bucket.end, zone),
            total.received,
            total.sent,
            total.peak_down,
            total.peak_up,
            total.seconds,
            total.samples
        ));
    }
    csv
}

/// Heure locale et noms de jours et de mois de l'utilisateur Windows.
mod os {
    use super::Civil;
    use crate::gdip::wide;
    use windows::Win32::Foundation::SYSTEMTIME;
    use windows::Win32::Globalization::{ENUM_DATE_FORMATS_FLAGS, GetDateFormatEx};
    use windows::Win32::System::Time::{SystemTimeToTzSpecificLocalTime, TzSpecificLocalTimeToSystemTime};
    use windows::core::PCWSTR;

    fn system_time(civil: Civil) -> SYSTEMTIME {
        SYSTEMTIME {
            wYear: civil.year as u16,
            wMonth: civil.month as u16,
            wDayOfWeek: civil.weekday() as u16,
            wDay: civil.day as u16,
            wHour: civil.hour as u16,
            wMinute: civil.minute as u16,
            ..Default::default()
        }
    }

    /// UTC vers heure locale, ou l'inverse, avec les règles d'heure d'été de la date donnée.
    /// En cas d'échec, la date est rendue telle quelle.
    pub fn convert(civil: Civil, to_utc: bool) -> Civil {
        let (from, mut to) = (system_time(civil), SYSTEMTIME::default());
        let done = unsafe { if to_utc { TzSpecificLocalTimeToSystemTime(None, &from, &mut to) } else { SystemTimeToTzSpecificLocalTime(None, &from, &mut to) } };
        if done.is_err() {
            return civil;
        }
        Civil { year: to.wYear as i32, month: to.wMonth as u32, day: to.wDay as u32, hour: to.wHour as u32, minute: to.wMinute as u32 }
    }

    /// Date mise en forme dans la langue de l'utilisateur (« jeudi 10 décembre 2026 »).
    pub fn format_date(civil: Civil, pattern: &str) -> String {
        let (time, pattern) = (system_time(civil), wide(pattern));
        let mut buffer = [0u16; 96];
        let length = unsafe { GetDateFormatEx(PCWSTR::null(), ENUM_DATE_FORMATS_FLAGS(0), Some(&time), PCWSTR(pattern.as_ptr()), Some(&mut buffer), PCWSTR::null()) };
        String::from_utf16_lossy(&buffer[..(length - 1).max(0) as usize])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fuseau d'essai : UTC+1, puis UTC+2 à partir d'un instant donné (passage à l'heure d'été).
    struct TestZone {
        summer_from: i64,
    }

    impl Zone for TestZone {
        fn local(&self, utc_ms: i64) -> Civil {
            Civil::from_utc_ms(utc_ms + if utc_ms >= self.summer_from { 2 } else { 1 } * HOUR_MS)
        }

        fn utc(&self, local: Civil) -> i64 {
            let winter = local.as_utc_ms() - HOUR_MS;
            if winter >= self.summer_from { winter - HOUR_MS } else { winter }
        }
    }

    const WINTER: TestZone = TestZone { summer_from: i64::MAX };

    fn civil(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> Civil {
        Civil { year, month, day, hour, minute }
    }

    #[test]
    fn calendrier() {
        assert_eq!(civil(1970, 1, 1, 0, 0).as_utc_ms(), 0);
        assert_eq!(civil(2026, 12, 10, 14, 30).as_utc_ms(), 1_796_913_000_000);
        for date in [civil(2024, 2, 29, 23, 59), civil(2026, 12, 31, 0, 0), civil(1969, 12, 31, 12, 0), civil(2000, 3, 1, 6, 5)] {
            assert_eq!(Civil::from_utc_ms(date.as_utc_ms()), date);
        }
        assert_eq!(civil(2024, 2, 28, 15, 0).midnight_plus(2), civil(2024, 3, 1, 0, 0));
        assert_eq!(civil(2026, 1, 1, 0, 0).midnight_plus(-1), civil(2025, 12, 31, 0, 0));
        assert_eq!(civil(2026, 12, 10, 0, 0).weekday(), 4, "le 10 décembre 2026 est un jeudi");
    }

    #[test]
    fn periodes_en_heures_et_en_jours() {
        // Le 10 décembre 2026 à 14 h 30, heure locale (UTC+1).
        let now = civil(2026, 12, 10, 13, 30).as_utc_ms();
        let day = ranges(View::Day, now, &WINTER);
        assert_eq!(day.len(), 24);
        assert_eq!(*day.last().unwrap(), (civil(2026, 12, 10, 13, 0).as_utc_ms(), civil(2026, 12, 10, 14, 0).as_utc_ms()));
        assert_eq!(day[0].0, civil(2026, 12, 9, 14, 0).as_utc_ms());
        assert!(day.windows(2).all(|pair| pair[0].1 == pair[1].0 && pair[0].1 - pair[0].0 == HOUR_MS));

        let week = ranges(View::Week, now, &WINTER);
        assert_eq!(week.len(), 7);
        // Jours du calendrier local : de minuit à minuit, heure locale.
        assert_eq!(*week.last().unwrap(), (civil(2026, 12, 9, 23, 0).as_utc_ms(), civil(2026, 12, 10, 23, 0).as_utc_ms()));
        assert_eq!(week[0].0, civil(2026, 12, 3, 23, 0).as_utc_ms());
        assert_eq!(ranges(View::Month, now, &WINTER).len(), 30);
        let quarter = ranges(View::Quarter, now, &WINTER);
        assert_eq!((quarter.len(), quarter[0].0), (90, civil(2026, 9, 11, 23, 0).as_utc_ms()));

        // 12 mois : mois entiers du calendrier local, le mois en cours en dernier, année précédente comprise.
        let year = ranges(View::Year, now, &WINTER);
        assert_eq!(year.len(), 12);
        assert_eq!(year[0].0, civil(2025, 12, 31, 23, 0).as_utc_ms(), "1er janvier 2026, heure locale");
        assert_eq!(*year.last().unwrap(), (civil(2026, 11, 30, 23, 0).as_utc_ms(), civil(2026, 12, 31, 23, 0).as_utc_ms()));
        assert!(year.windows(2).all(|pair| pair[0].1 == pair[1].0), "mois contigus");
        assert_eq!(year.iter().map(|(start, end)| (end - start) / DAY_MS).collect::<Vec<_>>(), [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]);
        let february = ranges(View::Year, civil(2024, 2, 29, 12, 0).as_utc_ms(), &WINTER);
        assert_eq!((WINTER.local(february[0].0), WINTER.local(february[11].0)), (civil(2023, 3, 1, 0, 0), civil(2024, 2, 1, 0, 0)));
        assert_eq!((View::named("year"), View::Year.index(), View::Year.title()), (Some(View::Year), 4, "12 mois"));
        assert_eq!((civil(2026, 1, 31, 9, 5).month_plus(1), civil(2026, 1, 15, 0, 0).month_plus(-13)), (civil(2026, 2, 1, 0, 0), civil(2024, 12, 1, 0, 0)));
    }

    #[test]
    fn changement_d_heure() {
        // Passage à l'heure d'été le 29 mars 2026 à 1 h UTC : ce jour local ne dure que 23 heures.
        let zone = TestZone { summer_from: civil(2026, 3, 29, 1, 0).as_utc_ms() };
        let now = civil(2026, 3, 30, 10, 0).as_utc_ms();
        let week = ranges(View::Week, now, &zone);
        let lengths: Vec<i64> = week.iter().map(|(start, end)| (end - start) / HOUR_MS).collect();
        assert_eq!(lengths, [24, 24, 24, 24, 24, 23, 24]);
        assert!(week.windows(2).all(|pair| pair[0].1 == pair[1].0), "jours contigus");
        // En heures, aucune barre n'est fusionnée ni sautée.
        let day = ranges(View::Day, civil(2026, 3, 29, 3, 30).as_utc_ms(), &zone);
        assert!(day.windows(2).all(|pair| pair[0].1 == pair[1].0 && pair[0].1 - pair[0].0 == HOUR_MS));
        let hours: Vec<u32> = day[20..].iter().map(|(start, _)| zone.local(*start).hour).collect();
        assert_eq!(hours, [1, 3, 4, 5], "l'heure locale 2 h n'existe pas ce jour-là");
    }

    #[test]
    fn jours_locaux_lus_dans_les_totaux_par_heure() {
        use crate::history::{HistoryRow, Writer};
        use crate::monitor::Sample;
        let folder = std::env::temp_dir().join(format!("minidebit-rust-test-{}-consommation", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let path = folder.join("traffic.sqlite");
        // Passage à l'heure d'été le 29 mars 2026 à 1 h UTC ; une mesure de 1 000 octets par heure, à la demie.
        let zone = TestZone { summer_from: civil(2026, 3, 29, 1, 0).as_utc_ms() };
        let (first, now) = (civil(2026, 3, 20, 0, 30).as_utc_ms(), civil(2026, 3, 30, 10, 0).as_utc_ms());
        let rows: Vec<HistoryRow> = (0..)
            .map(|hour| first + hour * HOUR_MS)
            .take_while(|time| *time < now)
            .map(|time| HistoryRow {
                sample: Sample { time: time as f64 / 1000.0, down: 1_000.0, up: 10.0, elapsed: 1.0, received: 1_000.0, sent: 10.0 },
                adapter_id: "{a}".into(),
                adapter_name: "Carte".into(),
                interval_ms: 1000,
            })
            .collect();
        let mut writer = Writer::open(&path, "s").unwrap();
        writer.insert(&rows).unwrap();
        let all = load(&path, View::Week, now, &zone);
        // Les mesures de plus de deux heures sont purgées : les jours passés ne viennent plus que des totaux.
        writer.prune(now - 2 * HOUR_MS, 0).unwrap();
        drop(writer);
        let report = load(&path, View::Week, now, &zone);
        assert_eq!(report.error, None);
        // Le jour du changement d'heure ne compte que 23 heures ; aujourd'hui, de minuit local à maintenant.
        assert_eq!(report.buckets.iter().map(|bucket| bucket.total.samples).collect::<Vec<_>>(), [24, 24, 24, 24, 24, 23, 12]);
        assert_eq!(report.buckets[5].total.received, 23_000.0);
        assert_eq!((report.today.samples, report.week.samples, report.month.samples), (12, 155, 250));
        assert_eq!(report.month.samples as usize, rows.len(), "30 jours : tout ce qui a été mesuré, au-delà des mesures gardées");
        // Mêmes totaux qu'avant la purge, barre par barre.
        assert_eq!(report.buckets, all.buckets);
        assert_eq!((report.today, report.week, report.month), (all.today, all.week, all.month));
        assert_eq!(load(&path, View::Quarter, now, &zone).period().samples, 250);
        // 12 mois : tout est en mars 2026, dont le changement d'heure ; les onze mois précédents sont vides.
        let year = load(&path, View::Year, now, &zone);
        assert_eq!(year.buckets.iter().map(|bucket| bucket.total.samples).collect::<Vec<_>>(), [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 250]);
        assert_eq!((zone.local(year.buckets[11].start), zone.local(year.buckets[11].end)), (civil(2026, 3, 1, 0, 0), civil(2026, 4, 1, 0, 0)));
        assert_eq!((year.buckets[11].end - year.buckets[11].start) / HOUR_MS, 31 * 24 - 1, "mars compte une heure de moins");
        // 24 h : l'heure en cours vient de commencer, sa mesure de la demie n'existe pas encore.
        assert_eq!(load(&path, View::Day, now, &zone).period().samples, 23);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn echelle_des_volumes() {
        assert_eq!(axis_ceiling(0.0), 1_200.0);
        assert_eq!(axis_ceiling(5.5e9), 6e9);
        assert_eq!(axis_ceiling(1.0e9), 1.2e9);
        assert_eq!(axis_ceiling(9.6e6), 1.2e7);
        assert_eq!(axis_ceiling(7.0e6), 8e6);
    }

    #[test]
    fn donnees_d_exemple_et_total_de_la_periode() {
        let now = civil(2026, 12, 10, 13, 30).as_utc_ms();
        let report = demo(View::Month, now, &WINTER);
        assert_eq!(report.buckets.len(), 30);
        let period = report.period();
        assert_eq!(period.samples, 30 * 86_400);
        assert!((period.received - report.buckets.iter().map(|b| b.total.received).sum::<f64>()).abs() < 1.0);
        assert_eq!(period.peak_down, report.buckets.iter().map(|b| b.total.peak_down).fold(0.0, f64::max));
        // Mêmes valeurs que la version C# pour la première barre : onde de 0,35 + 0,65 × (sin(2) × 0,5 + 0,5)².
        let wave = 0.35 + 0.65 * (2f64.sin() * 0.5 + 0.5).powi(2);
        assert_eq!(report.buckets[0].total.received, wave * 24.0 * 190e6);
        assert_eq!(demo(View::Day, now, &WINTER).buckets[0].total.seconds, 3600.0);
        let year = demo(View::Year, now, &WINTER);
        assert_eq!((year.buckets.len(), year.buckets[0].total.seconds, year.buckets[1].total.seconds), (12, 31.0 * 86_400.0, 28.0 * 86_400.0));
        assert_eq!(report.today.received, 0.6 * 2.9e9);
    }

    #[test]
    fn noms_des_barres_et_csv() {
        let now = civil(2026, 12, 10, 13, 30).as_utc_ms();
        let mut report = unavailable(View::Day, now, &WINTER, "essai");
        assert_eq!(report.error.as_deref(), Some("essai"));
        assert_eq!(label(&report.buckets[23], View::Day, false, &WINTER), "14 h");
        assert!(label(&report.buckets[23], View::Day, true, &WINTER).ends_with(", 14 h – 15 h"));
        let week = unavailable(View::Month, now, &WINTER, "essai");
        assert_eq!(label(&week.buckets[29], View::Month, false, &WINTER), "10/12");
        assert!(label(&week.buckets[29], View::Month, true, &WINTER).contains("2026"));
        let year = unavailable(View::Year, now, &WINTER, "essai");
        assert!(!label(&year.buckets[11], View::Year, false, &WINTER).is_empty());
        assert!(label(&year.buckets[0], View::Year, true, &WINTER).ends_with("2026") && !label(&year.buckets[0], View::Year, true, &WINTER).contains(" 1 "));

        report.buckets.truncate(1);
        report.buckets[0].total = Total { received: 1_234_567.0, sent: 890.0, peak_down: 1_500.5, peak_up: 12.25, seconds: 3_599.5, samples: 3_600 };
        assert_eq!(
            csv(&report, &WINTER),
            "debut;fin;reception_octets;envoi_octets;pic_reception_octets_par_seconde;pic_envoi_octets_par_seconde;duree_mesuree_secondes;mesures\r\n\
             2026-12-09T15:00:00.0000000+01:00;2026-12-09T16:00:00.0000000+01:00;1234567;890;1500.500;12.250;3599.500;3600\r\n"
        );
    }

    #[test]
    fn heure_locale_de_windows() {
        // Aller-retour par le fuseau réel de l'utilisateur, à midi (hors de tout changement d'heure).
        let noon = civil(2026, 6, 15, 12, 0);
        assert_eq!(WindowsZone.local(WindowsZone.utc(noon)), noon);
        let ranges = ranges(View::Week, WindowsZone.utc(noon), &WindowsZone);
        assert!(ranges.windows(2).all(|pair| pair[0].1 == pair[1].0));
        assert_eq!(WindowsZone.local(ranges[6].0), civil(2026, 6, 15, 0, 0));
        assert!(!super::os::format_date(noon, "dddd d MMMM yyyy").is_empty());
    }
}
