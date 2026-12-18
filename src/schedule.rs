//! Best-effort parsing of the free-text showtimes produced by the scrapers.
//!
//! Every cinema website writes dates differently, so `Film::showtimes`
//! contains strings such as:
//!
//! - `17 Dicembre 2026 ore 15:40 - 18:45`        (The Space Cinema)
//! - `17 Gio 16:00`                               (Cinemazero)
//! - `Giovedì  17/12 ore 16.30, 17.45, 19.30`     (Porto Astra, Multi Astra)
//! - `venerdì 19 Mar. ore 21.00`                  (Cinema Cristallo)
//! - `Fri December 18 - 2:00 pm / 3:40 pm`        (New Beverly)
//!
//! [`parse_showtime`] extracts the calendar date and the start times from
//! such a string, so we can answer "which films are on today?".

use chrono::{Datelike, NaiveDate};

use crate::Film;

/// Month from an Italian or English name/abbreviation ("dicembre", "Dec", "feb.").
fn month_from_word(word: &str) -> Option<u32> {
    let w = word.trim_end_matches('.').to_lowercase();
    // "mar" without a dot is "Martedì" in formats like "22 Mar 19:00"
    // (Cinemazero); "mar." or "marzo"/"march" is the month.
    if word.eq_ignore_ascii_case("mar") {
        return None;
    }
    if w.chars().count() < 3 || !w.chars().all(|c| c.is_alphabetic()) {
        return None;
    }
    const MONTHS: [(&str, &str, &str, u32); 12] = [
        ("gen", "gennaio", "january", 1),
        ("feb", "febbraio", "february", 2),
        ("mar", "marzo", "march", 3),
        ("apr", "aprile", "april", 4),
        ("mag", "maggio", "may", 5),
        ("giu", "giugno", "june", 6),
        ("lug", "luglio", "july", 7),
        ("ago", "agosto", "august", 8),
        ("set", "settembre", "september", 9),
        ("ott", "ottobre", "october", 10),
        ("nov", "novembre", "november", 11),
        ("dic", "dicembre", "december", 12),
    ];
    let english_abbr = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    for (abbr, it, en, n) in MONTHS {
        if w == abbr || w == it || w == en || w == english_abbr[(n - 1) as usize] {
            return Some(n);
        }
        // tolerate "sett", "dicem", ... but not random words
        if w.len() >= 4 && (it.starts_with(&w) || en.starts_with(&w)) {
            return Some(n);
        }
    }
    None
}

fn small_number(tok: &str, max: u32) -> Option<u32> {
    if tok.is_empty() || tok.len() > 2 || !tok.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    tok.parse().ok().filter(|n| (1..=max).contains(n))
}

/// Pick the date closest to `today` among a few candidates.
/// Schedules look forward, so past dates count three times as far away.
fn closest(
    today: NaiveDate,
    candidates: impl IntoIterator<Item = Option<NaiveDate>>,
) -> Option<NaiveDate> {
    candidates.into_iter().flatten().min_by_key(|d| {
        let diff = (*d - today).num_days();
        if diff < 0 { -diff * 3 } else { diff }
    })
}

/// Resolve (day, month?, year?) to a full date, guessing what is missing
/// by choosing the date closest to `today`.
fn resolve(today: NaiveDate, day: u32, month: Option<u32>, year: Option<i32>) -> Option<NaiveDate> {
    match (month, year) {
        (Some(m), Some(y)) => NaiveDate::from_ymd_opt(y, m, day),
        (Some(m), None) => closest(
            today,
            [-1, 0, 1].map(|dy| NaiveDate::from_ymd_opt(today.year() + dy, m, day)),
        ),
        (None, _) => {
            let this = NaiveDate::from_ymd_opt(today.year(), today.month(), 1)?;
            let prev = this.pred_opt()?.with_day(1)?;
            let next = this.checked_add_months(chrono::Months::new(1))?;
            closest(
                today,
                [prev, this, next].map(|m| NaiveDate::from_ymd_opt(m.year(), m.month(), day)),
            )
        }
    }
}

/// Find the date mentioned in a showtime string.
fn find_date(s: &str, today: NaiveDate) -> Option<NaiveDate> {
    let tokens: Vec<&str> = s
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|t| !t.is_empty())
        .collect();

    // 1) numeric "17/12" or "17/12/2026"
    for tok in &tokens {
        let parts: Vec<&str> = tok.split('/').collect();
        if parts.len() >= 2
            && let (Some(d), Some(m)) = (small_number(parts[0], 31), small_number(parts[1], 12))
        {
            let year = parts
                .get(2)
                .and_then(|y| y.parse::<i32>().ok())
                .map(|y| if y < 100 { 2000 + y } else { y });
            return resolve(today, d, Some(m), year);
        }
    }

    // 2) "17 Dicembre 2026", "19 Mar.", "December 18", "17 Gio"
    for (i, tok) in tokens.iter().enumerate() {
        let Some(day) = small_number(tok, 31) else {
            continue;
        };
        let next = tokens.get(i + 1).copied();
        let prev = if i > 0 {
            tokens.get(i - 1).copied()
        } else {
            None
        };
        let month_after = next.and_then(month_from_word);
        let month_before = prev.and_then(month_from_word);
        if let Some(m) = month_after {
            let year = tokens
                .get(i + 2)
                .filter(|y| y.len() == 4)
                .and_then(|y| y.parse::<i32>().ok());
            return resolve(today, day, Some(m), year);
        }
        if let Some(m) = month_before {
            return resolve(today, day, Some(m), None);
        }
        // day without month (e.g. "17 Gio 16:00"): only trust it when it is
        // followed by a word (weekday) or "ore", not by a bare time.
        if next.is_some_and(|n| n.chars().next().is_some_and(|c| c.is_alphabetic())) {
            return resolve(today, day, None, None);
        }
    }
    None
}

/// Extract start times ("HH:MM", 24h) from a showtime string.
/// End times of ranges like "15:40 - 18:45" are skipped.
fn find_times(s: &str) -> Vec<String> {
    let chars: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut last_end: Option<usize> = None;
    let mut i = 0;
    while i < chars.len() {
        // match H{1,2} [:.] MM
        let start = i;
        let mut j = i;
        while j < chars.len() && chars[j].is_ascii_digit() && j - start < 3 {
            j += 1;
        }
        let hour_len = j - start;
        let prev_is_digit = start > 0 && chars[start - 1].is_ascii_digit();
        if !prev_is_digit
            && (1..=2).contains(&hour_len)
            && chars.get(j).is_some_and(|c| *c == ':' || *c == '.')
            && chars.get(j + 1).is_some_and(|c| c.is_ascii_digit())
            && chars.get(j + 2).is_some_and(|c| c.is_ascii_digit())
            && !chars.get(j + 3).is_some_and(|c| c.is_ascii_digit())
        {
            let hour: u32 = chars[start..j]
                .iter()
                .collect::<String>()
                .parse()
                .unwrap_or(99);
            let minute: u32 = chars[j + 1..j + 3]
                .iter()
                .collect::<String>()
                .parse()
                .unwrap_or(99);
            let mut end = j + 3;
            // optional am/pm
            let rest: String = chars[end..chars.len().min(end + 4)]
                .iter()
                .collect::<String>()
                .to_lowercase();
            let rest_trim = rest.trim_start();
            let mut hour24 = hour;
            if rest_trim.starts_with("pm") || rest_trim.starts_with("am") {
                let is_pm = rest_trim.starts_with("pm");
                if is_pm && hour < 12 {
                    hour24 = hour + 12;
                } else if !is_pm && hour == 12 {
                    hour24 = 0;
                }
                end += rest.len() - rest_trim.len() + 2;
            }
            let is_range_end = last_end
                .is_some_and(|le| chars[le..start].iter().collect::<String>().trim() == "-");
            if hour24 < 24 && minute < 60 && !is_range_end {
                out.push(format!("{:02}:{:02}", hour24, minute));
            }
            last_end = Some(end);
            i = end;
            continue;
        }
        i += 1;
    }
    out
}

/// Parse one showtime string into (date, start times).
/// Returns `None` when no date can be recognised.
pub fn parse_showtime(s: &str, today: NaiveDate) -> Option<(NaiveDate, Vec<String>)> {
    let date = find_date(s, today)?;
    Some((date, find_times(s)))
}

/// All the showtimes of `film`, grouped by day: `(date, sorted start times)`,
/// sorted by date. Strings without a recognisable date are skipped.
/// `today` is the scrape date, used to guess missing months/years.
pub fn shows_by_day(film: &Film, today: NaiveDate) -> Vec<(NaiveDate, Vec<String>)> {
    let mut days: std::collections::BTreeMap<NaiveDate, Vec<String>> = Default::default();
    for (date, times) in film
        .showtimes
        .iter()
        .flatten()
        .filter_map(|s| parse_showtime(s, today))
    {
        days.entry(date).or_default().extend(times);
    }
    days.into_iter()
        .map(|(date, mut times)| {
            times.sort();
            times.dedup();
            (date, times)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn p(s: &str) -> Option<(NaiveDate, Vec<String>)> {
        parse_showtime(s, d(2026, 12, 17))
    }

    #[test]
    fn space_cinema() {
        assert_eq!(
            p("17 Dicembre 2026 ore 15:40 - 18:45"),
            Some((d(2026, 12, 17), vec!["15:40".into()]))
        );
    }

    #[test]
    fn cinemazero() {
        assert_eq!(
            p("17 Gio 16:00"),
            Some((d(2026, 12, 17), vec!["16:00".into()]))
        );
        assert_eq!(
            p("22 Mar 19:00"),
            Some((d(2026, 12, 22), vec!["19:00".into()]))
        );
        // early in the next month
        assert_eq!(
            p("3 Dom 10:30"),
            Some((d(2027, 1, 3), vec!["10:30".into()]))
        );
        // Cinemazero sometimes adds the hall: "17 Gio A 16:00"
        assert_eq!(
            p("17 Gio A 16:00"),
            Some((d(2026, 12, 17), vec!["16:00".into()]))
        );
    }

    #[test]
    fn padova_numeric() {
        assert_eq!(
            p("Giovedì  17/12 ore 16.30, 17.45, 19.30"),
            Some((
                d(2026, 12, 17),
                vec!["16:30".into(), "17:45".into(), "19:30".into()]
            ))
        );
    }

    #[test]
    fn rassegne() {
        assert_eq!(
            p("venerdì 19 Mar. ore 21.00"),
            Some((d(2027, 3, 19), vec!["21:00".into()]))
        );
        assert_eq!(
            p("Lunedì 9 Febbraio ore 17:15"),
            Some((d(2027, 2, 9), vec!["17:15".into()]))
        );
    }

    #[test]
    fn new_beverly() {
        assert_eq!(
            p("Fri December 18 - 2:00 pm / 3:40 pm"),
            Some((d(2026, 12, 18), vec!["14:00".into(), "15:40".into()]))
        );
        assert_eq!(
            p("Fri December 18 - 11:59 pm"),
            Some((d(2026, 12, 18), vec!["23:59".into()]))
        );
    }

    #[test]
    fn no_date() {
        assert_eq!(p("ore 20:00"), None);
    }

    #[test]
    fn grouped_by_day() {
        let film = Film {
            title: "x".into(),
            url: "x".into(),
            poster_url: None,
            cast: None,
            release_date: None,
            running_time: None,
            synopsis: None,
            showtimes: Some(vec![
                "18 Ven 21:00".into(),
                "17 Gio 19:00".into(),
                "17 Gio 16:00".into(),
                "17 Gio 16:00".into(),
                "ore 20:00".into(),
            ]),
        };
        assert_eq!(
            shows_by_day(&film, d(2026, 12, 17)),
            vec![
                (
                    d(2026, 12, 17),
                    vec!["16:00".to_string(), "19:00".to_string()]
                ),
                (d(2026, 12, 18), vec!["21:00".to_string()]),
            ]
        );
    }

    #[test]
    fn year_rollover_month() {
        assert_eq!(
            parse_showtime("2 Gennaio ore 18:00", d(2026, 12, 30)),
            Some((d(2027, 1, 2), vec!["18:00".into()]))
        );
    }
}
