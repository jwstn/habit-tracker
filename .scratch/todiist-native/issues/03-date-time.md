# Local date and midnight rollover

Type: research
Status: resolved
Blocked by:

## Question

Which date/time approach should the app use? Cover:

- choosing between `chrono`, `time`, `jiff`, or std for local `YYYY-MM-DD` keys, epoch-millis timestamps, and display formatting
- computing the 16-week Sunday–Saturday graph anchored to local today, with future days inert
- scheduling a midnight refresh in Rune without busy-looping, and handling focus/visibility changes
- DST and timezone edge cases
- making “today” injectable for deterministic headless tests
- whether the web app's `dateKey`/`buildGraph` logic can be ported directly

Cite primary sources and the todoist `src/date.ts` behavior.

## Answer

Use `jiff` 0.2 (pinned) for all calendar/time-zone work: `civil::Date` for local `YYYY-MM-DD` keys and graph math, `Zoned`/`TimeZone::system()` for the local day and DST, `Timestamp` for epoch millis, and `strftime` for display. Store dates as TEXT keys and timestamps as INTEGER millis; convert at the SQLite boundary.

Build the graph from `today: Date`: `sunday = today - today.weekday().to_sunday_zero_offset()`, `start = sunday - 15*7 days`, then 16×7 `Date::checked_add(Span::new().days(n))`; `is_future = date > today`. Render future cells inert and reject future toggles in the update path.

Inject `Clock::{System, Fixed(i64)}` in state; Rune's `Env` has no clock, and `Runtime::new` accepts a fixed-clock state for headless tests. In `AppSpec::poll`, read the wall clock, recompute `today`, rebuild only when it changes, and return that bool. Arm one `tx.wake_after` to `today.tomorrow()?.to_zoned(tz)` (DST-safe); keep the target in state so poll never adds a deadline per frame. On `App::on_focus(true)`, clear that target and refresh.

Rune's `LocalTime::at(epoch_ms)` is the zero-crate fallback for local fields, but it has no date math or next-midnight API. Avoid `time` (optional, fallible local offset; no tzdb) and prefer jiff over `chrono`'s global `Local`; std alone cannot do local dates.

Full findings and citations: [research/03-date-time.md](../research/03-date-time.md)
