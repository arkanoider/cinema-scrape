//! Helpers shared by the scrapers of cinemas on the 18tickets platform
//! (Cinergia Conegliano, Cineplex Moderno).
//!
//! A film page `/film/<id>?ref_date=YYYY-MM-DD` only lists the shows of ONE
//! day: the requested one or, if the film is not on that day, the first day
//! available. The page also lists the days the film is on (`#date-baloons-show`),
//! so we request the page once more for each of those days.
//!
//! The site answers "429 Too Many Requests" after ~10 quick requests, so
//! every request goes through [`get`], which waits between requests and
//! retries after a 429.

use reqwest::{Client, StatusCode, header};
use scraper::{Html, Selector};
use std::time::Duration;

/// Pause before every request (at 2 s the site still sent an occasional 429).
const PAUSE: Duration = Duration::from_secs(3);
/// Wait after a 429 before trying again.
const BACKOFF: Duration = Duration::from_secs(30);
const MAX_RETRIES: u32 = 2;

/// GET a page politely: pause first, retry on 429. `None` on failure.
pub async fn get(client: &Client, url: &str, user_agent: &str) -> Option<String> {
    for attempt in 0..=MAX_RETRIES {
        tokio::time::sleep(if attempt == 0 { PAUSE } else { BACKOFF }).await;
        let resp = match client
            .get(url)
            .header(header::USER_AGENT, user_agent)
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                eprintln!("18tickets: {url}: {e}");
                return None;
            }
        };
        if resp.status() == StatusCode::TOO_MANY_REQUESTS {
            eprintln!("18tickets: {url}: 429, waiting {}s", BACKOFF.as_secs());
            continue;
        }
        return match resp.error_for_status() {
            Ok(r) => r.text().await.ok(),
            Err(e) => {
                eprintln!("18tickets: {url}: {e}");
                None
            }
        };
    }
    None
}

fn attr_values(html: &str, selector: &str, attr: &str) -> Vec<String> {
    let doc = Html::parse_document(html);
    let Ok(sel) = Selector::parse(selector) else {
        return Vec::new();
    };
    doc.select(&sel)
        .filter_map(|e| e.value().attr(attr))
        .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|s| !s.is_empty())
        .collect()
}

/// Days the film is on, from the film page's day picker (`YYYY-MM-DD`).
/// The first element is the day currently shown on the page, if marked.
pub fn film_dates(film_html: &str) -> (Option<String>, Vec<String>) {
    let shown = attr_values(
        film_html,
        "#date-baloons-show .select-date.selected[data-target]",
        "data-target",
    )
    .into_iter()
    .next();
    let all = attr_values(
        film_html,
        "#date-baloons-show .select-date[data-target]",
        "data-target",
    );
    (shown, all)
}

/// Shows listed on a film page, e.g. "Sabato 19/12/2026 ore 20:50"
/// (from the `data-date-extended` attribute of each projection link).
pub fn projections(film_html: &str) -> Vec<String> {
    attr_values(film_html, "[data-date-extended]", "data-date-extended")
}

/// All the shows of a film, every day it is on, without duplicates.
/// `first_page` is the film page already downloaded.
pub async fn all_projections(
    client: &Client,
    base_url: &str,
    film_id: &str,
    first_page: &str,
    user_agent: &str,
) -> Vec<String> {
    let mut all = projections(first_page);
    let (shown, dates) = film_dates(first_page);
    for date in dates {
        if shown.as_ref() == Some(&date) {
            continue; // already in first_page
        }
        let url = format!("{base_url}/film/{film_id}?ref_date={date}");
        if let Some(html) = get(client, &url, user_agent).await {
            for s in projections(&html) {
                if !all.contains(&s) {
                    all.push(s);
                }
            }
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_film_page() {
        let film = r#"
            <div id='date-baloons-show'>
              <div class='m18-day-elem select-date'><div>Tutte</div></div>
              <div class='m18-day-elem select-date selected' data-target='2026-12-19'></div>
              <div class='m18-day-elem select-date' data-target='2026-12-20'></div>
            </div>
            <a class='film-projection' data-date-extended='Sabato 19/12/2026 ore 20:50'></a>
            <a class='film-projection' data-date-extended='Sabato  19/12/2026 ore 22:10'></a>"#;
        assert_eq!(
            film_dates(film),
            (
                Some("2026-12-19".to_string()),
                vec!["2026-12-19".to_string(), "2026-12-20".to_string()]
            )
        );
        assert_eq!(
            projections(film),
            vec!["Sabato 19/12/2026 ore 20:50", "Sabato 19/12/2026 ore 22:10"]
        );
    }
}
