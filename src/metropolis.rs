//! Metropolis Cinemas – Bassano del Grappa (VI).
//!
//! `/date-orari` has the whole schedule on one page: in `.table-orari`, each
//! day is a `.tab` ("Sabato 19 Dicembre") followed by a `.content` block with
//! one `.item` per film (title link, then the times). A time can carry a tag,
//! e.g. "21:45(VOS)" for the original language.

use crate::{CinemaScraper, Film};
use reqwest::{Client, header};
use scraper::{ElementRef, Html, Selector};

const URL: &str = "https://www.metropoliscinemas.it/date-orari";

pub struct MetropolisScraper;

impl MetropolisScraper {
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

/// "21:45(VOS)" → "21:45 (VOS)", so the time stays a word of its own.
fn tidy_time(t: &str) -> String {
    match t.find('(') {
        Some(i) => format!("{} {}", t[..i].trim(), &t[i..]),
        None => t.to_string(),
    }
}

fn parse(html: &str) -> Vec<Film> {
    let doc = Html::parse_document(html);
    let table = sel(".table-orari");
    let item = sel(".item");
    let title = sel(".title a[href]");
    let time = sel(".value a");
    let mut films: Vec<Film> = Vec::new();

    for t in doc.select(&table) {
        // Children alternate: .tab (the day), then .content (its films).
        let mut day: Option<String> = None;
        for child in t.children().filter_map(ElementRef::wrap) {
            let classes: Vec<&str> = child.value().classes().collect();
            if classes.contains(&"tab") {
                day = Some(text(child)).filter(|d| !d.is_empty());
                continue;
            }
            let (true, Some(day)) = (classes.contains(&"content"), day.as_ref()) else {
                continue;
            };
            for it in child.select(&item) {
                let Some(link) = it.select(&title).next() else {
                    continue;
                };
                let name = text(link);
                let url = link.value().attr("href").unwrap_or_default().to_string();
                let times: Vec<String> = it
                    .select(&time)
                    .map(|a| tidy_time(&text(a)))
                    .filter(|t| !t.is_empty())
                    .collect();
                if name.is_empty() || url.is_empty() || times.is_empty() {
                    continue;
                }
                let line = format!("{day} ore {}", times.join(", "));
                match films.iter_mut().find(|f| f.url == url) {
                    Some(f) => f.showtimes.get_or_insert_with(Vec::new).push(line),
                    None => films.push(Film {
                        title: name,
                        url,
                        poster_url: None,
                        cast: None,
                        release_date: None,
                        running_time: None,
                        synopsis: None,
                        showtimes: Some(vec![line]),
                    }),
                }
            }
        }
    }
    films
}

#[async_trait::async_trait]
impl CinemaScraper for MetropolisScraper {
    async fn fetch_films(&self, client: &Client) -> Result<Vec<Film>, Box<dyn std::error::Error>> {
        let html = client
            .get(URL)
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
        Ok(parse(&html))
    }

    fn rss_filename(&self) -> String {
        "docs/feeds/vicenza.xml".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use cinema_scrape::schedule;

    const PAGE: &str = r##"
<div class="table-orari">
<div class="tab active"><span>Sabato</span> 19 Dicembre</div>
<div class="content active">
 <div class="item"><div class="title"><a href="https://www.metropoliscinemas.it/eventi/dune-1764">Dune - parte tre</a></div>
  <div class="value"><span><a href="#">17:15</a></span><span><a href="#">22:15</a></span></div></div>
 <div class="item"><div class="title"><a href="https://www.metropoliscinemas.it/eventi/salute-1">Salute!</a></div>
  <div class="value"><span><a href="#">18:00(ANTEPRIMA)</a></span></div></div>
</div>
<div class="tab"><span>Luned&igrave;</span> 21 Dicembre</div>
<div class="content">
 <div class="item"><div class="title"><a href="https://www.metropoliscinemas.it/eventi/dune-1764">Dune - parte tre</a></div>
  <div class="value"><span><a href="#">17:45</a></span><span><a href="#">21:30(VOS)</a></span></div></div>
</div>
</div>"##;

    #[test]
    fn parses_table() {
        let films = parse(PAGE);
        assert_eq!(films.len(), 2);
        assert_eq!(films[0].title, "Dune - parte tre");
        assert_eq!(
            films[0].showtimes.as_ref().unwrap(),
            &vec![
                "Sabato 19 Dicembre ore 17:15, 22:15".to_string(),
                "Lunedì 21 Dicembre ore 17:45, 21:30 (VOS)".to_string(),
            ]
        );

        let today = NaiveDate::from_ymd_opt(2026, 12, 19).unwrap();
        let shows = schedule::shows_by_day(&films[0], today);
        assert_eq!(
            shows,
            vec![
                (today, vec!["17:15".to_string(), "22:15".to_string()]),
                (
                    NaiveDate::from_ymd_opt(2026, 12, 21).unwrap(),
                    vec!["17:45".to_string(), "21:30".to_string()]
                ),
            ]
        );
        let salute = schedule::shows_by_day(&films[1], today);
        assert_eq!(salute, vec![(today, vec!["18:00".to_string()])]);
    }
}
