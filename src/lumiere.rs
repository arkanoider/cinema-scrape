//! Cinema Lumière – Belluno (tickets on Webtic).
//!
//! `/programmazione/` lists the films on now (`.wt-film-wrapper`) but only
//! today's times. Each film page has every day (`.wt-day-group`: an `<h4>`
//! such as "sabato 19 Dicembre" and the times in `.wt-time`), so we read
//! the list and then every film page.

use crate::{CinemaScraper, Film};
use reqwest::{Client, header};
use scraper::{ElementRef, Html, Selector};
use std::time::Duration;

const LIST_URL: &str = "https://cinemalumiere.it/programmazione/";
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) \
                          AppleWebKit/537.36 (KHTML, like Gecko) \
                          Chrome/143.0.0.0 Safari/537.36";
/// Pause between film pages, to be gentle with the site.
const PAUSE: Duration = Duration::from_secs(1);

pub struct LumiereScraper;

impl LumiereScraper {
    pub fn new() -> Self {
        Self
    }
}

fn text(el: ElementRef) -> String {
    el.text()
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn sel(s: &str) -> Selector {
    Selector::parse(s).unwrap()
}

/// Films from the list page, without showtimes.
fn parse_list(html: &str) -> Vec<Film> {
    let doc = Html::parse_document(html);
    let wrapper = sel(".wt-film-wrapper");
    let link = sel(".wt-film-card a[href]");
    let title = sel(".wt-film-title");
    let image = sel(".wt-card-image[style]");
    let meta = sel(".wt-meta-line");
    let mut films: Vec<Film> = Vec::new();
    for w in doc.select(&wrapper) {
        let Some(url) = w.select(&link).next().and_then(|a| a.value().attr("href")) else {
            continue;
        };
        let Some(title) = w.select(&title).next().map(text).filter(|t| !t.is_empty()) else {
            continue;
        };
        if films.iter().any(|f| f.url == url) {
            continue;
        }
        let poster_url = w
            .select(&image)
            .next()
            .and_then(|e| e.value().attr("style"))
            .and_then(|style| {
                let start = style.find("url(")? + 4;
                let end = start + style[start..].find(')')?;
                Some(
                    style[start..end]
                        .trim_matches(|c| c == '"' || c == '\'')
                        .to_string(),
                )
            });
        let cast = w.select(&meta).map(text).collect::<Vec<_>>().join(". ");
        films.push(Film {
            title,
            url: url.to_string(),
            poster_url,
            cast: (!cast.is_empty()).then_some(cast),
            release_date: None,
            running_time: None,
            synopsis: None,
            showtimes: None,
        });
    }
    films
}

/// Showtimes from a film page: "sabato 19 Dicembre ore 14:50, 18:15", one per day.
fn parse_film_page(html: &str) -> Vec<String> {
    let doc = Html::parse_document(html);
    let day = sel(".wt-showtimes-list .wt-day-group");
    let heading = sel("h4");
    let time = sel(".wt-time");
    let mut out = Vec::new();
    for group in doc.select(&day) {
        let Some(date) = group
            .select(&heading)
            .next()
            .map(text)
            .filter(|d| !d.is_empty())
        else {
            continue;
        };
        let mut times: Vec<String> = Vec::new();
        for t in group.select(&time).map(text) {
            if !t.is_empty() && !times.contains(&t) {
                times.push(t);
            }
        }
        if !times.is_empty() {
            times.sort();
            out.push(format!("{date} ore {}", times.join(", ")));
        }
    }
    out
}

async fn get(client: &Client, url: &str) -> Result<String, reqwest::Error> {
    client
        .get(url)
        .header(header::USER_AGENT, USER_AGENT)
        .send()
        .await?
        .error_for_status()?
        .text()
        .await
}

#[async_trait::async_trait]
impl CinemaScraper for LumiereScraper {
    async fn fetch_films(&self, client: &Client) -> Result<Vec<Film>, Box<dyn std::error::Error>> {
        let mut films = parse_list(&get(client, LIST_URL).await?);
        for film in &mut films {
            tokio::time::sleep(PAUSE).await;
            match get(client, &film.url).await {
                Ok(html) => film.showtimes = Some(parse_film_page(&html)),
                Err(e) => eprintln!("Lumière: {}: {e}", film.url),
            }
        }
        Ok(films)
    }

    fn rss_filename(&self) -> String {
        "docs/feeds/belluno.xml".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use cinema_scrape::schedule;

    const LIST: &str = r#"
<div class="wt-film-wrapper"><div class="wt-film-card"><a href="https://cinemalumiere.it/dune-parte-tre/">
  <div class="wt-card-image" style="background-image: url(https://cinemalumiere.it/wp-content/uploads/dune.jpg);"></div>
  <div class="wt-card-overlay"><h3 class="wt-film-title">DUNE &#8211; PARTE TRE</h3>
  <p class="wt-meta-line"><strong>Regia:</strong> Denis Villeneuve</p>
  <p class="wt-meta-line"><strong>Cast:</strong> Timothée Chalamet, Zendaya</p></div></a></div>
  <div class="wt-card-footer-showtimes"><a href="https://cinemalumiere.it/dune-parte-tre/">Scheda</a></div></div>"#;

    const FILM: &str = r#"
<div class="wt-showtimes-list">
 <div class="wt-day-group"><h4>sabato 19 Dicembre</h4><div class="wt-showtime-buttons">
  <a class="wt-showtime-item expired"><span class="wt-performance-date">Sab 19 Dic</span><span class="wt-time">14:50</span></a>
  <a class="wt-showtime-item"><span class="wt-time">22:15</span><span class="wt-room-badge">SALA BLU</span></a>
  <a class="wt-showtime-item"><span class="wt-time">18:15</span></a></div></div>
 <div class="wt-day-group"><h4>domenica 20 Dicembre</h4><div class="wt-showtime-buttons">
  <a class="wt-showtime-item"><span class="wt-time">15:00</span></a></div></div>
</div>"#;

    #[test]
    fn parses_list() {
        let films = parse_list(LIST);
        assert_eq!(films.len(), 1);
        assert_eq!(films[0].title, "DUNE – PARTE TRE");
        assert_eq!(films[0].url, "https://cinemalumiere.it/dune-parte-tre/");
        assert_eq!(
            films[0].poster_url.as_deref(),
            Some("https://cinemalumiere.it/wp-content/uploads/dune.jpg")
        );
        assert_eq!(
            films[0].cast.as_deref(),
            Some("Regia: Denis Villeneuve. Cast: Timothée Chalamet, Zendaya")
        );
    }

    #[test]
    fn parses_film_page_and_dates() {
        let showtimes = parse_film_page(FILM);
        assert_eq!(
            showtimes,
            vec![
                "sabato 19 Dicembre ore 14:50, 18:15, 22:15".to_string(),
                "domenica 20 Dicembre ore 15:00".to_string(),
            ]
        );
        let mut film = parse_list(LIST).remove(0);
        film.showtimes = Some(showtimes);
        let today = NaiveDate::from_ymd_opt(2026, 12, 19).unwrap();
        let shows = schedule::shows_by_day(&film, today);
        assert_eq!(shows.len(), 2);
        assert_eq!(shows[0].0, today);
        assert_eq!(shows[0].1, vec!["14:50", "18:15", "22:15"]);
        assert_eq!(shows[1].0, NaiveDate::from_ymd_opt(2026, 12, 20).unwrap());
    }
}
