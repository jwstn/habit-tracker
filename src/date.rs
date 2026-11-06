//! Local date keys and the 16-week habit graph.
//!
//! Habit completions are civil dates (`jiff::civil::Date`), stored as local
//! `YYYY-MM-DD` keys. Todos carry epoch-millisecond timestamps, which are only
//! interpreted in a time zone when they are displayed or converted to a date.
//! All calendar arithmetic is DST-free; only "today" and the next local midnight
//! consult the system time zone.

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Span, Timestamp};

/// The trailing window the contribution graph renders, in weeks.
pub const GRAPH_WEEKS: usize = 16;

/// Everything that can go wrong while converting dates and timestamps.
#[derive(Debug, thiserror::Error)]
pub enum DateError {
    #[error("invalid date key {key:?}; expected YYYY-MM-DD")]
    InvalidDateKey { key: String },
    #[error(transparent)]
    Jiff(#[from] jiff::Error),
}

/// The local calendar date right now.
pub fn today_local() -> Date {
    Timestamp::now().to_zoned(TimeZone::system()).date()
}

/// Formats a civil date as a local `YYYY-MM-DD` key.
pub fn date_key(date: Date) -> String {
    date.to_string()
}

/// Parses a local `YYYY-MM-DD` key into a civil date.
pub fn parse_date_key(key: &str) -> Result<Date, DateError> {
    key.parse().map_err(|_| DateError::InvalidDateKey {
        key: key.to_owned(),
    })
}

/// The local calendar date at an epoch-millisecond instant.
pub fn local_date_at(ms: i64) -> Result<Date, DateError> {
    local_date_at_in(ms, &TimeZone::system())
}

fn local_date_at_in(ms: i64, tz: &TimeZone) -> Result<Date, DateError> {
    Ok(Timestamp::from_millisecond(ms)?.to_zoned(tz.clone()).date())
}

/// Formats an epoch-millisecond timestamp as a short date in the system zone.
pub fn format_completed_at(ms: i64) -> Result<String, DateError> {
    format_completed_at_in(ms, &TimeZone::system())
}

/// Formats an epoch-millisecond timestamp as a short date in `tz`, such as
/// `"Nov 6, 2026"`.
pub fn format_completed_at_in(ms: i64, tz: &TimeZone) -> Result<String, DateError> {
    let zoned = Timestamp::from_millisecond(ms)?.to_zoned(tz.clone());
    Ok(zoned.strftime("%b %-d, %Y").to_string())
}

/// One cell of the contribution graph.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GraphDay {
    pub date: Date,
    pub is_future: bool,
}

/// The contribution graph: [`GRAPH_WEEKS`] columns of seven days each.
pub type Graph = Vec<Vec<GraphDay>>;

/// Builds the trailing 16-week graph anchored at `today`.
///
/// Columns run Sunday through Saturday, oldest first, so the last column is the
/// week containing `today`. Days after `today` are marked [`GraphDay::is_future`].
pub fn build_graph(today: Date) -> Graph {
    let sunday_offset = i64::from(today.weekday().to_sunday_zero_offset());
    let sunday = today
        .checked_sub(Span::new().days(sunday_offset))
        .expect("a valid date within jiff's range");
    let start = sunday
        .checked_sub(Span::new().days(((GRAPH_WEEKS - 1) * 7) as i64))
        .expect("a valid date within jiff's range");

    (0..GRAPH_WEEKS)
        .map(|week| {
            (0..7)
                .map(|day| {
                    let date = start
                        .checked_add(Span::new().days((week * 7 + day) as i64))
                        .expect("a valid date within jiff's range");
                    GraphDay {
                        date,
                        is_future: date > today,
                    }
                })
                .collect()
        })
        .collect()
}

/// The epoch-millisecond instant of the next local midnight.
///
/// This is DST-safe: it finds the first instant of the next civil date in the
/// system zone rather than adding 24 hours to the current time.
pub fn next_local_midnight(now_ms: i64) -> Result<i64, DateError> {
    next_local_midnight_in(now_ms, &TimeZone::system())
}

fn next_local_midnight_in(now_ms: i64, tz: &TimeZone) -> Result<i64, DateError> {
    let today = Timestamp::from_millisecond(now_ms)?
        .to_zoned(tz.clone())
        .date();
    let tomorrow = today.tomorrow()?;
    let midnight = tomorrow.to_zoned(tz.clone())?;
    Ok(midnight.timestamp().as_millisecond())
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::Date;
    use jiff::tz::TimeZone;

    fn date(key: &str) -> Date {
        key.parse().expect("a valid date key")
    }

    fn ms(datetime: &str, tz: &TimeZone) -> i64 {
        datetime
            .parse::<jiff::civil::DateTime>()
            .expect("a valid civil datetime")
            .to_zoned(tz.clone())
            .expect("a valid zoned datetime")
            .timestamp()
            .as_millisecond()
    }

    #[test]
    fn graph_is_sixteen_weeks_of_seven_days() {
        let graph = build_graph(date("2026-07-26"));

        assert_eq!(graph.len(), GRAPH_WEEKS);
        assert_eq!(GRAPH_WEEKS, 16);
        for week in &graph {
            assert_eq!(week.len(), 7);
        }
    }

    #[test]
    fn graph_starts_on_sunday_sixteen_weeks_before_today() {
        let graph = build_graph(date("2026-07-26"));

        assert_eq!(graph[0][0].date, date("2026-04-12"));
        assert_eq!(graph[15][0].date, date("2026-07-26"));
        assert_eq!(graph[15][6].date, date("2026-08-01"));
    }

    #[test]
    fn graph_columns_start_on_sunday_and_are_contiguous() {
        let today = date("2026-07-27"); // a Monday
        let graph = build_graph(today);

        assert_eq!(graph[0][0].date, date("2026-04-12"));
        for (week_index, week) in graph.iter().enumerate() {
            assert_eq!(
                week[0].date.weekday(),
                jiff::civil::Weekday::Sunday,
                "week {week_index} must start on Sunday"
            );
            for (day_index, day) in week.iter().enumerate() {
                let offset = (week_index * 7 + day_index) as i64;
                let expected = date("2026-04-12")
                    .checked_add(jiff::Span::new().days(offset))
                    .unwrap();
                assert_eq!(day.date, expected);
            }
        }
    }

    #[test]
    fn graph_marks_only_days_after_today_as_future() {
        let today = date("2026-07-29"); // a Wednesday
        let graph = build_graph(today);

        let future: Vec<Date> = graph
            .iter()
            .flatten()
            .filter(|day| day.is_future)
            .map(|day| day.date)
            .collect();
        assert_eq!(
            future,
            [date("2026-07-30"), date("2026-07-31"), date("2026-08-01")]
        );

        assert!(graph.iter().flatten().any(|day| day.date == today));
        assert!(!graph[15][3].is_future);
    }

    #[test]
    fn date_key_round_trips_and_zero_pads() {
        let key = date_key(date("2026-07-26"));
        assert_eq!(key, "2026-07-26");
        assert_eq!(parse_date_key(&key).unwrap(), date("2026-07-26"));

        assert_eq!(date_key(date("2026-01-05")), "2026-01-05");
        assert_eq!(parse_date_key("2026-01-05").unwrap(), date("2026-01-05"));
    }

    #[test]
    fn leap_day_round_trips() {
        let leap_day = date("2024-02-29");

        assert_eq!(date_key(leap_day), "2024-02-29");
        assert_eq!(parse_date_key("2024-02-29").unwrap(), leap_day);
    }

    #[test]
    fn invalid_date_keys_are_rejected() {
        for key in ["2023-02-29", "2026-13-01", "not-a-date", ""] {
            assert!(
                matches!(parse_date_key(key), Err(DateError::InvalidDateKey { .. })),
                "{key:?} must be rejected"
            );
        }
    }

    #[test]
    fn completed_at_formats_as_a_short_utc_date() {
        let utc = TimeZone::UTC;

        assert_eq!(
            format_completed_at_in(1_793_966_400_000, &utc).unwrap(),
            "Nov 6, 2026"
        );
        assert_eq!(
            format_completed_at_in(1_798_156_800_000, &utc).unwrap(),
            "Dec 25, 2026"
        );
        assert_eq!(format_completed_at_in(0, &utc).unwrap(), "Jan 1, 1970");
    }

    #[test]
    fn completed_at_uses_the_system_zone_by_default() {
        let ms = 1_793_966_400_000;
        let expected = format_completed_at_in(ms, &TimeZone::system()).unwrap();

        assert_eq!(format_completed_at(ms).unwrap(), expected);
    }

    #[test]
    fn next_midnight_is_dst_safe_across_spring_forward() {
        let ny = TimeZone::get("America/New_York").unwrap();
        // Midnight on 2024-03-10 is EST; midnight on 2024-03-11 is EDT, so the
        // civil day is only 23 hours long.
        let now = ms("2024-03-10T00:00:00", &ny);

        let next = next_local_midnight_in(now, &ny).unwrap();

        assert_eq!(next, 1_710_129_600_000);
        assert_eq!(next - now, 23 * 60 * 60 * 1_000);
    }

    #[test]
    fn next_midnight_is_dst_safe_across_fall_back() {
        let ny = TimeZone::get("America/New_York").unwrap();
        // Midnight on 2024-11-03 is EDT; midnight on 2024-11-04 is EST, so the
        // civil day is 25 hours long.
        let now = ms("2024-11-03T00:00:00", &ny);

        let next = next_local_midnight_in(now, &ny).unwrap();

        assert_eq!(next, 1_730_696_400_000);
        assert_eq!(next - now, 25 * 60 * 60 * 1_000);
    }

    #[test]
    fn next_midnight_is_the_start_of_the_next_calendar_day() {
        let ny = TimeZone::get("America/New_York").unwrap();
        let now = ms("2024-06-01T12:00:00", &ny);

        let next = next_local_midnight_in(now, &ny).unwrap();

        assert_eq!(next, 1_717_300_800_000);
        assert_eq!(local_date_at_in(next, &ny).unwrap(), date("2024-06-02"));
    }

    #[test]
    fn local_date_at_uses_the_given_zone() {
        let utc = TimeZone::UTC;
        let ny = TimeZone::get("America/New_York").unwrap();

        assert_eq!(local_date_at_in(0, &utc).unwrap(), date("1970-01-01"));
        assert_eq!(
            local_date_at_in(1_793_966_400_000, &utc).unwrap(),
            date("2026-11-06")
        );
        // 2026-11-06T02:00Z is still the previous evening in New York.
        assert_eq!(
            local_date_at_in(1_793_930_400_000, &ny).unwrap(),
            date("2026-11-05")
        );
    }

    #[test]
    fn local_date_at_uses_the_system_zone() {
        let system = TimeZone::system();

        assert_eq!(
            local_date_at(0).unwrap(),
            local_date_at_in(0, &system).unwrap()
        );
    }

    #[test]
    fn today_local_matches_the_system_clock() {
        let today = today_local();
        let now = jiff::Timestamp::now();
        let expected = local_date_at_in(now.as_millisecond(), &TimeZone::system()).unwrap();

        assert!(
            today == expected || today == expected.tomorrow().unwrap(),
            "today_local returned {today}, expected {expected}"
        );
    }
}
