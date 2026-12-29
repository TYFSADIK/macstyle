// Sunrise and sunset, for Auto Dark, Night Shift and the dynamic wallpaper. The place comes from the
// computer's time zone (each zone in the time zone database has the coordinates of its main city),
// so no location service is asked.
use crate::sys;

#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub lat: f64,
    pub lon: f64,
}

/// The time zone's name: TZ, else where /etc/localtime points, else /etc/timezone.
pub fn zone_name() -> Option<String> {
    if let Ok(tz) = std::env::var("TZ") {
        let tz = tz.trim_start_matches(':');
        if tz.contains('/') && !tz.starts_with('/') {
            return Some(tz.to_string());
        }
    }
    if let Ok(target) = std::fs::read_link("/etc/localtime") {
        let s = target.to_string_lossy().into_owned();
        if let Some(i) = s.find("zoneinfo/") {
            return Some(s[i + 9..].to_string());
        }
    }
    let t = std::fs::read_to_string("/etc/timezone").unwrap_or_default();
    let t = t.trim();
    (!t.is_empty()).then(|| t.to_string())
}

/// "+4030-07400" style ISO 6709 coordinates (degrees and minutes, maybe seconds).
fn iso6709(s: &str) -> Option<Place> {
    let split = s[1..].find(['+', '-'])? + 1;
    let (a, b) = s.split_at(split);
    fn part(p: &str, deg_digits: usize) -> Option<f64> {
        let sign = if p.starts_with('-') { -1.0 } else { 1.0 };
        let d = &p[1..];
        let deg: f64 = d.get(..deg_digits)?.parse().ok()?;
        let min: f64 = d.get(deg_digits..deg_digits + 2)?.parse().ok()?;
        let sec: f64 = d.get(deg_digits + 2..deg_digits + 4).and_then(|x| x.parse().ok()).unwrap_or(0.0);
        Some(sign * (deg + min / 60.0 + sec / 3600.0))
    }
    Some(Place { lat: part(a, 2)?, lon: part(b, 3)? })
}

/// Where this computer is, roughly: its time zone's city; without one, the middle of its UTC offset.
pub fn place() -> Place {
    if let Some(zone) = zone_name() {
        for tab in ["/usr/share/zoneinfo/zone1970.tab", "/usr/share/zoneinfo/zone.tab", "/usr/share/zoneinfo/tzdata.zi"] {
            let text = std::fs::read_to_string(tab).unwrap_or_default();
            for line in text.lines().filter(|l| !l.starts_with('#')) {
                let cols: Vec<&str> = line.split('\t').collect();
                if cols.len() >= 3
                    && cols[2] == zone
                    && let Some(p) = iso6709(cols[1])
                {
                    return p;
                }
            }
        }
    }
    let off = sys::now().offset as f64 / 3600.0;
    Place { lat: 45.0, lon: off * 15.0 }
}

/// Sunrise and sunset of the local day that contains EPOCH, as epoch seconds (NOAA's formulas).
/// None for polar day or night.
pub fn rise_set(place: Place, epoch: i64) -> Option<(i64, i64)> {
    let t = sys::local(epoch);
    let midnight = t.midnight();
    let n = t.yday as f64 + 1.0;
    let gamma = 2.0 * std::f64::consts::PI / 365.0 * (n - 1.0 + 0.5);
    let eqtime = 229.18 * (0.000075 + 0.001868 * gamma.cos() - 0.032077 * gamma.sin() - 0.014615 * (2.0 * gamma).cos() - 0.040849 * (2.0 * gamma).sin());
    let decl = 0.006918 - 0.399912 * gamma.cos() + 0.070257 * gamma.sin() - 0.006758 * (2.0 * gamma).cos() + 0.000907 * (2.0 * gamma).sin()
        - 0.002697 * (3.0 * gamma).cos()
        + 0.00148 * (3.0 * gamma).sin();
    let lat = place.lat.to_radians();
    let zenith = 90.833f64.to_radians();
    let cos_ha = zenith.cos() / (lat.cos() * decl.cos()) - lat.tan() * decl.tan();
    if !(-1.0..=1.0).contains(&cos_ha) {
        return None;
    }
    let ha = cos_ha.acos().to_degrees();
    // minutes after UTC midnight
    let rise_utc = 720.0 - 4.0 * (place.lon + ha) - eqtime;
    let set_utc = 720.0 - 4.0 * (place.lon - ha) - eqtime;
    let utc_midnight = midnight + t.offset; // the UTC midnight of the same calendar date
    let rise = utc_midnight + (rise_utc * 60.0) as i64;
    let set = utc_midnight + (set_utc * 60.0) as i64;
    Some((rise, set))
}

/// Sunrise and sunset today, with 7:00 and 19:00 when the sun does not rise or set.
pub fn today(place: Place) -> (i64, i64) {
    let now = sys::now();
    rise_set(place, now.epoch).unwrap_or((now.midnight() + 7 * 3600, now.midnight() + 19 * 3600))
}

/// Is it night now (after sunset or before sunrise)?
pub fn is_night(place: Place) -> bool {
    let (rise, set) = today(place);
    let now = sys::now_epoch();
    now < rise || now >= set
}

/// The period now: "YYYY-MM-DD day" or "YYYY-MM-DD night" (night counts to the date it started).
pub fn period(place: Place) -> String {
    let now = sys::now();
    let (rise, set) = today(place);
    let (date, part) = if now.epoch < rise {
        (sys::local(now.epoch - 86400), "night")
    } else if now.epoch >= set {
        (now, "night")
    } else {
        (now, "day")
    };
    format!("{:04}-{:02}-{:02} {part}", date.year, date.month, date.day)
}

pub fn hours(epoch: i64) -> f64 {
    let t = sys::local(epoch);
    t.hour as f64 + t.minute as f64 / 60.0
}

pub fn hhmm(epoch: i64) -> String {
    let t = sys::local(epoch);
    format!("{:02}:{:02}", t.hour, t.minute)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn coordinates() {
        let p = iso6709("+404251-0740023").unwrap();
        assert!((p.lat - 40.714).abs() < 0.01 && (p.lon + 74.006).abs() < 0.01);
        let p = iso6709("+5130-00008").unwrap();
        assert!((p.lat - 51.5).abs() < 0.01 && (p.lon + 0.133).abs() < 0.01);
    }
    #[test]
    fn day_is_shorter_in_winter_up_north() {
        // 2026-12-21 and 2026-06-21 at noon UTC, London
        let london = Place { lat: 51.5, lon: -0.13 };
        let (r1, s1) = rise_set(london, 1798459200).unwrap();
        let (r2, s2) = rise_set(london, 1782043200).unwrap();
        assert!(s1 - r1 < 9 * 3600 && s2 - r2 > 16 * 3600);
    }
}
