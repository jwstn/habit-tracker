# Local date and midnight rollover

Research for ticket [`issues/03-date-time.md`](../issues/03-date-time.md).

- Rune pinned at `d03349e25189ce1edc8c26ada6bf6d4aac72c826` (`/tmp/opencode/rune`).
- Foldkit source of truth: `/home/jw/Code/todiist` (commit `cd2fa27`).
- Target app: `/home/jw/Code/rune-native-app` (not modified).
- Date-time crate under evaluation: `jiff` 0.2.39 (docs.rs, 2026-11-02).

## Decision

**Use `jiff` 0.2 for all calendar and time-zone work**, with the types split along the
domain seam:

| Domain concept | Type | Storage |
| --- | --- | --- |
| Habit Completion / graph cell | `jiff::civil::Date` | SQLite `TEXT` `YYYY-MM-DD` |
| Todo `createdAt` / `completedAt` | `jiff::Timestamp` (or `i64` at the DB boundary) | SQLite `INTEGER` epoch millis |
| "Today" | `jiff::civil::Date` derived from the wall clock + system zone | not persisted |
| Next refresh instant | `jiff::Timestamp` held in app state | not persisted |

`jiff::civil::Date` is the right model for a Completion: it is a calendar date with no
time zone or instant, it validates itself (`2023-02-29` cannot be constructed), it implements
`Display`/`FromStr` as `YYYY-MM-DD`, and its arithmetic is DST-free by definition. `Zoned` is
used only where an instant must be interpreted in the user's zone, such as turning "now" into
a local date or finding the next local midnight.

Pin it like Rune:

```toml
jiff = "0.2"
```

The default features are appropriate for a desktop app: `std`, `tz-system` (read the OS
zone), `tzdb-zoneinfo` (read `/usr/share/zoneinfo` on Unix), and `tzdb-bundle-platform`
(embed a database on platforms without zoneinfo, notably Windows). See the
[feature list](https://docs.rs/crate/jiff/latest/features). Jiff's MSRV is 1.70, well below
this repo's Rust 1.99.1 ([README](https://github.com/BurntSushi/jiff#minimum-rust-version-policy)).

## What the Foldkit app does today

`/home/jw/Code/todiist/src/date.ts`:

- `GRAPH_WEEKS = 16` (`date.ts:4`).
- `dateKey(date)` reads the **local** fields via `getFullYear()`, `getMonth()`, `getDate()`
  and pads to `YYYY-MM-DD` (`date.ts:13-19`). It deliberately does not use
  `toISOString()`/UTC.
- `parseDateKey(key)` splits the string and builds `new Date(year, month - 1, day)`
  (`date.ts:21-25`). This is a **local-midnight instant**, not a civil date; it works for the
  current tests but is the one piece that should not be copied literally.
- `addDays(date, days)` uses `new Date(y, m, d + days)` (`date.ts:27-28`), i.e. calendar
  arithmetic that normalises month/year boundaries.
- `buildGraph(today)` parses `today`, backs up to Sunday with `getDay()` (0 = Sunday),
  backs up `(16 - 1) * 7` days, then emits 16 columns × 7 days; `isFuture` is
  `key > today` (`date.ts:35-47`). ISO date keys sort lexicographically, so the string
  comparison is valid.
- `formatDate(millis)` formats an epoch-millis timestamp with
  `toLocaleDateString('en-US', { year: 'numeric', month: 'short', day: 'numeric' })`
  (`date.ts:49-55`), e.g. `Nov 6, 2026`.

Where `today` comes from: the server builds `today: dateKey(new Date())` on each request
(`src/entry.server.ts:10-12`) and ships it in Flags (`src/main.ts:20-35`, `src/main.ts:74-81`).
The client therefore uses the **server's** local date, and the graph does not roll over while
a tab stays open (`/home/jw/Code/todiist/AGENTS.md:16`). That is the main behaviour the native
app must change: it owns the wall clock and must refresh at midnight and on focus.

Habit completions are stored as date-key strings (`src/domain.ts:5-10`); Todo
`createdAt`/`completedAt` are epoch millis (`src/domain.ts:12-20`); completion is
`Clock.currentTimeMillis` (`src/main.ts:234-244`). So the storage split above already matches
the web app.

## Rune's time, timer, and focus APIs

### Local time: `rune::LocalTime`

Rune re-exports `LocalTime` from `crates/rune/src/time.rs:1-10` and `crates/rune/src/lib.rs:309`.
Its module documentation is explicit about the model:

- It reads the OS time zone, with daylight saving and the offset at that instant
  (`crates/rune/src/time/local.rs:1-3`).
- `LocalTime::at(epoch_ms)` takes **milliseconds since 1970-01-01 UTC** and returns
  `year/month/day/hour/minute/second/offset` in the OS zone, using that instant's own DST
  rules (`local.rs:24-31`). On Unix it uses `localtime_r` (`local.rs:61-72`); on Windows the
  dynamic time zone API (`local.rs:74-102`).
- `LocalTime::at_offset(epoch_ms, offset)` is the deterministic variant "for stable output in
  tests and headless captures" (`local.rs:33-37`).

What Rune does **not** provide: a wall-clock epoch helper, weekday, date arithmetic, parsing,
formatting, or a way to turn a civil date back into an instant. `rune::time::Instant` is
re-exported (`time.rs:3-6`) but it is the monotonic clock, not the wall clock. So `LocalTime`
can answer "what local date is this epoch millis?" but not "what is the instant of the next
local midnight?" or "what date is 105 days before today?".

### `AppSpec::poll` and `Tx::wake_after`

- `AppSpec::poll` is `Option<fn(&mut S, f64, &mut Tx) -> bool>`, "called at the start of every
  frame with seconds since start (virtual when headless); true when state changed"
  (`crates/rune/src/tooling.rs:33-35`).
- `Tx::wake_after(Duration)` schedules the poll hook after an **unscaled** duration
  (`crates/rune/src/el/tx.rs:172-185`). Its doc says: every deadline due by a frame collapses
  into that frame's one poll; asking on every poll never adds polls; no timer thread is
  created; for debounce, keep the latest due time in app state and reschedule the remainder.
- The Rune README adds the operational details: equal deadlines coalesce, the shell sleeps
  until the earliest deadline without a timer thread, and a poll that asks for a wake each
  time costs one poll a frame, never more (`crates/rune/README.md:412-420`). It also says a
  due `wake_after` on a resting window runs `poll` first and **draws only if poll returns
  true** (`README.md:683-684`).
- In the frame loop, due deadlines are drained and `poll` runs with the logical clock
  (`crates/rune/src/runtime/frame.rs:415-430`). `wake_after` only schedules; it does not
  itself commit a view.

This is the intended non-busy-loop mechanism: compute one deadline, let the shell sleep, and
return `true` from `poll` only when the visible date actually changed.

### Focus and visibility

- `App::on_focus(fn(&mut S, bool, &mut Tx))` runs "once per native focus transition, including
  while hidden or occluded"; headless scripts deliver the same callback with
  `{"focus": false}` (`crates/rune/src/app.rs:222-226`).
- The runtime de-duplicates repeated notifications and calls the hook on a real transition
  (`crates/rune/src/runtime/frame.rs:48-57`).
- Native `WindowEvent::Focused` is delivered independently of drawable availability,
  including hide/occlusion (`crates/rune/src/window/events.rs:184-196`).
- Hidden, minimized, or fully covered windows still run updates, `poll`, `wake_after` timers,
  `on_close`, and queued input, but do not draw (`crates/rune/README.md:543-547`). So midnight
  refresh does not depend on the window being visible. There is no separate
  `on_visibility` hook; focus plus the timer is the available seam.
- `App::on_reopen` exists for macOS reopen (`app.rs:356-370`), but it is not a general
  visibility hook; focus is the portable one.

### Headless testing hooks

- `Env` contains only `system_dark` and `scale` (`crates/rune/src/runtime/cx.rs:5-16`); there
  is **no clock in the environment**, so the app must own its clock.
- `Runtime::new(state, view, viewport, env)` accepts a fully constructed state
  (`crates/rune/src/runtime.rs:797-798`); the target app's own test already uses this pattern
  (`src/main.rs:72-90`).
- Headless scripts parse `{"focus": true|false}` (`crates/rune/src/tooling/script.rs:24-26`)
  and dispatch it to `rt.window_focus(...)` at the script's virtual time
  (`crates/rune/src/tooling/headless.rs:237-249`). This is how the focus-refresh path can be
  exercised without a window.
- In headless runs, `poll` runs on each virtual frame, so a test can advance a fixed wall clock
  in state and call `rt.frame(dt)` to observe a rollover.

## Crate comparison

| Need | `jiff` 0.2 | `chrono` 0.4 | `time` 0.3 | `std` + Rune `LocalTime` |
| --- | --- | --- | --- | --- |
| Instant → local date | `Timestamp::to_zoned(TimeZone::system()).date()` | `Local::now().date_naive()` | `OffsetDateTime::now_local()` (feature `local-offset`, returns `Result`) | `LocalTime::at(ms)` |
| Epoch millis | `Timestamp::from_millisecond` / `as_millisecond` | `DateTime::from_timestamp_millis` / `timestamp_millis` | `OffsetDateTime::from_unix_timestamp*` | `SystemTime` |
| Civil date arithmetic | `Date::checked_add(Span::new().days(n))` | `NaiveDate::checked_add_days`/`succ_opt` | `Date + Duration` | hand-rolled |
| Next local midnight, DST-safe | `today.tomorrow()?.to_zoned(tz)`; `Zoned::start_of_day` handles midnight gaps | `Local.from_local_datetime(&midnight)` with `MappedLocalTime` ambiguity handling | no tzdb; `UtcOffset::local_offset_at` + iteration or `time-tz` | hand-rolled |
| Display formatting | `strftime("%b %-d, %Y")` | `format("%b %-d, %Y")` | `format_description` | manual month table |
| Time-zone database | system + bundled platform fallback | OS via `Local`; `chrono-tz` optional | none (fixed offsets only) | OS via `LocalTime` |
| Injectable clock | pass `Timestamp`/`Zoned` explicitly | pass `DateTime`/`NaiveDate`; `Local::now()` is global | pass `OffsetDateTime` | pass epoch millis |

### Why `jiff`

- It makes the civil/zoned distinction explicit, which matches this domain: a Completion is a
  `Date`, a Done timestamp is a `Timestamp`, and only "today"/"midnight" needs a `Zoned`.
- `Date::to_zoned` is documented to set the clock to midnight and to resolve ambiguity with
  `Disambiguation::Compatible`; the docs give the Havana example where midnight does not
  exist and the first instant is `01:00` on the same date
  ([`Date::to_zoned`](https://docs.rs/jiff/latest/jiff/civil/struct.Date.html#method.to_zoned)).
  `Zoned::start_of_day` documents the same edge and returns "the first instant of a day,
  which might not be midnight" ([`Zoned::start_of_day`](https://docs.rs/jiff/latest/jiff/struct.Zoned.html#method.start_of_day)).
- `Date` is `Copy + Eq + Ord + Hash`, `Display`/`FromStr` are `YYYY-MM-DD`, and `weekday()`
  exposes `to_sunday_zero_offset()` (0 = Sunday), exactly matching the web `getDay()`
  ([`Date`](https://docs.rs/jiff/latest/jiff/civil/struct.Date.html)).
- `Timestamp::from_millisecond`/`as_millisecond` cover the epoch-millis storage without a
  separate conversion ([`Timestamp`](https://docs.rs/jiff/latest/jiff/struct.Timestamp.html)).
- `TimeZone::system()` reads `TZ`, `/etc/localtime`, and `/usr/share/zoneinfo` on Unix, and
  maps Windows' dynamic zone to IANA; it falls back to `Etc/Unknown` (which behaves like UTC)
  with a warning if detection fails ([`TimeZone::system`](https://docs.rs/jiff/latest/jiff/tz/struct.TimeZone.html#method.system)).
- `strftime` supports `%b`, `%-d`, `%Y`, so `Nov 6, 2026` is a one-liner
  ([strtime specifiers](https://docs.rs/jiff/latest/jiff/fmt/strtime/index.html#conversion-specifications)).
  It is English-only, which matches the web app's hard-coded `en-US`; localization is out of
  scope.

### Why not `chrono`

Chrono is a viable runner-up: `Local::now()` and `NaiveDate` are mature, and
`DateTime::from_timestamp_millis`/`timestamp_millis` cover the millis boundary
([`DateTime`](https://docs.rs/chrono/latest/chrono/struct.DateTime.html),
[`Local`](https://docs.rs/chrono/latest/chrono/offset/struct.Local.html)). It loses on fit,
not on correctness: `Local` is a zero-sized global timescale, civil and zoned types are less
sharply separated, and the next-midnight path needs `Local.from_local_datetime(&midnight)`
plus explicit `MappedLocalTime` handling. Jiff's explicit `TimeZone` argument makes the
injectable-test story cleaner and its `Date`/`Zoned` split mirrors the domain more directly.

### Why not `time`

`time` has clean civil types, but local-time support is an optional `local-offset` feature and
`OffsetDateTime::now_local()` returns a `Result`; the crate has no time-zone database, only
offsets ([feature flags](https://docs.rs/time/latest/time/index.html#feature-flags),
[`OffsetDateTime::now_local`](https://docs.rs/time/latest/time/struct.OffsetDateTime.html#method.now_local),
[`UtcOffset::current_local_offset`](https://docs.rs/time/latest/time/struct.UtcOffset.html#method.current_local_offset)).
Finding the instant of the next local midnight across a DST transition would need iteration
over `local_offset_at` or a separate `time-tz` dependency. That is the wrong shape for a
desktop app whose core data is local calendar dates.

### Why not `std` alone

`SystemTime` gives epoch millis and `Duration`, but no calendar, weekday, local zone, or DST
rules ([`SystemTime`](https://doc.rust-lang.org/std/time/struct.SystemTime.html)). Rune's
`LocalTime` fills the instant→local-fields gap, but not date arithmetic or the reverse
conversion. A hand-rolled civil-date module is possible (Rune's own `LocalTime` uses Howard
Hinnant's `civil_from_days`, `crates/rune/src/time/local.rs:39-47`), but it is exactly the
kind of code that accumulates leap-year and month-boundary bugs. If the team rejects a new
dependency, `LocalTime::at` + a small, heavily tested `days_from_civil`/`civil_from_days`
module is the fallback; it is not the recommendation.

## Concrete API map

### 1. Local `YYYY-MM-DD` keys

```rust
use jiff::{civil::Date, tz::TimeZone, Timestamp, Zoned};

/// The local calendar date at an instant.
pub fn local_date(now_ms: i64, tz: &TimeZone) -> jiff::Result<Date> {
    Ok(Timestamp::from_millisecond(now_ms)?
        .to_zoned(tz.clone())
        .date())
}

/// SQLite boundary: TEXT -> Date.
pub fn parse_key(key: &str) -> jiff::Result<Date> {
    key.parse()
}

/// Date -> TEXT.
pub fn key(date: Date) -> String {
    date.to_string() // "YYYY-MM-DD"
}
```

`Zoned::date()` is the local date; `Timestamp` alone has no date. `Date`'s `Display` and
`FromStr` are the `YYYY-MM-DD` format, so no manual padding is needed
([`Date` parsing/printing](https://docs.rs/jiff/latest/jiff/civil/struct.Date.html#parsing-and-printing)).

Keep `Date` in the domain model and convert at the SQLite boundary. A `BTreeSet<Date>` or
`HashSet<Date>` for completions is typed, ordered, and hashable; it avoids the string
comparison the web app uses only because JavaScript has no date-key type.

### 2. Epoch-millis timestamps

```rust
use jiff::Timestamp;

pub fn now_ms() -> i64 {
    Timestamp::now().as_millisecond()
}

pub fn from_ms(ms: i64) -> jiff::Result<Timestamp> {
    Timestamp::from_millisecond(ms)
}
```

`Timestamp::now()` panics only if the system clock is outside jiff's supported range (or if
`SystemTime::now()` itself panics); if that matters, use
`Timestamp::try_from(std::time::SystemTime::now())`. `as_millisecond()`
truncates fractional milliseconds, which is fine for `createdAt`/`completedAt`
([`Timestamp::as_millisecond`](https://docs.rs/jiff/latest/jiff/struct.Timestamp.html#method.as_millisecond)).
At the DB boundary, store `i64`; convert to `Timestamp` only when displaying or comparing.

### 3. Display formatting

```rust
pub fn format_date(date: Date) -> String {
    date.strftime("%b %-d, %Y").to_string() // "Nov 6, 2026"
}

pub fn format_instant(ms: i64, tz: &TimeZone) -> jiff::Result<String> {
    Ok(Timestamp::from_millisecond(ms)?
        .to_zoned(tz.clone())
        .strftime("%b %-d, %Y")
        .to_string())
}
```

`%b` is the abbreviated month, `%-d` is the unpadded day, `%Y` is the four-digit year
([strtime](https://docs.rs/jiff/latest/jiff/fmt/strtime/index.html#conversion-specifications)).
This matches the current `en-US` output exactly. `strftime` panics through `Display` if a
directive requires a field the value does not have (for example `%Y` on a `Time`), so format a
`Date`/`Zoned`, not a `Time`.

### 4. The 16-week Sunday–Saturday graph

```rust
use jiff::{civil::Date, Span};

pub const GRAPH_WEEKS: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GraphDay {
    pub date: Date,
    pub is_future: bool,
}

pub type Week = [GraphDay; 7];

pub fn build_graph(today: Date) -> [Week; GRAPH_WEEKS] {
    let sunday = today
        .checked_sub(Span::new().days(i64::from(
            today.weekday().to_sunday_zero_offset(),
        )))
        .expect("date in range");
    let start = sunday
        .checked_sub(Span::new().days(((GRAPH_WEEKS - 1) * 7) as i64))
        .expect("date in range");

    std::array::from_fn(|w| {
        std::array::from_fn(|d| {
            let date = start
                .checked_add(Span::new().days((w * 7 + d) as i64))
                .expect("date in range");
            GraphDay { date, is_future: date > today }
        })
    })
}
```

- `to_sunday_zero_offset()` is 0 for Sunday through 6 for Saturday, exactly like
  `Date.getDay()` ([`Date::weekday`](https://docs.rs/jiff/latest/jiff/civil/struct.Date.html#method.weekday)).
- `Span::new().days(n)` is the builder form; `Date::checked_add`/`checked_sub` accept a `Span`
  and are pure civil arithmetic ("days are always 86,400 seconds long" on a `Date`)
  ([`Date` civil dates](https://docs.rs/jiff/latest/jiff/civil/struct.Date.html#civil-dates),
  [`Span::days`](https://docs.rs/jiff/latest/jiff/struct.Span.html#method.days)).
- `is_future = date > today` uses `Date: Ord`; no string comparison needed. If a string key is
  needed for the view, `date.to_string()` is already `YYYY-MM-DD`.
- The grid is 16 columns of 7, newest week last, and the current week's future days are the
  only future cells. This is the same shape as `buildGraph` (`todiist/src/date.ts:35-47`).
- Render a future cell inert: no handler, not focusable, muted fill, matching
  `dayCellView`'s future branch (`todiist/src/view.ts:214-216`). Also guard the update path so
  a future `Date` cannot toggle a completion even if a handler is reached.

### 5. Injectable "today" for tests

`Env` has no clock (`crates/rune/src/runtime/cx.rs:5-16`), so put the clock in app state:

```rust
#[derive(Clone, Copy, Debug)]
pub enum Clock {
    System,
    Fixed(i64), // epoch millis
}

impl Clock {
    pub fn now_ms(self) -> i64 {
        match self {
            Clock::System => jiff::Timestamp::now().as_millisecond(),
            Clock::Fixed(ms) => ms,
        }
    }
}
```

- Production state uses `Clock::System`; tests construct `State { clock: Clock::Fixed(ms), .. }`
  and pass it straight to `Runtime::new`, exactly as the starter test does
  (`src/main.rs:72-90`). No global override is needed.
- Keep the date logic pure: `build_graph(today: Date)` and
  `today_at(now_ms: i64, tz: &TimeZone)` can be unit-tested without Rune at all. Tests can use
  `jiff::civil::date(2026, 7, 26)` and `TimeZone::get("America/New_York")`.
- For a headless scene/story test, the fixed clock is part of the initial state; for a
  focus-transition test, use a `--script` event `{"focus": true}` after advancing the fixed
  clock in state.
- If a test needs to simulate a rollover, mutate `state.clock = Clock::Fixed(next_ms)` and call
  `rt.frame(dt)`; headless `poll` runs on each virtual frame
  (`crates/rune/src/tooling/headless.rs:237-249`, `runtime/frame.rs:415-430`).

### 6. Midnight and focus refresh, without busy-looping

Use one helper from both hooks:

```rust
use std::time::Duration;
use jiff::{civil::Date, tz::TimeZone, Timestamp};
use rune::Tx;

pub struct State {
    pub clock: Clock,
    pub today: Date,
    pub tz: TimeZone,                  // refreshed on focus / midnight, not per frame
    pub next_midnight_ms: Option<i64>, // last target we armed
    // habits, todos, ...
}

/// Recompute today and arm exactly one wake at the next local midnight.
/// Returns true only when the visible date changed.
fn refresh(s: &mut State, tx: &mut Tx) -> bool {
    let now_ms = s.clock.now_ms();

    // The OS zone can change while the app is hidden. Re-read it when the
    // armed midnight has arrived; focus also refreshes it.
    if s.next_midnight_ms.is_some_and(|target| now_ms >= target) {
        s.tz = TimeZone::system();
    }
    let tz = s.tz.clone();

    let Ok(today) = local_date(now_ms, &tz) else { return false };
    let changed = today != s.today;
    if changed {
        s.today = today;
        s.rebuild_graphs();
    }

    if let Ok(next) = today
        .tomorrow()
        .and_then(|d| d.to_zoned(tz))
    {
        let target = next.timestamp().as_millisecond();
        if s.next_midnight_ms != Some(target) {
            s.next_midnight_ms = Some(target);
            let delay_ms = (target - now_ms).max(1_000) as u64;
            tx.wake_after(Duration::from_millis(delay_ms));
        }
    }

    changed
}

fn poll(s: &mut State, _clock: f64, tx: &mut Tx) -> bool {
    refresh(s, tx)
}

fn on_focus(s: &mut State, focused: bool, tx: &mut Tx) {
    if focused {
        s.tz = TimeZone::system(); // the user may have changed the OS zone
        s.next_midnight_ms = None; // force a re-arm after sleep/resume
        refresh(s, tx);
    }
}
```

Why this is safe and not a busy loop:

- `Date::tomorrow()` is the next civil date; `Date::to_zoned(tz)` returns its first instant
  (midnight, or `01:00` where midnight is skipped). This is DST-safe; do **not** compute
  `now + 24h` or `86_400 - seconds_since_midnight`, because days can be 23 or 25 hours long
  ([`Date::to_zoned` ambiguity example](https://docs.rs/jiff/latest/jiff/civil/struct.Date.html#method.to_zoned),
  [`Span`: days are not always 24 hours](https://docs.rs/jiff/latest/jiff/struct.Span.html#days-are-not-always-24-hours)).
- `s.next_midnight_ms` prevents adding a new deadline on every frame. Without it, each poll
  would compute a slightly different `target - now` and insert another deadline into Rune's
  sorted wake list. The README explicitly recommends keeping the latest due time in state for
  debounce (`crates/rune/README.md:419-420`).
- The zone is cached in state (`tz: TimeZone::system()` at startup) and re-read only on focus
  or when the armed midnight arrives, so `TimeZone::system()` is not called every frame.
- `refresh` returns `changed`, not "I scheduled something". `poll` returning false means the
  resting window does not draw (`README.md:683-684`).
- `wake_after` creates no timer thread; the shell sleeps until the earliest deadline
  (`crates/rune/src/el/tx.rs:172-185`). One wake per midnight is the minimum possible.
- On focus gain, clear `next_midnight_ms` and refresh. This covers system sleep/resume (the
  monotonic `wake_after` may fire late), clock changes, and time-zone changes. Rune delivers
  focus even while hidden/occluded (`app.rs:222-226`, `window/events.rs:184-196`).
- The `.max(1_000)` guard avoids a zero-duration wake if the wall clock lands exactly on the
  target or moves backward. A 1 s retry is not a loop; it re-evaluates once.
- If `tomorrow()`/`to_zoned()` fails (only at jiff's min/max date boundaries, or if the system
  zone is unusable), the helper leaves the previous schedule alone rather than panicking. A
  production version can log and retry in an hour.

Optional hardening: a low-frequency heartbeat (for example every 60 s) catches a wall clock
that jumps backward without a focus transition. It costs one wake per minute and should be
debounced in state the same way. It is not required for the ticket's midnight/focus contract;
the exact-midnight timer plus focus is enough for v1.

### 7. What the app should not do

- Do not use `toISOString()`/UTC for date keys. A user in UTC-8 at 16:30 local is already on
  the next UTC date.
- Do not construct a local midnight with `Date::at(0,0,0,0).to_zoned(tz)` and assume it is the
  start of the day; in midnight-DST zones that instant may not exist. Use `Date::to_zoned`,
  which uses `Disambiguation::Compatible` and returns the first instant of the date.
- Do not add 86,400 seconds to an instant to advance a day. Use `Date` arithmetic or a `Span`
  with a `Zoned` reference.
- Do not use Rune's `poll` clock (`f64` seconds since start) as wall-clock time. It is
  monotonic and starts at 0; use `Clock::now_ms()` for the date. The `poll` clock is useful
  only for animation/debounce.
- Do not cache `TimeZone::system()` forever if the user can change the OS zone while the app
  runs; re-read it on focus and on each midnight refresh. `TimeZone` is cheap to clone
  ([`TimeZone`](https://docs.rs/jiff/latest/jiff/tz/struct.TimeZone.html#a-timezone-is-cheap-to-clone)).
- Do not store a `Zoned` in SQLite. Store the civil `Date` key and the epoch millis; `Zoned`
  is a runtime interpretation, not a stable persisted value.

## Porting `dateKey` / `buildGraph`: line-by-line

| Web (`src/date.ts`) | Native (`jiff`) | Notes |
| --- | --- | --- |
| `date.getFullYear()/getMonth()+1/getDate()` (`:14-18`) | `Zoned::date()` or `Timestamp::to_zoned(tz).date()` | Both read local fields; jiff returns a typed `Date` instead of formatting immediately. |
| `String(...).padStart(2, '0')` (`:16-17`) | `Date::to_string()` / `strftime("%F")` | `Display` already zero-pads. |
| `parseDateKey` → `new Date(y, m-1, d)` (`:21-25`) | `key.parse::<Date>()` | Do **not** port the local-midnight `Date`; use a civil date. |
| `addDays` → `new Date(y, m, d + days)` (`:27-28`) | `Date::checked_add(Span::new().days(n))` | Pure civil arithmetic; no DST. |
| `todayDate.getDay()` (`:37`) | `today.weekday().to_sunday_zero_offset()` | 0 = Sunday in both. |
| `start = sunday - 15*7` (`:38`) | `sunday.checked_sub(Span::new().days(105))` | Same window. |
| `Array.makeBy(16, ...)` × `Array.makeBy(7, ...)` (`:40-45`) | `std::array::from_fn` × 2 | 16 columns × 7 rows, newest last. |
| `isFuture: key > today` (`:44`) | `date > today` | Typed comparison; string comparison would also work for 4-digit years. |
| `formatDate` → `toLocaleDateString('en-US', ...)` (`:50-55`) | `date.strftime("%b %-d, %Y")` | Same `Nov 6, 2026` output; jiff is English-only, matching the hard-coded locale. |
| `today` from server Flags (`entry.server.ts:10-12`) | `today` in app state, refreshed by `poll`/`on_focus` | The native app must roll over; the web app does not (`AGENTS.md:16`). |

The algorithm ports directly. The two semantic changes are: (1) use a civil `Date`, not a
local-midnight instant, and (2) own "today" in state instead of receiving it once from the
server.

## DST and time-zone edge cases

1. **Local date is civil, not UTC.** Always convert an instant with the system zone before
   taking `.date()`. `Timestamp` has no date fields
   ([`Timestamp`](https://docs.rs/jiff/latest/jiff/struct.Timestamp.html)).
2. **Days are 23 or 25 hours.** `Date` arithmetic is DST-free; `Zoned` arithmetic with a
   `Span` of days is DST-aware. For the graph, use `Date`. For the next refresh, use
   `Date::tomorrow().to_zoned(tz)`, not `now + 24h`.
3. **Midnight can be skipped.** Havana on 2024-03-10 starts at `01:00`; São Paulo on
   2015-10-18 starts at `01:00` (jiff docs examples). `Date::to_zoned` resolves with
   `Disambiguation::Compatible` and keeps the civil date. A hand-rolled `now + 86_400s` would
   be an hour late or early.
4. **Midnight can be repeated.** In a fall-back transition at midnight, the first instant of
   the civil date is chosen by `Compatible`; the day is 25 hours long. The epoch-millis target
   difference captures that automatically.
5. **A whole civil date can be skipped** (for example Pacific/Apia 2011-12-30). `Date` can
   still represent it, and `tomorrow()` still advances the civil calendar; `to_zoned` returns
   the first representable instant of that date. The poll compares the civil date, so it
   follows the user's calendar even through the skip.
6. **Time-zone changes while running.** Re-read `TimeZone::system()` on focus and at each
   refresh. If the zone changes, the local date may change even though the instant did not;
   `refresh` compares the `Date` and rebuilds.
7. **System sleep/resume.** `wake_after` is based on the monotonic clock; it may fire late
   after suspend. The focus hook and the next poll re-read the wall clock, so a late wake
   still lands on the correct current date. Clearing `next_midnight_ms` on focus forces a
   fresh schedule.
8. **System clock jumps.** A backward jump can leave a stale timer. The exact-midnight design
   plus focus is correct for normal use; the optional 60 s heartbeat is the cheap hardening.
9. **Ambiguous/invalid civil datetimes.** If the app ever needs a specific local time (not
   just a date), use `TimeZone::to_ambiguous_zoned` and choose `earlier()`/`later()`/`compatible()`
   explicitly ([`TimeZone` ambiguity](https://docs.rs/jiff/latest/jiff/tz/struct.TimeZone.html#dealing-with-ambiguity)).
   For day keys and midnights, `Date::to_zoned` is the right default.
10. **Fallback zone detection.** `TimeZone::system()` returns `Etc/Unknown` (behaves UTC) if
    detection fails. For a desktop app this is acceptable; if the product needs a hard error,
    use `TimeZone::try_system()` and surface it. Do not silently assume UTC for date keys
    without deciding this.

## Testing plan

- **Pure graph tests** (no Rune): `build_graph(date(2026, 7, 26))` → first cell
  `2026-04-12`, last cell `2026-07-26`, last column's `2026-07-27..2026-08-01` future; every
  column has 7 days; Sunday is row 0; a Monday `today` still starts the column on the prior
  Sunday.
- **DST tests**: `TimeZone::get("America/New_York")`; 2024-03-10 is 23 h and 2024-11-03 is
  25 h between `date.tomorrow().to_zoned(tz)` instants; `America/Havana` 2024-03-10 starts at
  `01:00`.
- **Rollover test**: `Clock::Fixed(ms("2026-07-26T23:59:59", tz))`, state `today =
  2026-07-26`; set `clock = Fixed(ms("2026-07-27T00:00:01", tz))`; call `poll`/`frame`; assert
  `today == 2026-07-27`, the graph rebuilt, and `next_midnight_ms` moved to the 28th.
- **Focus test**: same setup, call `on_focus(state, true, tx)`; assert the refresh and that
  `next_midnight_ms` was re-armed. Headless variant: `--script '[{"focus": true}]'` after
  advancing the fixed clock.
- **Scheduling test**: assert `refresh` returns false when the date did not change but still
  arms one wake; assert a second call with the same target does not arm another (the state
  guard); assert the delay is in `0..=25h` and at least 1 s.
- **Headless snapshot**: fixed `today` in state, `cargo run -- --snap` / `--tree`; no real
  clock involved.

## Risks and open questions

- **New dependency.** `jiff` is pre-1.0 (0.2.x). Pin it in `Cargo.lock` and treat upgrades as
  deliberate, like Rune's rev pin. Default features pull `jiff-static`/`jiff-tzdb-platform`
  for Windows; that is the intended cross-platform trade-off.
- **No localization.** `strftime` is English-only; the current web app is `en-US`, so parity
  holds. If localization becomes a requirement, revisit with `jiff-icu` or a locale layer.
- **Timezone detection on Linux.** `TimeZone::system()` reads `/etc/localtime`/`TZ`; in a
  sandbox with no zoneinfo, it falls back to UTC. The app should decide whether to warn.
- **Clock jumps.** Exact midnight + focus covers the product contract; a 60 s heartbeat is
  optional hardening. Do not add it without debouncing in state.
- **SQLite schema ownership.** This ticket recommends TEXT date keys + INTEGER epoch millis;
  the schema ticket (`05-sqlite-schema.md`) should confirm column names and indexes. The
  recommendation matches the web app's existing data shapes (`src/domain.ts:5-20`).

## Sources

### Rune (pinned `d03349e25189ce1edc8c26ada6bf6d4aac72c826`)

- `/tmp/opencode/rune/crates/rune/src/time/local.rs:1-3`, `:24-37`, `:39-47`, `:60-72` —
  `LocalTime`, OS zone/DST, `at`/`at_offset`, `civil_from_days`.
- `/tmp/opencode/rune/crates/rune/src/time.rs:1-10` — `Instant` re-export and `LocalTime`.
- `/tmp/opencode/rune/crates/rune/src/lib.rs:309` — `pub use time::LocalTime`.
- `/tmp/opencode/rune/crates/rune/src/tooling.rs:17-59` — `AppSpec`, `poll`, `on_key`.
- `/tmp/opencode/rune/crates/rune/src/el/tx.rs:172-185` — `Tx::wake_after` contract.
- `/tmp/opencode/rune/crates/rune/src/app.rs:222-226` — `App::on_focus`.
- `/tmp/opencode/rune/crates/rune/src/app.rs:356-370` — `App::on_reopen`.
- `/tmp/opencode/rune/crates/rune/src/runtime/frame.rs:48-57` — focus de-duplication/callback.
- `/tmp/opencode/rune/crates/rune/src/runtime/frame.rs:415-430` — poll and wake-deadline drain.
- `/tmp/opencode/rune/crates/rune/src/window/events.rs:184-196` — native focus delivered
  even hidden/occluded.
- `/tmp/opencode/rune/crates/rune/src/runtime/cx.rs:5-16` — `Env` has no clock.
- `/tmp/opencode/rune/crates/rune/src/runtime.rs:797-798` — `Runtime::new` takes state.
- `/tmp/opencode/rune/crates/rune/src/tooling/script.rs:24-26` — `{"focus": ...}` parsing.
- `/tmp/opencode/rune/crates/rune/src/tooling/headless.rs:237-249` — script events and
  `rt.window_focus`.
- `/tmp/opencode/rune/crates/rune/README.md:412-420` — app hooks and `wake_after` semantics.
- `/tmp/opencode/rune/crates/rune/README.md:543-547` — hidden/minimized/covered still run
  poll/timers/focus.
- `/tmp/opencode/rune/crates/rune/README.md:683-684` — idle windows draw only when poll
  returns true.
- Rune repo: <https://github.com/anomalyco/rune/tree/d03349e25189ce1edc8c26ada6bf6d4aac72c826>

### Foldkit app (`/home/jw/Code/todiist`)

- `src/date.ts:4` — `GRAPH_WEEKS = 16`.
- `src/date.ts:13-19` — `dateKey` local fields.
- `src/date.ts:21-25` — `parseDateKey` local-midnight instant.
- `src/date.ts:27-28` — `addDays`.
- `src/date.ts:35-47` — `buildGraph`.
- `src/date.ts:49-55` — `formatDate`.
- `src/entry.server.ts:10-12` — server-side `today`.
- `src/main.ts:20-35`, `:74-81` — Flags/model `today`.
- `src/main.ts:234-244` — `Clock.currentTimeMillis` for `completedAt`.
- `src/domain.ts:5-20` — completions as strings; timestamps as numbers.
- `src/view.ts:193-225` — graph rendering and future cells.
- `src/scene.test.ts:27`, `src/story.test.ts:25` — fixed `today: '2026-07-26'`.
- `AGENTS.md:16` — server `today`, no midnight rollover.

### jiff 0.2.39

- [`jiff::civil::Date`](https://docs.rs/jiff/latest/jiff/civil/struct.Date.html) — civil
  dates, DST-free arithmetic, `Display`/`FromStr`, `weekday`, `checked_add`.
- [`Date::to_zoned`](https://docs.rs/jiff/latest/jiff/civil/struct.Date.html#method.to_zoned) —
  civil date → first instant of the date; midnight-gap example.
- [`jiff::Zoned`](https://docs.rs/jiff/latest/jiff/struct.Zoned.html) — zoned instants,
  `start_of_day`, `date`, `tomorrow`, `duration_until`.
- [`Zoned::start_of_day`](https://docs.rs/jiff/latest/jiff/struct.Zoned.html#method.start_of_day) —
  first instant may not be midnight.
- [`jiff::Timestamp`](https://docs.rs/jiff/latest/jiff/struct.Timestamp.html) —
  `from_millisecond`, `as_millisecond`, `now`.
- [`jiff::tz::TimeZone`](https://docs.rs/jiff/latest/jiff/tz/struct.TimeZone.html) —
  `system`, `get`, ambiguity, platform behaviour.
- [`jiff::Span`](https://docs.rs/jiff/latest/jiff/struct.Span.html) — `days`, DST-aware
  arithmetic, "days are not always 24 hours".
- [`jiff::fmt::strtime`](https://docs.rs/jiff/latest/jiff/fmt/strtime/index.html) —
  `%b`, `%-d`, `%Y`, conversion table.
- [jiff feature flags](https://docs.rs/crate/jiff/latest/features) — defaults and tzdb
  features.
- [jiff README, MSRV](https://github.com/BurntSushi/jiff#minimum-rust-version-policy) —
  MSRV 1.70.
- [jiff platform support](https://github.com/BurntSushi/jiff#platform-support) —
  `/usr/share/zoneinfo`, `/etc/localtime`, Windows embedded tzdb.

### chrono 0.4 / time 0.3 / std

- [`chrono::DateTime`](https://docs.rs/chrono/latest/chrono/struct.DateTime.html) —
  `from_timestamp_millis`, `timestamp_millis`, `from_local_datetime`.
- [`chrono::Local`](https://docs.rs/chrono/latest/chrono/offset/struct.Local.html) —
  local timescale.
- [`time` feature flags](https://docs.rs/time/latest/time/index.html#feature-flags) —
  `local-offset` is optional.
- [`time::OffsetDateTime::now_local`](https://docs.rs/time/latest/time/struct.OffsetDateTime.html#method.now_local) —
  feature-gated, returns `Result`.
- [`time::UtcOffset::current_local_offset`](https://docs.rs/time/latest/time/struct.UtcOffset.html#method.current_local_offset) —
  feature-gated, returns `Result`; offsets only, no tzdb.
- [`std::time::SystemTime`](https://doc.rust-lang.org/std/time/struct.SystemTime.html) —
  epoch millis, no calendar/zone.
- [`std::time::Instant`](https://doc.rust-lang.org/std/time/struct.Instant.html) —
  monotonic, not wall-clock.
