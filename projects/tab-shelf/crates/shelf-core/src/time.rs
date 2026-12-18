//! Timestamps. The shelf stores every time as UTC text in one fixed shape,
//! `YYYY-MM-DDTHH:MM:SS.mmmZ`, so string order equals time order. (The
//! workers-rs D1 type enum holds integers as `i32`, which can't fit Unix
//! milliseconds.)

const MS_PER_DAY: i64 = 86_400_000;

/// Formats Unix milliseconds as `YYYY-MM-DDTHH:MM:SS.mmmZ` (UTC).
///
/// Matches JavaScript's `Date.prototype.toISOString` for years 0000 to 9999.
pub fn iso_from_millis(ms: i64) -> String {
    let (year, month, day) = civil_from_days(ms.div_euclid(MS_PER_DAY));
    let ms_of_day = ms.rem_euclid(MS_PER_DAY);
    let hour = ms_of_day / 3_600_000;
    let minute = ms_of_day / 60_000 % 60;
    let second = ms_of_day / 1000 % 60;
    let milli = ms_of_day % 1000;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{milli:03}Z")
}

/// Returns true if `s` has the shelf's fixed timestamp shape.
///
/// Checks the shape only (digits and separators in the right places), not
/// whether the date exists.
pub fn is_iso_millis(s: &str) -> bool {
    const SHAPE: &[u8; 24] = b"dddd-dd-ddTdd:dd:dd.dddZ";
    s.len() == SHAPE.len()
        && s.bytes().zip(SHAPE.iter()).all(|(c, &want)| match want {
            b'd' => c.is_ascii_digit(),
            other => c == other,
        })
}

/// Parses the shelf's timestamp shape back to Unix milliseconds.
///
/// Returns `None` for text [`is_iso_millis`] rejects and for dates or times
/// that don't exist (`2026-02-30`, `25:00`).
pub fn millis_from_iso(s: &str) -> Option<i64> {
    if !is_iso_millis(s) {
        return None;
    }
    let num = |from: usize, to: usize| -> Option<i64> { s.get(from..to)?.parse().ok() };
    let (year, month, day) = (num(0, 4)?, num(5, 7)?, num(8, 10)?);
    let (hour, minute, second, milli) = (num(11, 13)?, num(14, 16)?, num(17, 19)?, num(20, 23)?);
    if !(1..=12).contains(&month) || hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let days = days_from_civil(year, month, day);
    // A day past the month's end rolls over; the round trip catches it.
    if civil_from_days(days) != (year, month, day) {
        return None;
    }
    Some(days * MS_PER_DAY + ((hour * 60 + minute) * 60 + second) * 1000 + milli)
}

/// How long ago `then_ms` was, as of `now_ms`: `just now`, `5 minutes ago`,
/// `3 weeks ago`. A time in the future (a client clock running ahead) counts
/// as `just now`.
pub fn relative_age(then_ms: i64, now_ms: i64) -> String {
    const MINUTE: i64 = 60;
    const HOUR: i64 = 60 * MINUTE;
    const DAY: i64 = 24 * HOUR;
    let secs = (now_ms - then_ms).max(0) / 1000;
    let (n, unit) = match secs {
        s if s < MINUTE => return "just now".to_owned(),
        s if s < HOUR => (s / MINUTE, "minute"),
        s if s < DAY => (s / HOUR, "hour"),
        s if s < 7 * DAY => (s / DAY, "day"),
        s if s < 30 * DAY => (s / (7 * DAY), "week"),
        s if s < 365 * DAY => (s / (30 * DAY), "month"),
        s => (s / (365 * DAY), "year"),
    };
    match n {
        1 => format!("1 {unit} ago"),
        n => format!("{n} {unit}s ago"),
    }
}

/// Converts a proleptic Gregorian (year, month, day) to days since 1970-01-01.
// Howard Hinnant, "chrono-Compatible Low-Level Date Algorithms", days_from_civil.
// https://howardhinnant.github.io/date_algorithms.html#days_from_civil
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = year.rem_euclid(400);
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Converts days since 1970-01-01 to a proleptic Gregorian (year, month, day).
// Howard Hinnant, "chrono-Compatible Low-Level Date Algorithms", civil_from_days.
// https://howardhinnant.github.io/date_algorithms.html#civil_from_days
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_known_instants() {
        assert_eq!(iso_from_millis(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(
            iso_from_millis(1_700_000_000_000),
            "2023-11-14T22:13:20.000Z"
        );
        assert_eq!(iso_from_millis(951_782_400_000), "2000-02-29T00:00:00.000Z");
        assert_eq!(
            iso_from_millis(1_797_448_268_023),
            "2026-12-16T19:11:08.023Z"
        );
        assert_eq!(iso_from_millis(-1), "1969-12-31T23:59:59.999Z");
    }

    #[test]
    fn string_order_is_time_order() {
        let times = [0, 999, 1000, 86_399_999, 86_400_000, 1_797_448_268_023];
        let texts: Vec<String> = times.iter().map(|&t| iso_from_millis(t)).collect();
        assert!(texts.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn parses_what_it_formats() {
        for ms in [
            0,
            -1,
            951_782_400_000,
            1_797_448_268_023,
            253_402_300_799_999,
        ] {
            assert_eq!(millis_from_iso(&iso_from_millis(ms)), Some(ms));
        }
    }

    #[test]
    fn refuses_impossible_times() {
        assert_eq!(millis_from_iso("2026-02-29T00:00:00.000Z"), None);
        assert_eq!(millis_from_iso("2026-13-01T00:00:00.000Z"), None);
        assert_eq!(millis_from_iso("2026-12-16T24:00:00.000Z"), None);
        assert_eq!(millis_from_iso("2026-12-16"), None);
        assert!(millis_from_iso("2028-02-29T12:00:00.000Z").is_some());
    }

    #[test]
    fn describes_ages() {
        let now = 1_797_448_268_023;
        let ago = |secs: i64| relative_age(now - secs * 1000, now);
        assert_eq!(ago(-30), "just now");
        assert_eq!(ago(59), "just now");
        assert_eq!(ago(60), "1 minute ago");
        assert_eq!(ago(2 * 3600 + 5), "2 hours ago");
        assert_eq!(ago(86_400), "1 day ago");
        assert_eq!(ago(21 * 86_400), "3 weeks ago");
        assert_eq!(ago(65 * 86_400), "2 months ago");
        assert_eq!(ago(800 * 86_400), "2 years ago");
    }

    #[test]
    fn checks_shape() {
        assert!(is_iso_millis("2026-12-16T18:04:05.123Z"));
        assert!(!is_iso_millis("2026-12-16T18:04:05Z"));
        assert!(!is_iso_millis("2026-12-16 18:04:05.123Z"));
        assert!(!is_iso_millis("2026-12-16T18:04:05.123+00:00"));
        assert!(!is_iso_millis(""));
    }
}
