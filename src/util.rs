//! Pure helpers (no Win32 calls) so they can be unit-tested on the build host.

/// Convert a Windows FILETIME (100ns ticks since 1601-01-01 UTC) to dd/mm/yyyy.
pub fn filetime_to_date(ft: u64) -> String {
    const TICKS_PER_DAY: u64 = 86_400 * 10_000_000;
    // 11644473600 seconds between 1601-01-01 and 1970-01-01
    const UNIX_EPOCH_DAYS: i64 = 134_774;
    if ft == 0 {
        return String::new();
    }
    let days = (ft / TICKS_PER_DAY) as i64 - UNIX_EPOCH_DAYS;
    civil_from_days(days)
}

fn civil_from_days(days_since_unix: i64) -> String {
    let z = days_since_unix + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 }; // [1, 12]
    let y = if m <= 2 { y + 1 } else { y };
    format!("{:02}/{:02}/{}", d, m, y)
}

/// Normalize the registry "DriverDate" string ("6-21-2006") to dd/mm/yyyy.
pub fn normalize_date(raw: &str) -> String {
    let parts: Vec<&str> = raw.split('-').collect();
    if parts.len() == 3 {
        if let (Ok(m), Ok(d), Ok(y)) = (
            parts[0].trim().parse::<u32>(),
            parts[1].trim().parse::<u32>(),
            parts[2].trim().parse::<u32>(),
        ) {
            if (1..=12).contains(&m) && (1..=31).contains(&d) && y > 1900 {
                return format!("{:02}/{:02}/{}", d, m, y);
            }
        }
    }
    raw.to_string()
}

/// Bilingual status text for a Windows device problem code (CM_Get_DevNode_Status).
pub fn status_text(problem: Option<u32>) -> String {
    match problem {
        None => "سليم / OK".to_string(),
        Some(p) => format!("محتاج تدخل / Needs attention ({})", p),
    }
}

/// Human readable reason for a device problem code, bilingual.
pub fn problem_reason(code: u32) -> &'static str {
    match code {
        1 => "مش متظبط / Device not configured",
        3 => "الذاكرة مش كفاية / Out of memory",
        10 => "مش قادر يبدأ / Device cannot start",
        12 => "موارد مش كفاية / Not enough resources",
        14 => "محتاج إعادة تشغيل / Restart required",
        18 => "يعيد تثبيت الدرايفر / Reinstall the drivers",
        19 => "مشكلة في الريجستري / Registry problem",
        21 => "ويندوز بيشيله / Windows is removing the device",
        22 => "متوقف / Disabled",
        24 => "مش موجود / Device not present",
        28 => "الدرايفر مش متثبت / Drivers not installed",
        31 => "مش قادر يحمّل الدرايفر / Cannot load the drivers",
        32 => "خدمة الدرايفر متوقفة / Driver service disabled",
        37 => "الدرايفر فشل في التهيئة / Driver failed to initialize",
        39 => "الدرايفر تالف / Driver corrupt or missing",
        43 => "الدرايفر بلّغ عن فشل / Driver reported failure",
        52 => "درايفر غير موقّع / Unsigned driver blocked",
        _ => "محتاج تدخل / Needs attention",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filetime_epochs() {
        // 1970-01-01
        assert_eq!(filetime_to_date(116_444_736_000_000_000), "01/01/1970");
        // 2006-06-21 00:00 UTC
        assert_eq!(filetime_to_date(127_953_216_000_000_000), "21/06/2006");
        // 2026-12-28 00:00 UTC
        assert_eq!(filetime_to_date(134_428_896_000_000_000), "28/12/2026");
        // a few hours into a day must not shift the date
        assert_eq!(filetime_to_date(134_428_896_000_000_000 + 76_800_000_000), "28/12/2026");
        assert_eq!(filetime_to_date(0), "");
    }

    #[test]
    fn dates_normalize() {
        assert_eq!(normalize_date("6-21-2006"), "21/06/2006");
        assert_eq!(normalize_date("1-2-2015"), "02/01/2015");
        assert_eq!(normalize_date("junk"), "junk");
    }

    #[test]
    fn statuses() {
        assert_eq!(status_text(None), "سليم / OK");
        assert!(status_text(Some(28)).contains("28"));
        assert!(problem_reason(28).contains("28") == false);
    }
}
