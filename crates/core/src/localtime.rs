//! Wall-clock time in the player's own time zone, for dates shown with their
//! time of day (a release list: some games publish several versions a day).
//! The system's own zone rules (`localtime_r`, Windows' time zone), so
//! daylight saving time is right for every date; UTC where they fail.

/// Year, month, day, hour and minute of Unix time `t`, in local time.
pub fn local(t: i64) -> (i64, u32, u32, u32, u32) {
    sys(t).unwrap_or_else(|| utc(t))
}

/// The same in UTC.
pub fn utc(t: i64) -> (i64, u32, u32, u32, u32) {
    let days = t.div_euclid(86_400);
    let secs = t.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    (y, m as u32, d as u32, (secs / 3600) as u32, (secs % 3600 / 60) as u32)
}

/// Unix time of an RFC 3339 UTC time (`2026-12-24T16:44:00Z`, seconds and
/// fractions optional); `None` for anything else.
pub fn parse_utc(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() < 16 || b[4] != b'-' || b[7] != b'-' || b[10] != b'T' || b[13] != b':' {
        return None;
    }
    let n = |r: std::ops::Range<usize>| s.get(r)?.parse::<i64>().ok();
    let (y, m, d, h, mi) = (n(0..4)?, n(5..7)?, n(8..10)?, n(11..13)?, n(14..16)?);
    let sec = if b.get(16) == Some(&b':') { n(17..19)? } else { 0 };
    let rest = s.get(16..)?.trim_start_matches(|c: char| c == ':' || c == '.' || c.is_ascii_digit());
    if !matches!(rest, "Z" | "z" | "+00:00" | "") || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    // Days from civil (the inverse of `utc`).
    let (yy, mm) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let era = yy.div_euclid(400);
    let yoe = yy - era * 400;
    let doy = (153 * mm + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + h * 3600 + mi * 60 + sec)
}

#[cfg(unix)]
fn sys(t: i64) -> Option<(i64, u32, u32, u32, u32)> {
    // The type is localtime_r's own (naming `time_t` is deprecated on musl).
    let tt = t.try_into().ok()?;
    // SAFETY: localtime_r only writes the tm it is given.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&tt, &mut tm) }.is_null() {
        return None;
    }
    Some((tm.tm_year as i64 + 1900, tm.tm_mon as u32 + 1, tm.tm_mday as u32, tm.tm_hour as u32, tm.tm_min as u32))
}

#[cfg(windows)]
fn sys(t: i64) -> Option<(i64, u32, u32, u32, u32)> {
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::System::Time::SystemTimeToTzSpecificLocalTime;
    let (y, m, d, h, mi) = utc(t);
    let u = SYSTEMTIME {
        wYear: u16::try_from(y).ok()?,
        wMonth: m as u16,
        wDayOfWeek: 0,
        wDay: d as u16,
        wHour: h as u16,
        wMinute: mi as u16,
        wSecond: 0,
        wMilliseconds: 0,
    };
    // SAFETY: plain structs; a null zone means the system's current one.
    let mut l: SYSTEMTIME = unsafe { std::mem::zeroed() };
    if unsafe { SystemTimeToTzSpecificLocalTime(std::ptr::null(), &u, &mut l) } == 0 {
        return None;
    }
    Some((l.wYear as i64, l.wMonth as u32, l.wDay as u32, l.wHour as u32, l.wMinute as u32))
}

#[cfg(not(any(unix, windows)))]
fn sys(_t: i64) -> Option<(i64, u32, u32, u32, u32)> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_round_trips() {
        let t = parse_utc("2026-12-24T16:44:09Z").unwrap();
        assert_eq!(utc(t), (2026, 12, 24, 16, 44));
        assert_eq!(parse_utc("2026-12-24T16:44:09.123+00:00"), Some(t));
        assert_eq!(parse_utc("2024-02-29T00:00Z").map(utc), Some((2024, 2, 29, 0, 0)));
        assert_eq!(parse_utc("2026-12-24"), None);
        assert_eq!(parse_utc("2026-12-24T16:44:09+02:00"), None, "only UTC");
        let (y, ..) = local(t);
        assert!((2026..=2026).contains(&y));
    }
}
