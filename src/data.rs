//! Structured export of the scraped data (`docs/data/cinemas.json`).
//!
//! The RSS feeds are great for feed readers, but a bot (or any other client)
//! needs structured data: which cinema, in which province, which films.
//! This module defines that JSON format and the helpers to read/write it.

use crate::Film;
use crate::schedule;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Default location of the JSON export (served by GitHub Pages like the feeds).
pub const DATA_PATH: &str = "docs/data/cinemas.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Cinema {
    /// Short stable identifier, used e.g. in Telegram buttons (keep it short, ASCII).
    pub id: String,
    pub name: String,
    /// Province / city used to group cinemas (e.g. "Treviso", "Padova").
    pub province: String,
    /// When this cinema was last scraped (RFC 3339).
    pub updated_at: String,
    pub films: Vec<ExportFilm>,
}

/// A film as exported: all the scraped fields, plus `shows`, the showtimes
/// already interpreted by [`schedule`] (so clients don't have to parse the
/// free-text `showtimes` themselves).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportFilm {
    #[serde(flatten)]
    pub film: Film,
    /// One entry per day, sorted by date. Empty if no date could be recognised.
    #[serde(default)]
    pub shows: Vec<DayShows>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DayShows {
    /// "YYYY-MM-DD"
    pub date: String,
    /// Start times "HH:MM" (24h), sorted. May be empty if only the day is known.
    pub times: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CinemaData {
    /// When the file was last written (RFC 3339).
    pub generated_at: String,
    pub cinemas: Vec<Cinema>,
}

impl CinemaData {
    /// Load an existing export, or an empty one if the file is missing/invalid.
    pub fn load_or_default(path: impl AsRef<Path>) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    /// Insert or replace a cinema (matched by `id`).
    ///
    /// Running the scraper with `--feed padova` only refreshes the Padova
    /// cinemas: the others already in the file are kept.
    pub fn upsert(&mut self, cinema: Cinema) {
        match self.cinemas.iter_mut().find(|c| c.id == cinema.id) {
            Some(existing) => *existing = cinema,
            None => self.cinemas.push(cinema),
        }
    }

    /// Remove a cinema (matched by `id`), if present.
    pub fn remove(&mut self, id: &str) {
        self.cinemas.retain(|c| c.id != id);
    }

    pub fn save(&mut self, path: impl AsRef<Path>) -> Result<(), Box<dyn std::error::Error>> {
        let path = path.as_ref();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        self.generated_at = chrono::Local::now().to_rfc3339();
        self.cinemas
            .sort_by(|a, b| (&a.province, &a.name).cmp(&(&b.province, &b.name)));
        std::fs::write(path, serde_json::to_string_pretty(self)?)?;
        Ok(())
    }
}

/// Helper used by `main.rs`: builds a [`Cinema`] stamped with the current time.
pub fn cinema(id: &str, name: &str, province: &str, films: &[Film]) -> Cinema {
    Cinema {
        id: id.to_string(),
        name: name.to_string(),
        province: province.to_string(),
        updated_at: chrono::Local::now().to_rfc3339(),
        films: films.iter().map(export_film).collect(),
    }
}

fn export_film(film: &Film) -> ExportFilm {
    let today = chrono::Local::now().date_naive();
    ExportFilm {
        film: film.clone(),
        shows: schedule::shows_by_day(film, today)
            .into_iter()
            .map(|(date, times)| DayShows {
                date: date.format("%Y-%m-%d").to_string(),
                times,
            })
            .collect(),
    }
}
