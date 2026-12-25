//! Passive Turkey (UTC+3) Knight Online event schedule monitor (BDW / JR / FT).
//!
//! Computes exact TR local time from UTC `GetSystemTime() + 180 min` without
//! touching the game client or injecting any input.

use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KoEvent {
    pub name: &'static str,
    pub hour: u16,
    pub minute: u16,
}

impl KoEvent {
    pub fn total_minutes(self) -> i32 {
        (self.hour as i32) * 60 + (self.minute as i32)
    }
}

/// Official Turkey (UTC+3) Knight Online BDW / JR / FT daily event schedule.
pub const TR_EVENTS: [KoEvent; 8] = [
    KoEvent { name: "BDW", hour: 2, minute: 0 },
    KoEvent { name: "FT", hour: 3, minute: 0 },
    KoEvent { name: "JR", hour: 7, minute: 40 },
    KoEvent { name: "BDW", hour: 13, minute: 0 },
    KoEvent { name: "BDW", hour: 19, minute: 0 },
    KoEvent { name: "FT", hour: 22, minute: 0 },
    KoEvent { name: "JR", hour: 22, minute: 40 },
    KoEvent { name: "BDW", hour: 23, minute: 0 },
];

#[derive(Clone, Debug)]
pub struct UpcomingEvent {
    pub name: &'static str,
    pub time_label: String,
    pub mins_left: i32,
}

#[derive(Clone, Debug, Default)]
pub struct EventScheduler {
    fired: HashSet<String>,
}

impl EventScheduler {
    /// Returns `(upcoming_summary, Option<(event_name, mins_before)>)` when a 5-min or 1-min alert fires.
    pub fn tick(&mut self, tr_day_id: u32, tr_minutes_of_day: i32) -> (UpcomingEvent, Option<(&'static str, i32)>) {
        let upcoming = next_event_from(tr_minutes_of_day);
        let mut alert = None;
        for ev in TR_EVENTS {
            let mut diff = ev.total_minutes() - tr_minutes_of_day;
            if diff < 0 {
                diff += 1440;
            }
            if matches!(diff, 1 | 5) {
                let key = format!("{tr_day_id}:{}:{:02}:{diff}", ev.name, ev.hour);
                if self.fired.insert(key) {
                    alert = Some((ev.name, diff));
                }
            }
        }
        if self.fired.len() > 48 {
            self.fired.clear();
        }
        (upcoming, alert)
    }
}

pub fn current_tr_time() -> (u32, i32, String) {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::SystemInformation::GetSystemTime;
        let utc = GetSystemTime();
        let total_utc_min = (utc.wHour as i32) * 60 + (utc.wMinute as i32);
        let tr_raw = total_utc_min + 180; // Fixed UTC+3 for Turkey Time
        let day_shift = if tr_raw >= 1440 { 1 } else { 0 };
        let tr_min = tr_raw % 1440;
        let tr_h = tr_min / 60;
        let tr_m = tr_min % 60;
        let day_id = (utc.wYear as u32) * 400 + (utc.wMonth as u32) * 32 + (utc.wDay as u32) + day_shift;
        (day_id, tr_min, format!("{tr_h:02}:{tr_m:02}"))
    }
    #[cfg(not(windows))]
    {
        (0, 0, "00:00".into())
    }
}

pub fn next_event_from(tr_minutes_of_day: i32) -> UpcomingEvent {
    let mut best: Option<(i32, KoEvent)> = None;
    for ev in TR_EVENTS {
        let mut diff = ev.total_minutes() - tr_minutes_of_day;
        if diff < 0 {
            diff += 1440;
        }
        if best.map(|(d, _)| diff < d).unwrap_or(true) {
            best = Some((diff, ev));
        }
    }
    let (mins_left, ev) = best.unwrap_or((0, TR_EVENTS[0]));
    UpcomingEvent {
        name: ev.name,
        time_label: format!("{:02}:{:02}", ev.hour, ev.minute),
        mins_left,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tr_event_alerts_fire_once_at_5_and_1_min() {
        let mut sched = EventScheduler::default();
        // 22:35 TR -> 5 min before 22:40 JR
        let (up5, alert5) = sched.tick(100, 22 * 60 + 35);
        assert_eq!(up5.name, "JR");
        assert_eq!(up5.mins_left, 5);
        assert_eq!(alert5, Some(("JR", 5)));
        // Calling again within the same minute does not double-fire
        let (_, dup5) = sched.tick(100, 22 * 60 + 35);
        assert_eq!(dup5, None);
        // 22:39 TR -> 1 min before JR
        let (_, alert1) = sched.tick(100, 22 * 60 + 39);
        assert_eq!(alert1, Some(("JR", 1)));
    }
}
