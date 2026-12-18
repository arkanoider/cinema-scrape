//! Telegram bot that shows today's films, cinema by cinema.
//!
//! Flow: /start → choose a province → choose a cinema → films of the day
//! (with buttons to move to the next/previous days).
//!
//! The bot does not scrape: it reads `docs/data/cinemas.json`, the file the
//! daily GitHub Action produces, and reloads it every 30 minutes.
//!
//! Environment variables:
//! - `TELOXIDE_TOKEN` (required): the token BotFather gave you.
//! - `DATA_URL`  (optional): where to download cinemas.json from
//!   (default: the raw GitHub file of the main branch).
//! - `DATA_FILE` (optional): read a local file instead of `DATA_URL`.
//! - `TZ` (optional): set to `Europe/Rome` so "today" is Italian time.
//!
//! Run: `TELOXIDE_TOKEN=... cargo run --release --features bot --bin bot`

use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::{Datelike, NaiveDate, Weekday};
use cinema_scrape::data::{Cinema, CinemaData};
use cinema_scrape::schedule::{has_dated_showtimes, times_on};
use teloxide::prelude::*;
use teloxide::types::{
    InlineKeyboardButton, InlineKeyboardMarkup, LinkPreviewOptions, MaybeInaccessibleMessage,
    ParseMode,
};
use tokio::sync::RwLock;

const DEFAULT_DATA_URL: &str =
    "https://raw.githubusercontent.com/arkanoider/cinema-scrape/main/docs/data/cinemas.json";
const REFRESH_EVERY: Duration = Duration::from_secs(30 * 60);
/// How many days ahead the user can browse.
const MAX_DAYS_AHEAD: i64 = 6;
/// Telegram messages are limited to 4096 characters.
const MAX_MESSAGE_LEN: usize = 3900;

// ---------------------------------------------------------------------------
// Data loading (with a small in-memory cache)
// ---------------------------------------------------------------------------

struct Store {
    http: reqwest::Client,
    cache: RwLock<Option<(Instant, Arc<CinemaData>)>>,
}

impl Store {
    async fn fetch(&self) -> Result<CinemaData, Box<dyn std::error::Error + Send + Sync>> {
        let text = if let Ok(path) = std::env::var("DATA_FILE") {
            tokio::fs::read_to_string(path).await?
        } else {
            let url = std::env::var("DATA_URL").unwrap_or_else(|_| DEFAULT_DATA_URL.to_string());
            self.http
                .get(url)
                .send()
                .await?
                .error_for_status()?
                .text()
                .await?
        };
        Ok(serde_json::from_str(&text)?)
    }

    /// Current data; reloaded when older than `REFRESH_EVERY`.
    /// If reloading fails, the previous copy keeps being used.
    async fn get(&self) -> Option<Arc<CinemaData>> {
        if let Some((loaded_at, data)) = self.cache.read().await.as_ref()
            && loaded_at.elapsed() < REFRESH_EVERY
        {
            return Some(data.clone());
        }
        match self.fetch().await {
            Ok(data) => {
                let data = Arc::new(data);
                *self.cache.write().await = Some((Instant::now(), data.clone()));
                log::info!("data reloaded: {} cinemas", data.cinemas.len());
                Some(data)
            }
            Err(e) => {
                log::error!("could not load cinema data: {e}");
                self.cache.read().await.as_ref().map(|(_, d)| d.clone())
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Screens (text + keyboard)
// ---------------------------------------------------------------------------

struct Screen {
    text: String,
    keyboard: InlineKeyboardMarkup,
}

fn button(label: impl Into<String>, data: impl Into<String>) -> InlineKeyboardButton {
    InlineKeyboardButton::callback(label.into(), data.into())
}

/// Escape text for Telegram's HTML parse mode.
fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn provinces_screen(data: &CinemaData) -> Screen {
    let rows = data
        .provinces()
        .into_iter()
        .map(|p| vec![button(format!("📍 {p}"), format!("p:{p}"))])
        .collect::<Vec<_>>();
    Screen {
        text: "🎬 <b>Che film danno oggi?</b>\n\nScegli la provincia:".to_string(),
        keyboard: InlineKeyboardMarkup::new(rows),
    }
}

fn cinemas_screen(data: &CinemaData, province: &str) -> Screen {
    let mut rows: Vec<Vec<InlineKeyboardButton>> = data
        .cinemas_in(province)
        .into_iter()
        .map(|c| vec![button(c.name.clone(), format!("c:{}:0", c.id))])
        .collect();
    rows.push(vec![button("⬅️ Province", "home")]);
    Screen {
        text: format!("📍 <b>{}</b>\n\nScegli il cinema:", esc(province)),
        keyboard: InlineKeyboardMarkup::new(rows),
    }
}

fn italian_date(d: NaiveDate) -> String {
    let weekday = match d.weekday() {
        Weekday::Mon => "lunedì",
        Weekday::Tue => "martedì",
        Weekday::Wed => "mercoledì",
        Weekday::Thu => "giovedì",
        Weekday::Fri => "venerdì",
        Weekday::Sat => "sabato",
        Weekday::Sun => "domenica",
    };
    const MONTHS: [&str; 12] = [
        "gennaio",
        "febbraio",
        "marzo",
        "aprile",
        "maggio",
        "giugno",
        "luglio",
        "agosto",
        "settembre",
        "ottobre",
        "novembre",
        "dicembre",
    ];
    format!("{weekday} {} {}", d.day(), MONTHS[d.month0() as usize])
}

fn schedule_screen(cinema: &Cinema, offset: i64) -> Screen {
    let today = chrono::Local::now().date_naive();
    let day = today + chrono::Duration::days(offset);
    let label = match offset {
        0 => "Oggi".to_string(),
        1 => "Domani".to_string(),
        _ => {
            let mut s = italian_date(day);
            s[..1].make_ascii_uppercase();
            s
        }
    };
    let date_line = if offset <= 1 {
        format!("{label}, {}", italian_date(day))
    } else {
        label
    };

    let mut text = format!("🎬 <b>{}</b>\n📅 {}\n", esc(&cinema.name), date_line);

    // Films with at least one show that day, ordered by first show.
    let mut showing: Vec<(&cinema_scrape::Film, Vec<String>)> = cinema
        .films
        .iter()
        .map(|f| (f, times_on(f, day, today)))
        .filter(|(_, t)| !t.is_empty())
        .collect();
    showing.sort_by(|a, b| a.1[0].cmp(&b.1[0]));

    // Films whose showtimes we could not date: listed separately.
    let undated: Vec<&cinema_scrape::Film> = cinema
        .films
        .iter()
        .filter(|f| !has_dated_showtimes(f, today))
        .collect();

    let mut truncated = false;
    if showing.is_empty() {
        text.push_str("\nNessuna proiezione trovata per questo giorno.\n");
    }
    for (film, times) in &showing {
        let mut entry = format!(
            "\n• <a href=\"{}\">{}</a>",
            esc(&film.url),
            esc(&film.title)
        );
        if let Some(min) = film.running_time {
            entry.push_str(&format!(" <i>({min}′)</i>"));
        }
        entry.push_str(&format!("\n   🕒 {}\n", times.join(" · ")));
        if text.len() + entry.len() > MAX_MESSAGE_LEN {
            truncated = true;
            break;
        }
        text.push_str(&entry);
    }

    if !undated.is_empty() && !truncated {
        text.push_str("\n📌 <b>In programmazione</b> (orari sul sito):\n");
        for film in &undated {
            let entry = format!(
                "• <a href=\"{}\">{}</a>\n",
                esc(&film.url),
                esc(&film.title)
            );
            if text.len() + entry.len() > MAX_MESSAGE_LEN {
                truncated = true;
                break;
            }
            text.push_str(&entry);
        }
    }
    if truncated {
        text.push_str("\n… elenco troncato\n");
    }
    if let Some(day) = cinema.updated_at.get(..10) {
        text.push_str(&format!("\n<i>Dati aggiornati al {day}</i>"));
    }

    let mut nav = Vec::new();
    if offset > 0 {
        nav.push(button(
            "◀️ Giorno prima",
            format!("c:{}:{}", cinema.id, offset - 1),
        ));
    }
    if offset < MAX_DAYS_AHEAD {
        nav.push(button(
            "Giorno dopo ▶️",
            format!("c:{}:{}", cinema.id, offset + 1),
        ));
    }
    let rows = vec![
        nav,
        vec![
            button("⬅️ Cinema", format!("p:{}", cinema.province)),
            button("🏠 Province", "home"),
        ],
    ];
    Screen {
        text,
        keyboard: InlineKeyboardMarkup::new(rows),
    }
}

/// Decide which screen a button press leads to.
fn screen_for(data: &CinemaData, callback: &str) -> Screen {
    if let Some(province) = callback.strip_prefix("p:") {
        return cinemas_screen(data, province);
    }
    if let Some(rest) = callback.strip_prefix("c:")
        && let Some((id, offset)) = rest.rsplit_once(':')
        && let Some(cinema) = data.cinema(id)
    {
        let offset = offset.parse::<i64>().unwrap_or(0).clamp(0, MAX_DAYS_AHEAD);
        return schedule_screen(cinema, offset);
    }
    provinces_screen(data)
}

// ---------------------------------------------------------------------------
// Telegram handlers
// ---------------------------------------------------------------------------

type HandlerResult = Result<(), Box<dyn std::error::Error + Send + Sync>>;

fn no_preview() -> LinkPreviewOptions {
    LinkPreviewOptions {
        is_disabled: true,
        url: None,
        prefer_small_media: false,
        prefer_large_media: false,
        show_above_text: false,
    }
}

const UNAVAILABLE: &str = "😕 Dati dei cinema non disponibili al momento, riprova più tardi.";

/// Any message (e.g. /start) shows the province menu.
async fn on_message(bot: Bot, msg: Message, store: Arc<Store>) -> HandlerResult {
    let Some(data) = store.get().await else {
        bot.send_message(msg.chat.id, UNAVAILABLE).await?;
        return Ok(());
    };
    let screen = provinces_screen(&data);
    bot.send_message(msg.chat.id, screen.text)
        .parse_mode(ParseMode::Html)
        .reply_markup(screen.keyboard)
        .await?;
    Ok(())
}

/// A button was pressed: replace the message with the new screen.
async fn on_callback(bot: Bot, q: CallbackQuery, store: Arc<Store>) -> HandlerResult {
    // Stop the loading spinner on the button.
    bot.answer_callback_query(q.id.clone()).await?;

    let Some(MaybeInaccessibleMessage::Regular(message)) = q.message else {
        return Ok(());
    };
    let Some(data) = store.get().await else {
        bot.send_message(message.chat.id, UNAVAILABLE).await?;
        return Ok(());
    };
    let screen = screen_for(&data, q.data.as_deref().unwrap_or("home"));
    let result = bot
        .edit_message_text(message.chat.id, message.id, screen.text)
        .parse_mode(ParseMode::Html)
        .link_preview_options(no_preview())
        .reply_markup(screen.keyboard)
        .await;
    if let Err(e) = result {
        // Pressing a button that leads to the same content is harmless.
        if !e.to_string().contains("message is not modified") {
            return Err(e.into());
        }
    }
    Ok(())
}

#[tokio::main]
async fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    // `bot preview [button]` prints a screen in the terminal, without Telegram.
    // e.g. `cargo run --features bot --bin bot -- preview p:Treviso`
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("preview") {
        let store = Store {
            http: reqwest::Client::new(),
            cache: RwLock::new(None),
        };
        let Some(data) = store.get().await else {
            eprintln!("{UNAVAILABLE}");
            std::process::exit(1);
        };
        let screen = screen_for(&data, args.get(2).map(String::as_str).unwrap_or("home"));
        println!("{}\n", screen.text);
        for row in &screen.keyboard.inline_keyboard {
            let labels: Vec<String> = row.iter().map(|b| format!("[{}]", b.text)).collect();
            println!("{}", labels.join(" "));
        }
        return;
    }

    log::info!("starting cinema bot");

    let bot = Bot::from_env(); // reads TELOXIDE_TOKEN
    let store = Arc::new(Store {
        http: reqwest::Client::new(),
        cache: RwLock::new(None),
    });
    if store.get().await.is_none() {
        log::warn!("no data yet: check DATA_URL / DATA_FILE");
    }

    let handler = dptree::entry()
        .branch(Update::filter_message().endpoint(on_message))
        .branch(Update::filter_callback_query().endpoint(on_callback));

    Dispatcher::builder(bot, handler)
        .dependencies(dptree::deps![store])
        .enable_ctrlc_handler()
        .build()
        .dispatch()
        .await;
}
