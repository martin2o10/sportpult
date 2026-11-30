//! Hintergrund-Scheduler: automatischer Pull als Default. Taeglich Sync (30d)
//! + Insights, woechentlich erweiterter Sync (90d) + Wochen-Digest.
//! Die Entscheidung, was wann laeuft, ist eine reine Funktion (testbar).

use chrono::{DateTime, Duration, Utc};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Job {
    DailySync,
    DailyInsights,
    WeeklyExtended,
    WeeklyDigest,
}

/// Welche Jobs bei einem Tick laufen. `last_daily`/`last_weekly` kommen aus app_meta.
pub fn plan(
    now: DateTime<Utc>,
    last_daily: Option<DateTime<Utc>>,
    last_weekly: Option<DateTime<Utc>>,
) -> Vec<Job> {
    let mut jobs = Vec::new();
    let daily_due = match last_daily {
        None => true,
        Some(t) => now.signed_duration_since(t) >= Duration::hours(24),
    };
    if daily_due {
        jobs.push(Job::DailySync);
        jobs.push(Job::DailyInsights);
    }
    let weekly_due = match last_weekly {
        None => true,
        Some(t) => now.signed_duration_since(t) >= Duration::days(7),
    };
    if weekly_due {
        jobs.push(Job::WeeklyExtended);
        jobs.push(Job::WeeklyDigest);
    }
    jobs
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn t(s: &str) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(
            s[0..4].parse().unwrap(),
            s[5..7].parse().unwrap(),
            s[8..10].parse().unwrap(),
            s[11..13].parse().unwrap(),
            s[14..16].parse().unwrap(),
            s[17..19].parse().unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn erster_tick_macht_alles() {
        let jobs = plan(t("2026-03-01T12:00:00Z"), None, None);
        assert!(jobs.contains(&Job::DailySync));
        assert!(jobs.contains(&Job::DailyInsights));
        assert!(jobs.contains(&Job::WeeklyExtended));
        assert!(jobs.contains(&Job::WeeklyDigest));
    }

    #[test]
    fn taeglich_nur_nach_24h_woechentlich_nur_nach_7_tagen() {
        let now = t("2026-03-08T12:00:00Z");
        let jobs = plan(now, Some(t("2026-03-07T13:00:00Z")), Some(t("2026-03-02T12:00:00Z")));
        assert!(!jobs.contains(&Job::DailySync), "23h seit letztem Lauf: noch nicht faellig");
        assert!(!jobs.contains(&Job::WeeklyExtended), "6 Tage: erst nach 7 Tagen faellig");
        assert!(!jobs.contains(&Job::WeeklyDigest));
        let jobs2 = plan(now, Some(t("2026-03-07T11:00:00Z")), Some(t("2026-03-01T11:00:00Z")));
        assert!(jobs2.contains(&Job::DailySync));
        assert!(jobs2.contains(&Job::WeeklyExtended));
        assert!(jobs2.contains(&Job::WeeklyDigest));
    }
}
