use crate::{CinemaScraper, Film};
use reqwest::{Client, header};
use serde::Deserialize;

/// How many days to fetch, starting from `showing_date`.
/// The API returns one day per request (and, for today, only the shows
/// that have not started yet).
const DAYS: i64 = 7;

/// Scraper for The Space Cinema (uses JSON API)
pub struct SpaceCinemaScraper {
    cinema_id: u32,
    showing_date: String,
}

impl SpaceCinemaScraper {
    pub fn new(cinema_id: u32, showing_date: String) -> Self {
        Self {
            cinema_id,
            showing_date,
        }
    }
}

#[async_trait::async_trait]
impl CinemaScraper for SpaceCinemaScraper {
    async fn warm_up(&self, client: &Client) -> Result<(), Box<dyn std::error::Error>> {
        // Warm-up request to get fresh cookies/tokens
        client
            .get("https://www.thespacecinema.it/")
            .header(
                header::USER_AGENT,
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) \
                 AppleWebKit/537.36 (KHTML, like Gecko) \
                 Chrome/143.0.0.0 Safari/537.36",
            )
            .send()
            .await?
            .error_for_status()?;
        Ok(())
    }

    async fn fetch_films(&self, client: &Client) -> Result<Vec<Film>, Box<dyn std::error::Error>> {
        let api_url = format!(
            "https://www.thespacecinema.it/api/microservice/showings/cinemas/{}/films",
            self.cinema_id
        );

        #[derive(Debug, Deserialize)]
        struct ApiResponse {
            result: Vec<ApiFilm>,
        }

        #[derive(Debug, Deserialize)]
        #[allow(non_snake_case)]
        struct ApiSession {
            startTime: String,
            endTime: String,
        }

        #[derive(Debug, Deserialize)]
        struct ShowingGroup {
            sessions: Option<Vec<ApiSession>>,
        }

        #[derive(Debug, Deserialize)]
        #[allow(non_snake_case)]
        struct ApiFilm {
            filmTitle: String,
            filmUrl: String,
            posterImageSrc: String,
            cast: String,
            releaseDate: String,
            runningTime: i32,
            synopsisShort: String,
            showingGroups: Option<Vec<ShowingGroup>>,
        }

        /// Extract "HH:MM" from ISO datetime like "2026-02-09T22:45:00"
        fn time_part(s: &str) -> String {
            s.split('T')
                .nth(1)
                .and_then(|t| t.get(..5))
                .unwrap_or(s)
                .to_string()
        }

        /// Format ISO date "2026-02-09" as "09 Febbraio 2026"
        fn format_date_italian(s: &str) -> String {
            const MONTHS: [&str; 12] = [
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
            let date_str = s.get(..10).unwrap_or("");
            let parts: Vec<&str> = date_str.split('-').collect();
            if parts.len() != 3 {
                return s.to_string();
            }
            let year = parts[0];
            let month: usize = parts[1].parse().unwrap_or(0);
            let day = parts[2];
            if month == 0 || month > 12 {
                return s.to_string();
            }
            format!("{} {} {}", day, MONTHS[month - 1], year)
        }

        // First day: the date part of `showing_date` ("YYYY-MM-DDT00:00:00").
        let first_day = chrono::NaiveDate::parse_from_str(
            self.showing_date.get(..10).unwrap_or(""),
            "%Y-%m-%d",
        )
        .unwrap_or_else(|_| chrono::Local::now().date_naive());

        // Films merged across days, keyed by URL, in order of first appearance.
        let mut films: Vec<Film> = Vec::new();

        for offset in 0..DAYS {
            let day = first_day + chrono::Duration::days(offset);
            let showing_date = format!("{}T00:00:00", day.format("%Y-%m-%d"));
            if offset > 0 {
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            }

            let resp = client
                .get(&api_url)
                .header(
                    header::USER_AGENT,
                    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) \
                     AppleWebKit/537.36 (KHTML, like Gecko) \
                     Chrome/143.0.0.0 Safari/537.36",
                )
                .header(header::ACCEPT, "application/json,text/javascript,*/*;q=0.1")
                .query(&[
                    ("showingDate", showing_date.as_str()),
                    ("minEmbargoLevel", "3"),
                    ("includesSession", "true"),
                    ("includeSessionAttributes", "true"),
                ])
                .send()
                .await;
            // One failed day must not lose the others (the first day still
            // reports its error, as before).
            let body = match resp.and_then(|r| r.error_for_status()) {
                Ok(r) => r.text().await?,
                Err(e) if offset == 0 => return Err(e.into()),
                Err(e) => {
                    eprintln!("Space Cinema {showing_date}: {e}");
                    continue;
                }
            };
            let parsed: ApiResponse = match serde_json::from_str(&body) {
                Ok(p) => p,
                Err(e) if offset == 0 => return Err(e.into()),
                Err(e) => {
                    eprintln!("Space Cinema {showing_date}: {e}");
                    continue;
                }
            };

            for f in parsed.result {
                let showtimes: Vec<String> = f
                    .showingGroups
                    .into_iter()
                    .flatten()
                    .filter_map(|g| g.sessions)
                    .flatten()
                    .map(|s| {
                        format!(
                            "{} ore {} - {}",
                            format_date_italian(&s.startTime),
                            time_part(&s.startTime),
                            time_part(&s.endTime)
                        )
                    })
                    .collect();

                match films.iter_mut().find(|x| x.url == f.filmUrl) {
                    Some(existing) => {
                        let all = existing.showtimes.get_or_insert_with(Vec::new);
                        for s in showtimes {
                            if !all.contains(&s) {
                                all.push(s);
                            }
                        }
                    }
                    None => films.push(Film {
                        title: f.filmTitle,
                        url: f.filmUrl,
                        poster_url: Some(f.posterImageSrc),
                        cast: Some(f.cast),
                        release_date: Some(f.releaseDate),
                        running_time: Some(f.runningTime as u32),
                        synopsis: Some(f.synopsisShort),
                        showtimes: if showtimes.is_empty() {
                            None
                        } else {
                            Some(showtimes)
                        },
                    }),
                }
            }
        }

        Ok(films)
    }

    fn rss_filename(&self) -> String {
        format!("docs/feeds/space_cinema_{}.xml", self.cinema_id)
    }
}
