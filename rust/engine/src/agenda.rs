//! Reads calendars in the iCalendar format (`.ics`), which every calendar can give as an address,
//! and finds the next event. Repeated events count too.

use std::collections::HashSet;
use std::io::Read;
use std::time::Duration;

use chrono::{DateTime, Datelike, Days, Local, Months, NaiveDate, NaiveDateTime, TimeZone, Utc};

const MOST: u64 = 24 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub title: String,
    pub place: String,
    pub all_day: bool,
    start: NaiveDateTime,
    zone: Zone,
    repeat: Option<Repeat>,
    skipped: HashSet<NaiveDateTime>,
    uid: String,
    /// This one stands in for that day of a repeated event.
    instead: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Zone {
    Utc,
    /// Where this computer is.
    Here,
    At(chrono_tz::Tz),
}

impl Zone {
    fn utc(self, t: NaiveDateTime) -> Option<DateTime<Utc>> {
        // In the hour that is skipped in spring, the event is an hour later.
        let later = t + chrono::Duration::hours(1);
        match self {
            Self::Utc => Some(t.and_utc()),
            Self::Here => Local
                .from_local_datetime(&t)
                .earliest()
                .or_else(|| Local.from_local_datetime(&later).earliest())
                .map(|t| t.to_utc()),
            Self::At(z) => z
                .from_local_datetime(&t)
                .earliest()
                .or_else(|| z.from_local_datetime(&later).earliest())
                .map(|t| t.to_utc()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Every {
    Day,
    Week,
    Month,
    Year,
}

#[derive(Debug, Clone, PartialEq)]
struct Repeat {
    every: Every,
    step: u32,
    count: Option<u32>,
    until: Option<NaiveDateTime>,
    /// Days of the week, with which one of the month: 1 the first, -1 the last, 0 every.
    days: Vec<(i32, chrono::Weekday)>,
    /// Days of the month. Negative ones count from the end.
    month_days: Vec<i32>,
}

/// Reads a calendar from an address or a file.
pub fn read(link: &str) -> Result<Vec<Event>, String> {
    let link = link.trim();
    let web = link
        .strip_prefix("webcal://")
        .map(|r| format!("https://{r}"))
        .or_else(|| {
            let web = link.starts_with("https://") || link.starts_with("http://");
            web.then(|| link.to_owned())
        });
    let mut text = Vec::new();
    match web {
        Some(url) => {
            let got = ureq::get(&url)
                .config()
                .timeout_global(Some(Duration::from_secs(25)))
                .build()
                .call()
                .map_err(|_| "That address does not answer.".to_owned())?;
            got.into_body()
                .into_reader()
                .take(MOST)
                .read_to_end(&mut text)
                .map_err(|_| "That address stopped answering.".to_owned())?;
        }
        None => {
            let path = link.strip_prefix("file://").unwrap_or(link);
            std::fs::File::open(path)
                .and_then(|f| f.take(MOST).read_to_end(&mut text))
                .map_err(|_| "That file could not be opened.".to_owned())?;
        }
    }
    let text = String::from_utf8_lossy(&text);
    if !text.contains("BEGIN:VCALENDAR") {
        return Err("That is no calendar. Use the address that ends in .ics.".to_owned());
    }
    Ok(parse(&text))
}

/// The name, its extras, and what is after the colon.
type Line<'a> = (String, Vec<(String, String)>, &'a str);

fn split(line: &str) -> Option<Line<'_>> {
    let mut quoted = false;
    let colon = line.char_indices().find(|(_, c)| {
        quoted ^= *c == '"';
        *c == ':' && !quoted
    })?;
    let (head, value) = (&line[..colon.0], &line[colon.0 + 1..]);
    let mut parts = head.split(';');
    let name = parts.next()?.to_ascii_uppercase();
    let keys = parts
        .filter_map(|p| p.split_once('='))
        .map(|(k, v)| (k.to_ascii_uppercase(), v.trim_matches('"').to_owned()))
        .collect();
    Some((name, keys, value))
}

fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('n' | 'N') => out.push(' '),
                Some(c) => out.push(c),
                None => {}
            },
            c => out.push(c),
        }
    }
    out.trim().to_owned()
}

/// A day or a moment, its zone, and whether it is a whole day.
fn moment(keys: &[(String, String)], v: &str) -> Option<(NaiveDateTime, Zone, bool)> {
    let v = v.trim();
    if v.len() == 8 {
        let d = NaiveDate::parse_from_str(v, "%Y%m%d").ok()?;
        return Some((d.and_hms_opt(0, 0, 0)?, Zone::Here, true));
    }
    let (v, zone) = match v.strip_suffix('Z') {
        Some(v) => (v, Zone::Utc),
        None => {
            let id = keys.iter().find(|(k, _)| k == "TZID");
            // Names only Outlook knows are taken as the zone here, which is nearly always right.
            let zone = id.and_then(|(_, z)| z.trim_start_matches('/').parse().ok());
            (v, zone.map_or(Zone::Here, Zone::At))
        }
    };
    let t = NaiveDateTime::parse_from_str(v, "%Y%m%dT%H%M%S").ok()?;
    Some((t, zone, false))
}

fn repeat(v: &str) -> Option<Repeat> {
    let mut r = Repeat {
        every: Every::Day,
        step: 1,
        count: None,
        until: None,
        days: Vec::new(),
        month_days: Vec::new(),
    };
    let mut known = false;
    for (k, v) in v.split(';').filter_map(|p| p.split_once('=')) {
        match k.to_ascii_uppercase().as_str() {
            "FREQ" => {
                r.every = match v {
                    "DAILY" => Every::Day,
                    "WEEKLY" => Every::Week,
                    "MONTHLY" => Every::Month,
                    "YEARLY" => Every::Year,
                    _ => return None,
                };
                known = true;
            }
            "INTERVAL" => r.step = v.parse().ok().filter(|n| *n > 0)?,
            "COUNT" => r.count = v.parse().ok(),
            "UNTIL" => r.until = moment(&[], v).map(|m| m.0),
            "BYMONTHDAY" => r.month_days = v.split(',').filter_map(|d| d.parse().ok()).collect(),
            "BYDAY" => {
                for d in v.split(',') {
                    let at = d.len().checked_sub(2)?;
                    let day = match d.get(at..)? {
                        "MO" => chrono::Weekday::Mon,
                        "TU" => chrono::Weekday::Tue,
                        "WE" => chrono::Weekday::Wed,
                        "TH" => chrono::Weekday::Thu,
                        "FR" => chrono::Weekday::Fri,
                        "SA" => chrono::Weekday::Sat,
                        "SU" => chrono::Weekday::Sun,
                        _ => return None,
                    };
                    r.days.push((d[..at].parse().unwrap_or(0), day));
                }
            }
            _ => {}
        }
    }
    known.then_some(r)
}

pub fn parse(text: &str) -> Vec<Event> {
    // A line that starts with a space goes on from the one before.
    let text = text.replace("\r\n", "\n");
    let text = text.replace("\n ", "").replace("\n\t", "");
    let mut out = Vec::new();
    let mut now: Option<Event> = None;
    // Alarms inside an event have titles of their own.
    let mut inside = 0;
    let mut dead = false;
    for line in text.lines() {
        let Some((name, keys, v)) = split(line) else {
            continue;
        };
        match (name.as_str(), &mut now) {
            ("BEGIN", None) if v == "VEVENT" => {
                dead = false;
                now = Some(Event {
                    title: String::new(),
                    place: String::new(),
                    all_day: false,
                    start: NaiveDateTime::default(),
                    zone: Zone::Here,
                    repeat: None,
                    skipped: HashSet::new(),
                    uid: String::new(),
                    instead: None,
                });
            }
            ("BEGIN", Some(_)) => inside += 1,
            ("END", Some(_)) if inside > 0 => inside -= 1,
            ("END", Some(_)) => {
                if let Some(e) = now.take().filter(|e| e.start != NaiveDateTime::default()) {
                    if !dead || e.instead.is_some() {
                        out.push(e);
                    }
                }
            }
            (_, Some(e)) if inside == 0 => match name.as_str() {
                "SUMMARY" => e.title = plain(v),
                "LOCATION" => e.place = plain(v),
                "UID" => e.uid = v.to_owned(),
                "DTSTART" => {
                    if let Some((t, z, day)) = moment(&keys, v) {
                        (e.start, e.zone, e.all_day) = (t, z, day);
                    }
                }
                "RRULE" => e.repeat = repeat(v),
                "EXDATE" => e
                    .skipped
                    .extend(v.split(',').filter_map(|d| moment(&keys, d)).map(|m| m.0)),
                "RECURRENCE-ID" => {
                    e.instead = moment(&keys, v).and_then(|(t, z, _)| z.utc(t));
                }
                "STATUS" if v == "CANCELLED" => dead = true,
                _ => {}
            },
            _ => {}
        }
    }
    out
}

/// The day of the month, also counted from its end.
fn day_of(y: i32, m: u32, d: i32) -> Option<NaiveDate> {
    if d > 0 {
        return NaiveDate::from_ymd_opt(y, m, d as u32);
    }
    let first = NaiveDate::from_ymd_opt(y, m, 1)?;
    (first + Months::new(1)).checked_sub_days(Days::new(u64::from(d.unsigned_abs())))
}

impl Repeat {
    /// The days of one round, in order.
    fn round(&self, first: NaiveDate, n: u32) -> Vec<NaiveDate> {
        let by = n.saturating_mul(self.step);
        let month = |y: i32, m: u32| -> Vec<NaiveDate> {
            let mut out = Vec::new();
            for &d in &self.month_days {
                out.extend(day_of(y, m, d));
            }
            for &(nth, day) in &self.days {
                let all: Vec<NaiveDate> = (1..=31)
                    .filter_map(|d| NaiveDate::from_ymd_opt(y, m, d))
                    .filter(|d| d.weekday() == day)
                    .collect();
                match nth {
                    0 => out.extend(all),
                    n if n > 0 => out.extend(all.get(n as usize - 1)),
                    n => out.extend(all.iter().rev().nth(n.unsigned_abs() as usize - 1)),
                }
            }
            if self.month_days.is_empty() && self.days.is_empty() {
                out.extend(NaiveDate::from_ymd_opt(y, m, first.day()));
            }
            out.sort_unstable();
            out
        };
        match self.every {
            Every::Day => {
                let d = first.checked_add_days(Days::new(u64::from(by)));
                d.into_iter()
                    .filter(|d| {
                        self.days.is_empty() || self.days.iter().any(|x| x.1 == d.weekday())
                    })
                    .collect()
            }
            Every::Week => {
                let back = u64::from(first.weekday().num_days_from_monday());
                let monday = first.checked_sub_days(Days::new(back));
                let Some(monday) =
                    monday.and_then(|m| m.checked_add_days(Days::new(u64::from(by) * 7)))
                else {
                    return Vec::new();
                };
                let mut on: Vec<u32> = self
                    .days
                    .iter()
                    .map(|d| d.1.num_days_from_monday())
                    .collect();
                if on.is_empty() {
                    on.push(first.weekday().num_days_from_monday());
                }
                on.sort_unstable();
                on.iter()
                    .filter_map(|d| monday.checked_add_days(Days::new(u64::from(*d))))
                    .collect()
            }
            Every::Month => {
                let m = first.year() * 12 + first.month0() as i32 + by as i32;
                month(m.div_euclid(12), m.rem_euclid(12) as u32 + 1)
            }
            Every::Year => month(first.year() + by as i32, first.month()),
        }
    }
}

impl Event {
    /// The first time at or after `now`.
    fn next(&self, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
        let Some(r) = &self.repeat else {
            return self.zone.utc(self.start).filter(|t| *t >= now);
        };
        let mut count = 0;
        // Twenty years of days are enough to reach today from any calendar in use.
        for n in 0..20_000 {
            for d in r.round(self.start.date(), n) {
                let t = d.and_time(self.start.time());
                if t < self.start {
                    continue;
                }
                count += 1;
                if r.until.is_some_and(|u| t > u) || r.count.is_some_and(|c| count > c) {
                    return None;
                }
                let at = self.zone.utc(t)?;
                if at >= now && !self.skipped.contains(&t) {
                    return Some(at);
                }
            }
        }
        None
    }
}

/// The event that comes next, and when. Whole days count until they are over, after everything
/// that has an hour on the same day.
pub fn next(events: &[Event], now: DateTime<Utc>) -> Option<(Event, DateTime<Utc>)> {
    let today = now
        .with_timezone(&Local)
        .date_naive()
        .and_hms_opt(0, 0, 0)
        .and_then(|t| Zone::Here.utc(t))
        .unwrap_or(now);
    let mut best: Option<(Event, DateTime<Utc>)> = None;
    for e in events {
        let mut from = if e.all_day { today } else { now };
        // A changed day of a series is an event of its own, so the series steps over it.
        let at = loop {
            let Some(at) = e.next(from) else { break None };
            let moved = e.repeat.is_some()
                && events
                    .iter()
                    .any(|o| o.uid == e.uid && o.instead == Some(at));
            if !moved {
                break Some(at);
            }
            from = at + chrono::Duration::seconds(1);
        };
        let Some(at) = at else { continue };
        let end = |e: &Event, t: DateTime<Utc>| {
            if e.all_day {
                t + chrono::Duration::hours(24)
            } else {
                t
            }
        };
        if best.as_ref().is_none_or(|(b, t)| end(e, at) < end(b, *t)) {
            best = Some((e.clone(), at));
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).unwrap().to_utc()
    }

    fn calendar(inside: &str) -> Vec<Event> {
        parse(&format!(
            "BEGIN:VCALENDAR\r\n{inside}END:VCALENDAR\r\n",
            inside = inside.trim_start().replace('\n', "\r\n")
        ))
    }

    #[test]
    fn the_next_event_is_read_with_its_zone() {
        let e = calendar(
            "
BEGIN:VEVENT
DTSTART;TZID=Europe/Berlin:20260707T180000
SUMMARY:Dinner\\, with Mia and a very long na
 me
LOCATION:Usual place
BEGIN:VALARM
SUMMARY:Not this
END:VALARM
END:VEVENT
BEGIN:VEVENT
DTSTART:20260708T090000Z
SUMMARY:Later
END:VEVENT
",
        );
        let (n, t) = next(&e, at("2026-07-07T10:00:00Z")).unwrap();
        assert_eq!(n.title, "Dinner, with Mia and a very long name");
        assert_eq!(n.place, "Usual place");
        assert_eq!(t, at("2026-07-07T16:00:00Z"));
        assert_eq!(
            next(&e, at("2026-07-07T17:00:00Z")).unwrap().0.title,
            "Later"
        );
        assert_eq!(next(&e, at("2026-07-09T17:00:00Z")), None);
    }

    #[test]
    fn a_weekly_meeting_skips_what_was_taken_out_and_follows_what_was_moved() {
        let e = calendar(
            "
BEGIN:VEVENT
UID:a
DTSTART;TZID=America/New_York:20260105T090000
RRULE:FREQ=WEEKLY;BYDAY=MO,WE;UNTIL=20261231T000000Z
EXDATE;TZID=America/New_York:20260302T090000
SUMMARY:Team
END:VEVENT
BEGIN:VEVENT
UID:a
RECURRENCE-ID;TZID=America/New_York:20260304T090000
DTSTART;TZID=America/New_York:20260304T150000
SUMMARY:Team, in the afternoon
END:VEVENT
",
        );
        // Monday the 2nd is out. Wednesday the 4th is in the afternoon.
        let (n, t) = next(&e, at("2026-03-01T00:00:00Z")).unwrap();
        assert_eq!(
            (n.title.as_str(), t),
            ("Team, in the afternoon", at("2026-03-04T20:00:00Z"))
        );
        // After the clocks changed it is still nine there.
        let (_, t) = next(&e, at("2026-03-08T12:00:00Z")).unwrap();
        assert_eq!(t, at("2026-03-09T13:00:00Z"));
        assert_eq!(next(&e, at("2027-01-02T00:00:00Z")), None);
    }

    #[test]
    fn months_and_years_come_on_their_day() {
        let get = |rule: &str, start: &str, now: &str| {
            let e = calendar(&format!(
                "BEGIN:VEVENT\nDTSTART:{start}\nRRULE:{rule}\nSUMMARY:x\nEND:VEVENT\n"
            ));
            next(&e, at(now)).map(|n| n.1)
        };
        let last_friday = "FREQ=MONTHLY;BYDAY=-1FR";
        assert_eq!(
            get(last_friday, "20260130T100000Z", "2026-02-01T00:00:00Z"),
            Some(at("2026-02-27T10:00:00Z"))
        );
        // The 31st does not come in short months.
        assert_eq!(
            get("FREQ=MONTHLY", "20260131T100000Z", "2026-02-01T00:00:00Z"),
            Some(at("2026-03-31T10:00:00Z"))
        );
        assert_eq!(
            get("FREQ=YEARLY", "19900615T100000Z", "2026-02-01T00:00:00Z"),
            Some(at("2026-06-15T10:00:00Z"))
        );
        assert_eq!(
            get(
                "FREQ=DAILY;COUNT=3",
                "20260101T100000Z",
                "2026-01-03T11:00:00Z"
            ),
            None
        );
    }

    #[test]
    fn other_files_are_refused() {
        let f = std::env::temp_dir().join(format!("yfph-no-{}.ics", std::process::id()));
        std::fs::write(&f, "<html>").unwrap();
        assert!(read(f.to_str().unwrap()).unwrap_err().contains(".ics"));
        let _ = std::fs::remove_file(f);
    }
}
