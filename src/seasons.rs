//! Local wall-clock + Stardew-style season mapping (zero-dependency native FFI).
//!
//! Real-world months map onto the four in-game seasons so the UI can dress itself
//! up for spring / summer / fall / winter without any extra crates.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Season {
    Spring,
    Summer,
    Fall,
    Winter,
}

impl Season {
    pub fn from_month(month: u32) -> Self {
        match month {
            3..=5 => Self::Spring,
            6..=8 => Self::Summer,
            9..=11 => Self::Fall,
            _ => Self::Winter,
        }
    }

    pub fn label(self) -> &'static str {
        use crate::i18n::tr;
        match self {
            Self::Spring => tr("春季", "春季", "Spring"),
            Self::Summer => tr("夏季", "夏季", "Summer"),
            Self::Fall => tr("秋季", "秋季", "Fall"),
            Self::Winter => tr("冬季", "冬季", "Winter"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LocalStamp {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    /// 0 = Sunday … 6 = Saturday
    pub weekday: u32,
    pub hour: u32,
    pub minute: u32,
}

impl LocalStamp {
    pub fn season(&self) -> Season {
        Season::from_month(self.month)
    }

    pub fn weekday_label(&self) -> &'static str {
        use crate::i18n::tr;
        match self.weekday % 7 {
            0 => tr("周日", "週日", "Sun."),
            1 => tr("周一", "週一", "Mon."),
            2 => tr("周二", "週二", "Tue."),
            3 => tr("周三", "週三", "Wed."),
            4 => tr("周四", "週四", "Thu."),
            5 => tr("周五", "週五", "Fri."),
            _ => tr("周六", "週六", "Sat."),
        }
    }

    /// Fractional hour of day (e.g. 14.5 = 14:30).
    pub fn hour_f(&self) -> f32 {
        self.hour as f32 + self.minute as f32 / 60.0
    }
}

/// Current season (cheap; safe to call every frame).
pub fn current_season() -> Season {
    local_now().season()
}

#[cfg(unix)]
pub fn local_now() -> LocalStamp {
    use std::os::raw::{c_char, c_int, c_long};

    #[repr(C)]
    struct Tm {
        tm_sec: c_int,
        tm_min: c_int,
        tm_hour: c_int,
        tm_mday: c_int,
        tm_mon: c_int,
        tm_year: c_int,
        tm_wday: c_int,
        tm_yday: c_int,
        tm_isdst: c_int,
        tm_gmtoff: c_long,
        tm_zone: *const c_char,
    }

    extern "C" {
        fn localtime_r(t: *const i64, out: *mut Tm) -> *mut Tm;
    }

    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let mut tm = Tm {
        tm_sec: 0,
        tm_min: 0,
        tm_hour: 0,
        tm_mday: 1,
        tm_mon: 0,
        tm_year: 70,
        tm_wday: 4,
        tm_yday: 0,
        tm_isdst: 0,
        tm_gmtoff: 0,
        tm_zone: std::ptr::null(),
    };
    // SAFETY: `secs` and `tm` are valid for the duration of the call; localtime_r is re-entrant.
    let ok = unsafe { !localtime_r(&secs, &mut tm).is_null() };
    if !ok {
        return utc_fallback(secs);
    }
    LocalStamp {
        year: tm.tm_year + 1900,
        month: (tm.tm_mon + 1).clamp(1, 12) as u32,
        day: tm.tm_mday.clamp(1, 31) as u32,
        weekday: tm.tm_wday.clamp(0, 6) as u32,
        hour: tm.tm_hour.clamp(0, 23) as u32,
        minute: tm.tm_min.clamp(0, 59) as u32,
    }
}

#[cfg(windows)]
pub fn local_now() -> LocalStamp {
    #[repr(C)]
    struct SystemTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        millis: u16,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetLocalTime(out: *mut SystemTime);
    }

    let mut st = SystemTime {
        year: 1970,
        month: 1,
        day_of_week: 4,
        day: 1,
        hour: 0,
        minute: 0,
        second: 0,
        millis: 0,
    };
    // SAFETY: `st` is a valid, writable SYSTEMTIME-layout struct.
    unsafe { GetLocalTime(&mut st) };
    LocalStamp {
        year: st.year as i32,
        month: (st.month as u32).clamp(1, 12),
        day: (st.day as u32).clamp(1, 31),
        weekday: (st.day_of_week as u32) % 7,
        hour: (st.hour as u32).min(23),
        minute: (st.minute as u32).min(59),
    }
}

#[cfg(not(any(unix, windows)))]
pub fn local_now() -> LocalStamp {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    utc_fallback(secs)
}

/// Civil-from-days (Howard Hinnant) UTC conversion, used only if the OS call fails.
#[allow(dead_code)]
fn utc_fallback(secs: i64) -> LocalStamp {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = (yoe + era * 400 + if month <= 2 { 1 } else { 0 }) as i32;
    LocalStamp {
        year,
        month,
        day,
        weekday: (days + 4).rem_euclid(7) as u32,
        hour: (rem / 3600) as u32,
        minute: ((rem % 3600) / 60) as u32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn month_maps_to_season() {
        assert_eq!(Season::from_month(1), Season::Winter);
        assert_eq!(Season::from_month(3), Season::Spring);
        assert_eq!(Season::from_month(7), Season::Summer);
        assert_eq!(Season::from_month(10), Season::Fall);
        assert_eq!(Season::from_month(12), Season::Winter);
    }

    #[test]
    fn utc_fallback_known_dates() {
        // 2000-03-01 00:00:00 UTC was a Wednesday
        let s = utc_fallback(951_868_800);
        assert_eq!((s.year, s.month, s.day, s.weekday), (2000, 3, 1, 3));
        // 1970-01-01 was a Thursday
        let e = utc_fallback(0);
        assert_eq!((e.year, e.month, e.day, e.weekday), (1970, 1, 1, 4));
    }

    #[test]
    fn local_now_is_sane() {
        let n = local_now();
        assert!(n.year >= 2020 && (1..=12).contains(&n.month) && (1..=31).contains(&n.day));
    }
}
