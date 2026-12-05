//! Hours and invoices: billing cycles, pay and weekly totals, worked out from plain rows.
//! Nothing here touches the database, so every rule can be tested on its own.
//!
//! Days are YYYY-MM-DD text, like the rest of the app. Money in dollars is kept in whole
//! cents, so totals add up exactly; local-currency amounts are decimals (they are estimates).

use serde::Serialize;
use std::collections::BTreeMap;

/// The kinds of work Redflow starts with. They can be changed on the Hours page (task_types.rs).
pub const DEFAULT_TASK_TYPES: [&str; 6] = ["Orientation", "Messaging Shift", "Shadowing", "Meetings", "Elearning", "Other"];

/// The first billing cycle.
pub const FIRST_CYCLE: &str = "2026-07-09";

// --- Days ---------------------------------------------------------------------------

/// Days since 1970-01-01 for a calendar date (Howard Hinnant's method).
fn day_number(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = year - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn date_of(number: i64) -> (i64, i64, i64) {
    let z = number + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month, day)
}

/// The day number of a real date written as YYYY-MM-DD, or None.
pub fn parse_day(text: &str) -> Option<i64> {
    let bytes = text.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let part = |range: std::ops::Range<usize>| text.get(range)?.parse::<i64>().ok();
    let (year, month, day) = (part(0..4)?, part(5..7)?, part(8..10)?);
    let number = day_number(year, month, day);
    (date_of(number) == (year, month, day)).then_some(number)
}

pub fn day_text(number: i64) -> String {
    let (year, month, day) = date_of(number);
    format!("{year:04}-{month:02}-{day:02}")
}

/// 0 is Monday, 6 is Sunday.
pub fn weekday(number: i64) -> i64 {
    (number + 3).rem_euclid(7)
}

pub fn weekday_name(day: &str) -> &'static str {
    const NAMES: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    parse_day(day).map_or("", |n| NAMES[weekday(n) as usize])
}

/// The Monday of the week a day is in.
fn monday_of(number: i64) -> i64 {
    number - weekday(number)
}

// --- Cycles -------------------------------------------------------------------------

/// The cycle a day belongs to, as (first day, last day): the 9th to the 23rd,
/// or the 24th to the 8th of the next month.
pub fn cycle_of(day: &str) -> Option<(String, String)> {
    let number = parse_day(day)?;
    let (year, month, date) = date_of(number);
    let (start, end) = if date >= 24 {
        let (ny, nm) = if month == 12 { (year + 1, 1) } else { (year, month + 1) };
        (day_number(year, month, 24), day_number(ny, nm, 8))
    } else if date >= 9 {
        (day_number(year, month, 9), day_number(year, month, 23))
    } else {
        let (py, pm) = if month == 1 { (year - 1, 12) } else { (year, month - 1) };
        (day_number(py, pm, 24), day_number(year, month, 8))
    };
    Some((day_text(start), day_text(end)))
}

/// Every cycle from the one holding `from` whose last day is on or before `until`.
pub fn cycles_between(from: &str, until: &str) -> Vec<(String, String)> {
    let mut cycles = Vec::new();
    let mut day = from.to_string();
    while let Some((start, end)) = cycle_of(&day) {
        if end.as_str() > until {
            break;
        }
        day = day_text(parse_day(&end).unwrap_or_default() + 1);
        cycles.push((start, end));
    }
    cycles
}

/// The cycles kept on hand: from the first cycle to the end of 2028, and always through
/// the end of next year, so the list grows by itself.
pub fn cycles_to_keep(today: &str) -> Vec<(String, String)> {
    let next_year = today.get(0..4).and_then(|y| y.parse::<i64>().ok()).unwrap_or(2026) + 1;
    let until = format!("{:04}-12-31", next_year.max(2028));
    cycles_between(FIRST_CYCLE, &until)
}

/// "9 Jul - 23 Jul 2026", or "24 Dec 2026 - 8 Jan 2027" across a new year.
pub fn cycle_name(start: &str, end: &str) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let (Some(s), Some(e)) = (parse_day(start), parse_day(end)) else { return format!("{start} - {end}") };
    let ((sy, sm, sd), (ey, em, ed)) = (date_of(s), date_of(e));
    let month = |m: i64| MONTHS[(m - 1) as usize];
    if sy == ey {
        format!("{sd} {} - {ed} {} {ey}", month(sm), month(em))
    } else {
        format!("{sd} {} {sy} - {ed} {} {ey}", month(sm), month(em))
    }
}

// --- Entering numbers ---------------------------------------------------------------

/// "2:30" is 150 minutes. A plain "2" is two hours. Up to 24 hours.
pub fn parse_duration(text: &str) -> Result<i64, String> {
    let bad = || "Write the time as h:mm, for example 2:30.".to_string();
    let text = text.trim();
    let (hours, minutes) = match text.split_once(':') {
        Some((h, m)) if m.len() == 2 => (h.trim(), m),
        Some(_) => return Err(bad()),
        None => (text, "0"),
    };
    let hours: i64 = if hours.is_empty() { 0 } else { hours.parse().map_err(|_| bad())? };
    let minutes: i64 = minutes.parse().map_err(|_| bad())?;
    if !(0..60).contains(&minutes) || hours < 0 {
        return Err(bad());
    }
    match hours * 60 + minutes {
        0 => Err("The time must be more than 0:00.".into()),
        total if total > 24 * 60 => Err("One entry can't be more than 24 hours.".into()),
        total => Ok(total),
    }
}

/// "1,234.5" or "$12" as cents. Negative amounts are refused.
pub fn parse_dollars(text: &str) -> Result<i64, String> {
    let bad = || "Write the amount as a number, for example 412.50.".to_string();
    let clean: String = text.trim().trim_start_matches('$').chars().filter(|c| *c != ',').collect();
    let (whole, cents) = clean.split_once('.').unwrap_or((&clean, ""));
    if whole.is_empty() && cents.is_empty() || cents.len() > 2 {
        return Err(bad());
    }
    let digits = |s: &str| s.chars().all(|c| c.is_ascii_digit());
    if !digits(whole) || !digits(cents) || whole.len() > 9 {
        return Err(bad());
    }
    let whole: i64 = if whole.is_empty() { 0 } else { whole.parse().map_err(|_| bad())? };
    let cents: i64 = if cents.is_empty() { 0 } else { format!("{cents:0<2}").parse().map_err(|_| bad())? };
    Ok(whole * 100 + cents)
}

/// Pay for some minutes at an hourly rate in cents, rounded to the nearest cent.
pub fn pay_cents(minutes: i64, rate_cents: i64) -> i64 {
    (minutes * rate_cents * 2 + 60) / 120
}

/// A dollar amount in the local currency.
pub fn local_amount(cents: i64, local_rate: Option<f64>) -> Option<f64> {
    local_rate.map(|rate| cents as f64 / 100.0 * rate)
}

// --- Rows as stored -----------------------------------------------------------------

pub struct CycleRow {
    pub id: i64,
    pub start: String,
    pub end: String,
    /// Set on this cycle; None means it uses the one before.
    pub rate_cents: Option<i64>,
    pub local_rate: Option<f64>,
    pub date_paid: Option<String>,
}

pub struct EntryRow {
    pub id: i64,
    pub cycle_id: i64,
    pub date: String,
    pub task_type: String,
    pub minutes: i64,
    pub notes: String,
}

pub struct ReceivedRow {
    pub cycle_id: i64,
    pub task_type: String,
    pub cents: i64,
}

// --- Rates --------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Rates {
    /// The rate in use: this cycle's own, or the latest one before it. 0 until one is set.
    pub rate_cents: i64,
    /// True when this cycle sets it, false when it carries over.
    pub rate_set_here: bool,
    pub local_rate: Option<f64>,
    pub local_set_here: bool,
}

/// The rates in use for each cycle, in the order given (oldest first): a rate carries
/// forward until a later cycle sets another.
pub fn rates_in_use(cycles: &[CycleRow]) -> Vec<Rates> {
    let (mut rate, mut local) = (0, None);
    cycles
        .iter()
        .map(|cycle| {
            rate = cycle.rate_cents.unwrap_or(rate);
            local = cycle.local_rate.or(local);
            Rates {
                rate_cents: rate,
                rate_set_here: cycle.rate_cents.is_some(),
                local_rate: local,
                local_set_here: cycle.local_rate.is_some(),
            }
        })
        .collect()
}

// --- One cycle in detail ------------------------------------------------------------

#[derive(Debug, Serialize, PartialEq)]
pub struct Entry {
    pub id: i64,
    pub date: String,
    pub day: &'static str,
    pub task_type: String,
    pub minutes: i64,
    pub hours: f64,
    pub expected_cents: i64,
    pub expected_local: Option<f64>,
    pub notes: String,
}

/// How a payment compares with what was expected.
#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
pub enum Match {
    Pending,
    Match,
    Over,
    Under,
}

pub fn compare(expected: i64, received: Option<i64>) -> Match {
    match received.map(|r| r - expected) {
        None => Match::Pending,
        Some(0) => Match::Match,
        Some(d) if d > 0 => Match::Over,
        Some(_) => Match::Under,
    }
}

#[derive(Debug, Serialize, PartialEq)]
pub struct TaskLine {
    pub task_type: String,
    pub minutes: i64,
    pub hours: f64,
    pub expected_cents: i64,
    pub expected_local: Option<f64>,
    pub received_cents: Option<i64>,
    pub difference_cents: Option<i64>,
    pub result: Match,
}

#[derive(Debug, Serialize)]
pub struct CycleDetail {
    pub entries: Vec<Entry>,
    /// One line per task type in the list, so a bonus can be entered under any, then one for
    /// any hidden type this cycle still has time or pay under.
    pub tasks: Vec<TaskLine>,
}

fn hours_of(minutes: i64) -> f64 {
    minutes as f64 / 60.0
}

/// What one task type in one cycle comes to.
fn task_line(task_type: String, minutes: i64, received: Option<i64>, rates: &Rates) -> TaskLine {
    let expected = pay_cents(minutes, rates.rate_cents);
    TaskLine {
        task_type,
        minutes,
        hours: hours_of(minutes),
        expected_cents: expected,
        expected_local: local_amount(expected, rates.local_rate),
        received_cents: received,
        difference_cents: received.map(|r| r - expected),
        result: compare(expected, received),
    }
}

/// The task lines of one cycle: every type in `types`, in that order, then any other type the
/// cycle has time or pay under. Pay is worked out from each task's total time, so it is rounded once.
fn task_lines(entries: &[&EntryRow], received: &[&ReceivedRow], rates: &Rates, types: &[String]) -> Vec<TaskLine> {
    let mut names: Vec<&str> = types.iter().map(String::as_str).collect();
    for name in entries.iter().map(|e| e.task_type.as_str()).chain(received.iter().map(|r| r.task_type.as_str())) {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names
        .into_iter()
        .map(|task_type| {
            let minutes = entries.iter().filter(|e| e.task_type == task_type).map(|e| e.minutes).sum();
            let paid = received.iter().find(|r| r.task_type == task_type).map(|r| r.cents);
            task_line(task_type.to_string(), minutes, paid, rates)
        })
        .collect()
}

pub fn cycle_detail(entries: &[EntryRow], received: &[ReceivedRow], rates: &Rates, types: &[String]) -> CycleDetail {
    let mut sorted: Vec<&EntryRow> = entries.iter().collect();
    sorted.sort_by(|a, b| (&a.date, a.id).cmp(&(&b.date, b.id)));
    let received: Vec<&ReceivedRow> = received.iter().collect();
    let tasks = task_lines(&sorted, &received, rates, types);
    let entries = sorted
        .into_iter()
        .map(|e| {
            let expected = pay_cents(e.minutes, rates.rate_cents);
            Entry {
                id: e.id,
                date: e.date.clone(),
                day: weekday_name(&e.date),
                task_type: e.task_type.clone(),
                minutes: e.minutes,
                hours: hours_of(e.minutes),
                expected_cents: expected,
                expected_local: local_amount(expected, rates.local_rate),
                notes: e.notes.clone(),
            }
        })
        .collect();
    CycleDetail { entries, tasks }
}

// --- Every cycle --------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
pub enum CycleStatus {
    /// Not over yet, or nothing logged.
    Pending,
    /// Over, with hours, and no payment entered.
    Awaiting,
    #[serde(rename = "Paid OK")]
    PaidOk,
    Short,
    Over,
}

#[derive(Debug, Serialize)]
pub struct CycleSummary {
    pub id: i64,
    pub name: String,
    pub start: String,
    pub end: String,
    /// The year it is counted in: the year its last day is in.
    pub year: i64,
    pub current: bool,
    #[serde(flatten)]
    pub rates: Rates,
    pub date_paid: Option<String>,
    pub minutes: i64,
    pub hours: f64,
    pub expected_cents: i64,
    pub expected_local: Option<f64>,
    /// None until a payment is entered for any task type.
    pub received_cents: Option<i64>,
    pub difference_cents: Option<i64>,
    pub status: CycleStatus,
    pub cumul_hours: f64,
    pub cumul_expected_cents: i64,
    pub cumul_expected_local: f64,
    pub cumul_received_cents: i64,
}

#[derive(Debug, Default, Serialize, PartialEq)]
pub struct Totals {
    pub hours: f64,
    pub expected_cents: i64,
    pub received_cents: i64,
    /// Only over cycles with a payment entered, so unpaid cycles don't count as short.
    pub difference_cents: i64,
    pub paid_ok: i64,
    pub short: i64,
    pub over: i64,
    pub awaiting: i64,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct YearSummary {
    pub year: i64,
    pub cycles: i64,
    #[serde(flatten)]
    pub totals: Totals,
}

#[derive(Debug, Default, Serialize, PartialEq)]
pub struct Stats {
    /// Cycles with any hours.
    pub cycles_logged: i64,
    /// Cycles not over yet, the current one included.
    pub cycles_remaining: i64,
    pub avg_hours: f64,
    pub avg_expected_cents: i64,
    /// Over logged cycles that have a local rate.
    pub avg_expected_local: Option<f64>,
    pub min_hours: f64,
    pub max_hours: f64,
    /// Two cycles make a month.
    pub month_hours: f64,
    pub month_expected_cents: i64,
    pub month_expected_local: Option<f64>,
    pub latest_cycle: Option<String>,
    pub latest_hours: f64,
    /// The latest logged cycle's hours minus the average.
    pub latest_vs_avg: f64,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct Week {
    pub start: String,
    pub end: String,
    pub hours: f64,
    pub target: f64,
    /// Target minus worked: below zero when over.
    pub remaining: f64,
    pub status: String,
}

#[derive(Debug, Serialize)]
pub struct Report {
    /// The task types to pick from, in order.
    pub task_types: Vec<String>,
    pub target_hours: f64,
    pub cycles: Vec<CycleSummary>,
    pub totals: Totals,
    pub years: Vec<YearSummary>,
    pub stats: Stats,
    pub this_week: Week,
    /// Most recent first, from the week of the first entry.
    pub weeks: Vec<Week>,
}

fn add_to(totals: &mut Totals, cycle: &CycleSummary) {
    totals.hours += cycle.hours;
    totals.expected_cents += cycle.expected_cents;
    totals.received_cents += cycle.received_cents.unwrap_or(0);
    totals.difference_cents += cycle.difference_cents.unwrap_or(0);
    match cycle.status {
        CycleStatus::PaidOk => totals.paid_ok += 1,
        CycleStatus::Short => totals.short += 1,
        CycleStatus::Over => totals.over += 1,
        CycleStatus::Awaiting => totals.awaiting += 1,
        CycleStatus::Pending => {}
    }
}

/// "Done (+2.5h over)", "Done" or "12.5h left".
fn week_status(worked: i64, target: i64) -> String {
    match worked - target {
        0 => "Done".into(),
        over if over > 0 => format!("Done (+{:.1}h over)", hours_of(over)),
        short => format!("{:.1}h left", hours_of(-short)),
    }
}

fn week(monday: i64, worked: i64, target: i64) -> Week {
    Week {
        start: day_text(monday),
        end: day_text(monday + 6),
        hours: hours_of(worked),
        target: hours_of(target),
        remaining: hours_of(target - worked),
        status: week_status(worked, target),
    }
}

/// Hours per Monday-to-Sunday week, whatever cycle the days fall in: this week, and every
/// week from the first entry's to this one, most recent first.
pub fn weeks(entries: &[EntryRow], today: &str, target_minutes: i64) -> (Week, Vec<Week>) {
    let this_monday = monday_of(parse_day(today).unwrap_or_default());
    let mut worked: BTreeMap<i64, i64> = BTreeMap::new();
    for e in entries {
        if let Some(day) = parse_day(&e.date) {
            *worked.entry(monday_of(day)).or_default() += e.minutes;
        }
    }
    let first = worked.keys().next().copied().unwrap_or(this_monday).min(this_monday);
    let last = worked.keys().next_back().copied().unwrap_or(this_monday).max(this_monday);
    let all = (0..=(last - first) / 7)
        .rev()
        .map(|i| first + i * 7)
        .map(|monday| week(monday, worked.get(&monday).copied().unwrap_or(0), target_minutes))
        .collect();
    (week(this_monday, worked.get(&this_monday).copied().unwrap_or(0), target_minutes), all)
}

fn stats(cycles: &[CycleSummary], today: &str) -> Stats {
    let logged: Vec<&CycleSummary> = cycles.iter().filter(|c| c.minutes > 0).collect();
    let remaining = cycles.iter().filter(|c| c.end.as_str() >= today).count() as i64;
    if logged.is_empty() {
        return Stats { cycles_remaining: remaining, ..Stats::default() };
    }
    let n = logged.len() as f64;
    let avg_hours = logged.iter().map(|c| c.hours).sum::<f64>() / n;
    let avg_expected = (logged.iter().map(|c| c.expected_cents).sum::<i64>() as f64 / n).round() as i64;
    let locals: Vec<f64> = logged.iter().filter_map(|c| c.expected_local).collect();
    let avg_local = (!locals.is_empty()).then(|| locals.iter().sum::<f64>() / locals.len() as f64);
    let latest = logged.iter().filter(|c| c.start.as_str() <= today).last().or(logged.last()).unwrap();
    Stats {
        cycles_logged: logged.len() as i64,
        cycles_remaining: remaining,
        avg_hours,
        avg_expected_cents: avg_expected,
        avg_expected_local: avg_local,
        min_hours: logged.iter().map(|c| c.hours).fold(f64::INFINITY, f64::min),
        max_hours: logged.iter().map(|c| c.hours).fold(0.0, f64::max),
        month_hours: avg_hours * 2.0,
        month_expected_cents: avg_expected * 2,
        month_expected_local: avg_local.map(|l| l * 2.0),
        latest_cycle: Some(latest.name.clone()),
        latest_hours: latest.hours,
        latest_vs_avg: latest.hours - avg_hours,
    }
}

/// Everything the Hours page shows, from the stored rows. `cycles` must be oldest first.
pub fn report(
    cycles: &[CycleRow],
    entries: &[EntryRow],
    received: &[ReceivedRow],
    today: &str,
    target_minutes: i64,
    types: &[String],
) -> Report {
    let rates = rates_in_use(cycles);
    let mut summaries: Vec<CycleSummary> = Vec::with_capacity(cycles.len());
    let (mut hours, mut expected, mut local, mut paid) = (0.0, 0, 0.0, 0);
    for (cycle, rates) in cycles.iter().zip(rates) {
        let own: Vec<&EntryRow> = entries.iter().filter(|e| e.cycle_id == cycle.id).collect();
        let got: Vec<&ReceivedRow> = received.iter().filter(|r| r.cycle_id == cycle.id).collect();
        let lines = task_lines(&own, &got, &rates, types);
        let minutes: i64 = lines.iter().map(|l| l.minutes).sum();
        let expected_cents: i64 = lines.iter().map(|l| l.expected_cents).sum();
        let received_cents = (!got.is_empty()).then(|| got.iter().map(|r| r.cents).sum::<i64>());
        let difference = received_cents.map(|r| r - expected_cents);
        let status = match difference {
            Some(0) => CycleStatus::PaidOk,
            Some(d) if d < 0 => CycleStatus::Short,
            Some(_) => CycleStatus::Over,
            None if minutes > 0 && cycle.end.as_str() < today => CycleStatus::Awaiting,
            None => CycleStatus::Pending,
        };
        let expected_local = local_amount(expected_cents, rates.local_rate);
        hours += hours_of(minutes);
        expected += expected_cents;
        local += expected_local.unwrap_or(0.0);
        paid += received_cents.unwrap_or(0);
        summaries.push(CycleSummary {
            id: cycle.id,
            name: cycle_name(&cycle.start, &cycle.end),
            start: cycle.start.clone(),
            end: cycle.end.clone(),
            year: cycle.end.get(0..4).and_then(|y| y.parse().ok()).unwrap_or(0),
            current: cycle.start.as_str() <= today && today <= cycle.end.as_str(),
            rates,
            date_paid: cycle.date_paid.clone(),
            minutes,
            hours: hours_of(minutes),
            expected_cents,
            expected_local,
            received_cents,
            difference_cents: difference,
            status,
            cumul_hours: hours,
            cumul_expected_cents: expected,
            cumul_expected_local: local,
            cumul_received_cents: paid,
        });
    }
    let mut totals = Totals::default();
    let mut years: Vec<YearSummary> = Vec::new();
    for cycle in &summaries {
        add_to(&mut totals, cycle);
        if years.last().is_none_or(|y| y.year != cycle.year) {
            years.push(YearSummary { year: cycle.year, cycles: 0, totals: Totals::default() });
        }
        let year = years.last_mut().unwrap();
        year.cycles += 1;
        add_to(&mut year.totals, cycle);
    }
    let (this_week, weeks) = weeks(entries, today, target_minutes);
    Report {
        task_types: types.to_vec(),
        target_hours: hours_of(target_minutes),
        stats: stats(&summaries, today),
        cycles: summaries,
        totals,
        years,
        this_week,
        weeks,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn defaults() -> Vec<String> {
        DEFAULT_TASK_TYPES.iter().map(|t| t.to_string()).collect()
    }

    fn cycle(id: i64, start: &str, rate: Option<i64>, local: Option<f64>) -> CycleRow {
        let (start, end) = cycle_of(start).unwrap();
        CycleRow { id, start, end, rate_cents: rate, local_rate: local, date_paid: None }
    }

    fn entry(id: i64, cycle_id: i64, date: &str, task: &str, minutes: i64) -> EntryRow {
        EntryRow { id, cycle_id, date: date.into(), task_type: task.into(), minutes, notes: String::new() }
    }

    fn paid(cycle_id: i64, task: &str, cents: i64) -> ReceivedRow {
        ReceivedRow { cycle_id, task_type: task.into(), cents }
    }

    #[test]
    fn days_round_trip_and_know_their_weekday() {
        for day in ["1970-01-01", "2026-07-09", "2028-02-29", "2026-12-31", "2000-03-01"] {
            assert_eq!(day_text(parse_day(day).unwrap()), day);
        }
        for bad in ["2026-02-30", "2027-02-29", "2026-13-01", "2026-1-01", "x"] {
            assert_eq!(parse_day(bad), None, "{bad}");
        }
        assert_eq!(weekday_name("2026-12-04"), "Fri");
        assert_eq!(weekday_name("2026-12-07"), "Mon");
        assert_eq!(weekday_name("2026-12-06"), "Sun");
    }

    #[test]
    fn cycles_run_from_the_9th_to_the_23rd_and_the_24th_to_the_8th() {
        let of = |d: &str| cycle_of(d).unwrap();
        assert_eq!(of("2026-07-09"), ("2026-07-09".into(), "2026-07-23".into()));
        assert_eq!(of("2026-07-23"), ("2026-07-09".into(), "2026-07-23".into()));
        assert_eq!(of("2026-07-24"), ("2026-07-24".into(), "2026-08-08".into()));
        assert_eq!(of("2026-08-08"), ("2026-07-24".into(), "2026-08-08".into()));
        assert_eq!(of("2026-12-31"), ("2026-12-24".into(), "2027-01-08".into()));
        assert_eq!(of("2027-01-05"), ("2026-12-24".into(), "2027-01-08".into()));
        assert_eq!(cycle_name("2026-07-09", "2026-07-23"), "9 Jul - 23 Jul 2026");
        assert_eq!(cycle_name("2026-07-24", "2026-08-08"), "24 Jul - 8 Aug 2026");
        assert_eq!(cycle_name("2026-12-24", "2027-01-08"), "24 Dec 2026 - 8 Jan 2027");
    }

    #[test]
    fn the_list_runs_to_2028_and_then_grows_each_year() {
        let cycles = cycles_to_keep("2026-12-04");
        assert_eq!(cycles.len(), 59);
        assert_eq!(cycles[0], ("2026-07-09".into(), "2026-07-23".into()));
        assert_eq!(cycles[58], ("2028-12-09".into(), "2028-12-23".into()));
        // Each cycle starts the day after the one before ends.
        for pair in cycles.windows(2) {
            assert_eq!(parse_day(&pair[0].1).unwrap() + 1, parse_day(&pair[1].0).unwrap());
        }
        assert_eq!(cycles_to_keep("2028-06-01").len(), 83);
    }

    #[test]
    fn durations_and_amounts_are_read_carefully() {
        assert_eq!(parse_duration("2:30"), Ok(150));
        assert_eq!(parse_duration(" 0:45 "), Ok(45));
        assert_eq!(parse_duration("3"), Ok(180));
        assert_eq!(parse_duration("24:00"), Ok(1440));
        for bad in ["2:5", "2:60", "-1:00", "0:00", "24:01", "abc", "1.5"] {
            assert!(parse_duration(bad).is_err(), "{bad}");
        }
        assert_eq!(parse_dollars("412.50"), Ok(41_250));
        assert_eq!(parse_dollars("$1,234.5"), Ok(123_450));
        assert_eq!(parse_dollars("12"), Ok(1200));
        assert_eq!(parse_dollars(".99"), Ok(99));
        for bad in ["", "-5", "1.234", "12a", "."] {
            assert!(parse_dollars(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_rate_carries_forward_until_another_is_set() {
        let cycles = [
            cycle(1, "2026-07-09", None, None),
            cycle(2, "2026-07-24", Some(1500), Some(56.5)),
            cycle(3, "2026-08-09", None, None),
            cycle(4, "2026-08-24", Some(1650), None),
            cycle(5, "2026-09-09", None, Some(57.0)),
        ];
        let rates = rates_in_use(&cycles);
        let seen: Vec<(i64, bool, Option<f64>, bool)> =
            rates.iter().map(|r| (r.rate_cents, r.rate_set_here, r.local_rate, r.local_set_here)).collect();
        assert_eq!(seen, [
            (0, false, None, false),
            (1500, true, Some(56.5), true),
            (1500, false, Some(56.5), false),
            (1650, true, Some(56.5), false),
            (1650, false, Some(57.0), true),
        ]);
    }

    #[test]
    fn pay_is_worked_out_per_entry_and_per_task() {
        assert_eq!(pay_cents(150, 1500), 3750);
        // 20 minutes at $10.00 is $3.333…, which rounds to $3.33; 50 minutes is $8.333… → $8.33.
        assert_eq!(pay_cents(20, 1000), 333);
        assert_eq!(pay_cents(1, 1550), 26);
        let rates = Rates { rate_cents: 1000, rate_set_here: true, local_rate: Some(50.0), local_set_here: true };
        let entries = [
            entry(2, 1, "2026-07-10", "Meetings", 20),
            entry(1, 1, "2026-07-09", "Messaging Shift", 150),
            entry(3, 1, "2026-07-11", "Meetings", 40),
        ];
        let received = [paid(1, "Messaging Shift", 2600), paid(1, "Meetings", 1000), paid(1, "Other", 500)];
        let detail = cycle_detail(&entries, &received, &rates, &defaults());
        assert_eq!(detail.entries.iter().map(|e| e.id).collect::<Vec<_>>(), [1, 2, 3]);
        assert_eq!(detail.entries[0].day, "Thu");
        assert_eq!(detail.entries[0].hours, 2.5);
        assert_eq!(detail.entries[0].expected_cents, 2500);
        assert_eq!(detail.entries[0].expected_local, Some(1250.0));
        let line = |t: &str| detail.tasks.iter().find(|l| l.task_type == t).unwrap();
        // Rounded once on the total: one hour is $10.00, not $3.33 + $6.67.
        assert_eq!((line("Meetings").minutes, line("Meetings").expected_cents), (60, 1000));
        assert_eq!(line("Meetings").result, Match::Match);
        assert_eq!((line("Messaging Shift").difference_cents, line("Messaging Shift").result), (Some(100), Match::Over));
        assert_eq!(line("Other").result, Match::Over);
        assert_eq!(line("Shadowing").result, Match::Pending);
        assert_eq!(compare(1000, Some(900)), Match::Under);
        assert_eq!(detail.tasks.len(), 6);
        // A type taken off the list still shows in a cycle that has time or pay under it, last.
        let fewer: Vec<String> = ["Meetings".to_string(), "Shadowing".to_string()].into();
        let names: Vec<String> = cycle_detail(&entries, &received, &rates, &fewer).tasks.into_iter().map(|l| l.task_type).collect();
        assert_eq!(names, ["Meetings", "Shadowing", "Messaging Shift", "Other"]);
    }

    #[test]
    fn weeks_run_monday_to_sunday_across_cycles() {
        // 2026-07-20 is a Monday; the cycle changes on the 24th (Friday).
        let entries = [
            entry(1, 1, "2026-07-20", "Messaging Shift", 8 * 60),
            entry(2, 1, "2026-07-23", "Messaging Shift", 8 * 60),
            entry(3, 2, "2026-07-24", "Messaging Shift", 8 * 60),
            entry(4, 2, "2026-07-26", "Meetings", 12 * 60 + 30),
            entry(5, 2, "2026-07-27", "Meetings", 60),
        ];
        let (this_week, all) = weeks(&entries, "2026-07-22", 35 * 60);
        assert_eq!((this_week.start.as_str(), this_week.end.as_str()), ("2026-07-20", "2026-07-26"));
        assert_eq!(this_week.hours, 36.5);
        assert_eq!(this_week.remaining, -1.5);
        assert_eq!(this_week.status, "Done (+1.5h over)");
        assert_eq!(all.len(), 2);
        assert_eq!((all[0].start.as_str(), all[0].hours, all[0].status.as_str()), ("2026-07-27", 1.0, "34.0h left"));
        // An empty week in between still shows, and a later today adds weeks up to it.
        let (now, all) = weeks(&entries, "2026-08-12", 35 * 60);
        assert_eq!((now.start.as_str(), now.hours), ("2026-08-10", 0.0));
        assert_eq!(all.iter().map(|w| w.start.as_str()).collect::<Vec<_>>(),
                   ["2026-08-10", "2026-08-03", "2026-07-27", "2026-07-20"]);
    }

    #[test]
    fn the_report_adds_up_cycles_years_and_averages() {
        let cycles = [
            cycle(1, "2026-12-09", Some(1500), Some(50.0)),
            cycle(2, "2026-12-24", None, None),
            cycle(3, "2027-01-09", None, None),
            cycle(4, "2027-01-24", None, None),
        ];
        let entries = [
            entry(1, 1, "2026-12-10", "Messaging Shift", 600),
            entry(2, 2, "2026-12-28", "Messaging Shift", 1200),
            entry(3, 3, "2027-01-12", "Meetings", 300),
        ];
        let received = [paid(1, "Messaging Shift", 15_000), paid(2, "Messaging Shift", 29_000)];
        let r = report(&cycles, &entries, &received, "2027-01-15", 35 * 60, &defaults());
        let status: Vec<CycleStatus> = r.cycles.iter().map(|c| c.status).collect();
        assert_eq!(status, [CycleStatus::PaidOk, CycleStatus::Short, CycleStatus::Pending, CycleStatus::Pending]);
        assert!(r.cycles[2].current && !r.cycles[1].current);
        assert_eq!(r.cycles[1].difference_cents, Some(-1000));
        assert_eq!(r.cycles[2].cumul_hours, 35.0);
        assert_eq!(r.cycles[2].cumul_expected_cents, 52_500);
        assert_eq!(r.cycles[2].cumul_expected_local, 26_250.0);
        assert_eq!(r.cycles[2].cumul_received_cents, 44_000);
        assert_eq!(r.totals, Totals {
            hours: 35.0, expected_cents: 52_500, received_cents: 44_000, difference_cents: -1000,
            paid_ok: 1, short: 1, over: 0, awaiting: 0,
        });
        // The 24 Dec - 8 Jan cycle counts in the year it ends.
        assert_eq!(r.years.iter().map(|y| (y.year, y.cycles)).collect::<Vec<_>>(), [(2026, 1), (2027, 3)]);
        assert_eq!(r.years[1].totals.hours, 25.0);
        // Once the cycle is over with no payment, it is awaiting one.
        let later = report(&cycles, &entries, &received, "2027-02-01", 35 * 60, &defaults());
        assert_eq!(later.cycles[2].status, CycleStatus::Awaiting);
        assert_eq!(later.totals.awaiting, 1);

        let s = &r.stats;
        assert_eq!((s.cycles_logged, s.cycles_remaining), (3, 2));
        assert!((s.avg_hours - 35.0 / 3.0).abs() < 1e-9);
        assert_eq!((s.min_hours, s.max_hours), (5.0, 20.0));
        assert_eq!(s.avg_expected_cents, 17_500);
        assert_eq!(s.month_expected_cents, 35_000);
        assert_eq!(s.avg_expected_local, Some(8750.0));
        assert_eq!(s.latest_hours, 5.0);
        assert!((s.latest_vs_avg - (5.0 - 35.0 / 3.0)).abs() < 1e-9);
    }
}
