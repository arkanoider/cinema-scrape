//! Officinema – Feltre (BL).
//!
//! The home page has a weekly grid (`section.ofc-prog`): one column per day
//! (Monday to Sunday), one row per start time, a link to the film in each
//! cell. `?settimana=YYYY-MM-DD` (a Monday) selects the week, so we read
//! this week and the next one.

use crate::{CinemaScraper, Film};
use chrono::{Datelike, Duration, NaiveDate};
use reqwest::{Client, header};
use scraper::{Html, Selector};
use std::collections::BTreeMap;

const BASE_URL: &str = "https://www.officinema.it/";
const WEEKS: i64 = 2;

pub struct OfficinemaScraper;

impl OfficinemaScraper {
    pub fn new() -> Self {
        Self
    }
}

static IT_MONTHS: [&str; 12] = [
    "Gennaio",
    "Febbraio",
    "Marzo",
    "Aprile",
    "Maggio",
    "Giugno",
    "Luglio",
    "Agosto",
    "Settembre",
    "Ottobre",
    "Novembre",
    "Dicembre",
];

/// Film collected from the grid: title, poster, and start times per day.
struct Collected {
    title: String,
    poster_url: Option<String>,
    shows: BTreeMap<NaiveDate, Vec<String>>,
}

/// Monday of the week containing `day`.
fn monday_of(day: NaiveDate) -> NaiveDate {
    day - Duration::days(day.weekday().num_days_from_monday() as i64)
}

fn text(el: scraper::ElementRef) -> String {
    el.text()
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Posters from the slider at the top of the page: film URL → image URL
/// (`<li style="background-image:url(...)"><a href="film-url">`).
fn posters(doc: &Html) -> BTreeMap<String, String> {
    let li = Selector::parse("li[style]").unwrap();
    let a = Selector::parse("a[href]").unwrap();
    let mut out = BTreeMap::new();
    for item in doc.select(&li) {
        let style = item.value().attr("style").unwrap_or("");
        let Some(start) = style.find("url(") else {
            continue;
        };
        let rest = &style[start + 4..];
        let Some(end) = rest.find(')') else { continue };
        let img = rest[..end]
            .trim_matches(|c| c == '"' || c == '\'')
            .to_string();
        if let Some(link) = item.select(&a).next().and_then(|l| l.value().attr("href")) {
            out.insert(link.to_string(), img);
        }
    }
    out
}

/// Add the shows of one week page (`monday` is the first column) to `films`,
/// skipping days before `today`. Films are keyed by their page URL.
fn parse_week(
    html: &str,
    monday: NaiveDate,
    today: NaiveDate,
    films: &mut BTreeMap<String, Collected>,
) {
    let doc = Html::parse_document(html);
    let row_sel = Selector::parse("table.ofc-prog__table tbody tr").unwrap();
    let time_sel = Selector::parse("th.ofc-prog__time").unwrap();
    let cell_sel = Selector::parse("td").unwrap();
    let show_sel = Selector::parse("a.ofc-prog__show").unwrap();
    let title_sel = Selector::parse(".ofc-prog__film").unwrap();
    let posters = posters(&doc);

    for row in doc.select(&row_sel) {
        let Some(time) = row.select(&time_sel).next().map(text) else {
            continue;
        };
        let time = time.replace('.', ":");
        for (col, cell) in row.select(&cell_sel).enumerate() {
            let date = monday + Duration::days(col as i64);
            if date < today {
                continue;
            }
            for show in cell.select(&show_sel) {
                let Some(url) = show.value().attr("href") else {
                    continue;
                };
                let title = show.select(&title_sel).next().map(text).unwrap_or_default();
                if title.is_empty() {
                    continue;
                }
                let film = films.entry(url.to_string()).or_insert_with(|| Collected {
                    title,
                    poster_url: posters.get(url).cloned(),
                    shows: BTreeMap::new(),
                });
                let times = film.shows.entry(date).or_default();
                if !times.contains(&time) {
                    times.push(time.clone());
                }
            }
        }
    }
}

/// "19 Dicembre 2026 ore 14:00, 20:00" for each day, in date order.
fn to_films(collected: BTreeMap<String, Collected>) -> Vec<Film> {
    let mut films: Vec<Film> = collected
        .into_iter()
        .map(|(url, c)| {
            let showtimes = c
                .shows
                .into_iter()
                .map(|(date, mut times)| {
                    times.sort();
                    format!(
                        "{} {} {} ore {}",
                        date.day(),
                        IT_MONTHS[date.month0() as usize],
                        date.year(),
                        times.join(", ")
                    )
                })
                .collect::<Vec<_>>();
            Film {
                title: c.title,
                url,
                poster_url: c.poster_url,
                cast: None,
                release_date: None,
                running_time: None,
                synopsis: None,
                showtimes: Some(showtimes),
            }
        })
        .collect();
    // Soonest first, like the cinema's own grid.
    films.sort_by(|a, b| a.showtimes.cmp(&b.showtimes).then(a.title.cmp(&b.title)));
    films
}

#[async_trait::async_trait]
impl CinemaScraper for OfficinemaScraper {
    async fn fetch_films(&self, client: &Client) -> Result<Vec<Film>, Box<dyn std::error::Error>> {
        let today = chrono::Local::now().date_naive();
        let first_monday = monday_of(today);
        let mut collected = BTreeMap::new();
        for week in 0..WEEKS {
            let monday = first_monday + Duration::weeks(week);
            let url = format!("{BASE_URL}?settimana={}", monday.format("%Y-%m-%d"));
            let html = client
                .get(&url)
                .header(
                    header::USER_AGENT,
                    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) \
                     AppleWebKit/537.36 (KHTML, like Gecko) \
                     Chrome/143.0.0.0 Safari/537.36",
                )
                .send()
                .await?
                .error_for_status()?
                .text()
                .await?;
            parse_week(&html, monday, today, &mut collected);
        }
        Ok(to_films(collected))
    }

    fn rss_filename(&self) -> String {
        "docs/feeds/belluno.xml".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cinema_scrape::schedule;

    const PAGE: &str = r#"
<ul><li style="background-image:url(https://www.officinema.it/wp-content/uploads/dune.jpg)">
  <a href="https://www.officinema.it/dune-3/"><h2>DUNE</h2></a></li></ul>
<table class="ofc-prog__table"><thead><tr><th>Orario</th><th>Lun</th><th>Mar</th>
<th>Mer</th><th>Gio</th><th>Ven</th><th>Sab</th><th>Dom</th></tr></thead>
<tbody>
<tr><th scope="row" class="ofc-prog__time">14:00</th>
  <td><a class="ofc-prog__show is-past" href="https://www.officinema.it/fjord/"><span class="ofc-prog__film">FJORD</span></a></td>
  <td></td><td></td><td></td><td></td>
  <td><a class="ofc-prog__show" href="https://www.officinema.it/dune-3/"><span class="ofc-prog__film">DUNE – PARTE 3</span></a></td>
  <td><a class="ofc-prog__show" href="https://www.officinema.it/dune-3/"><span class="ofc-prog__film">DUNE – PARTE 3</span></a></td></tr>
<tr><th scope="row" class="ofc-prog__time">20:30</th>
  <td></td><td></td><td></td><td></td><td></td>
  <td><a class="ofc-prog__show" href="https://www.officinema.it/dune-3/"><span class="ofc-prog__film">DUNE – PARTE 3</span><span class="ofc-prog__last">Ultimo spettacolo</span></a></td>
  <td></td></tr>
</tbody></table>"#;

    #[test]
    fn parses_grid() {
        let monday = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        let today = NaiveDate::from_ymd_opt(2026, 12, 19).unwrap();
        let mut collected = BTreeMap::new();
        parse_week(PAGE, monday, today, &mut collected);
        let films = to_films(collected);

        // FJORD only plays on Monday, before today.
        assert_eq!(films.len(), 1);
        let dune = &films[0];
        assert_eq!(dune.title, "DUNE – PARTE 3");
        assert_eq!(
            dune.poster_url.as_deref(),
            Some("https://www.officinema.it/wp-content/uploads/dune.jpg")
        );
        assert_eq!(
            dune.showtimes.as_ref().unwrap(),
            &vec![
                "19 Dicembre 2026 ore 14:00, 20:30".to_string(),
                "20 Dicembre 2026 ore 14:00".to_string(),
            ]
        );

        // The bot export reads these strings back correctly.
        let shows = schedule::shows_by_day(dune, today);
        assert_eq!(
            shows,
            vec![
                (
                    NaiveDate::from_ymd_opt(2026, 12, 19).unwrap(),
                    vec!["14:00".to_string(), "20:30".to_string()]
                ),
                (
                    NaiveDate::from_ymd_opt(2026, 12, 20).unwrap(),
                    vec!["14:00".to_string()]
                ),
            ]
        );
    }

    #[test]
    fn week_start() {
        let sat = NaiveDate::from_ymd_opt(2026, 12, 19).unwrap();
        assert_eq!(
            monday_of(sat),
            NaiveDate::from_ymd_opt(2026, 12, 14).unwrap()
        );
        let mon = NaiveDate::from_ymd_opt(2026, 12, 21).unwrap();
        assert_eq!(monday_of(mon), mon);
    }
}
