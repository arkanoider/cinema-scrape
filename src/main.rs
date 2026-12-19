mod berlinale;
mod cinema_edera;
mod cinema_padova;
mod cinema_trieste_scraper;
mod cinemazero;
mod cineplex_moderno;
mod cinergia_conegliano;
mod lumiere;
mod enrico_pizzuti;
mod metropolis;
mod multi_astra;
mod new_bev;
mod officinema;
mod porto_astra;
mod rassegne_cristallo;
mod rassegne_edera;
mod space_cinema;
mod vista_theatre;

use berlinale::BerlinaleScraper;
use cinema_edera::CinemaEderaScraper;
use cinema_padova::FeedPadovaScraper;
use cinema_scrape::data::{self, CinemaData};
use cinema_scrape::{CinemaScraper, Film, generate_rss, generate_rss_merged};
use cinema_trieste_scraper::CinemaTriesteScraper;
use cinemazero::CinemazeroScraper;
use cineplex_moderno::CineplexModernoScraper;
use cinergia_conegliano::CinergiaConeglianoScraper;
use clap::{Parser, ValueEnum};
use enrico_pizzuti::EnricoPizzutiScraper;
use lumiere::LumiereScraper;
use metropolis::MetropolisScraper;
use multi_astra::MultiAstraScraper;
use new_bev::NewBevScraper;
use officinema::OfficinemaScraper;
use porto_astra::PortoAstraScraper;
use rassegne_cristallo::RassegneScraperCristallo;
use rassegne_edera::RassegneScraperEdera;
use space_cinema::SpaceCinemaScraper;
use std::fs;
use vista_theatre::VistaTheatreScraper;

/// Which single feed to generate. If omitted, all feeds are generated.
#[derive(Clone, PartialEq, ValueEnum)]
#[value(rename_all = "lowercase")]
enum Feed {
    Multisala,
    Padova,
    Belluno,
    Vicenza,
    Trieste,
    Rassegne,
    Berlinale,
    Tarantino,
    VistaTheatre,
}

/// Cinemas scraped for the RSS feeds but not exported for the Telegram bot.
const NOT_IN_BOT: [&str; 3] = ["cristallo-rassegne", "new-beverly", "vista"];

#[derive(Parser)]
struct Args {
    /// Generate only this feed (default: all feeds)
    #[arg(long)]
    feed: Option<Feed>,
}

fn print_films(films: &[Film]) {
    for film in films {
        println!("TITLE       : {}", film.title);
        println!("URL         : {}", film.url);
        if let Some(ref poster) = film.poster_url {
            println!("POSTER      : {}", poster);
        }
        if let Some(ref cast) = film.cast {
            println!("CAST        : {}", cast);
        }
        if let Some(ref date) = film.release_date {
            println!("RELEASE DATE: {}", date);
        }
        if let Some(time) = film.running_time {
            println!("RUNTIME     : {} min", time);
        }
        if let Some(ref synopsis) = film.synopsis {
            println!("SYNOPSIS    : {}", synopsis);
        }
        if let Some(ref showtimes) = film.showtimes {
            for s in showtimes {
                println!("ORARIO      : {}", s);
            }
        }
        println!();
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    fs::create_dir_all("docs/feeds")?;
    let client = reqwest::Client::builder().cookie_store(true).build()?;
    let feed_filter = Args::parse().feed;
    // Structured export for the Telegram bot (merged with the existing file,
    // so running a single --feed keeps the other cinemas).
    let mut export = CinemaData::load_or_default(data::DATA_PATH);
    // Still in the RSS feeds, but no longer offered by the bot. The file is
    // merged across runs, so entries written by older runs are removed here.
    for id in NOT_IN_BOT {
        export.remove(id);
    }

    const SPACE_NAME: &str = "The Space Cinema - Silea";
    const EDERA_NAME: &str = "Cinema Multisala Edera";
    const MANZONI_NAME: &str = "Cinema Multisala Manzoni";
    const CINERGIA_NAME: &str = "Cinergia Conegliano";
    const PIZZUTI_NAME: &str = "Circolo Enrico Pizzuti";
    const CINEMAZERO_NAME: &str = "Cinemazero Pordenone";

    // --- multisala ---
    if feed_filter.is_none() || feed_filter.as_ref() == Some(&Feed::Multisala) {
        let showing_date = std::env::var("SHOWING_DATE")
            .unwrap_or_else(|_| chrono::Local::now().format("%Y-%m-%dT00:00:00").to_string());
        let space_scraper = SpaceCinemaScraper::new(1009, showing_date);
        let edera_scraper = CinemaEderaScraper::new(
            "https://www.cinemaedera.it/i-film-della-settimana.html".to_string(),
        );
        let manzoni_scraper = CinemaEderaScraper::new(
            "https://www.cinemamanzoni.it/i-film-della-settimana.html".to_string(),
        );
        let cinergia_scraper =
            CinergiaConeglianoScraper::new("https://coneglianocinergia.18tickets.it/".to_string());
        let cinemazero_scraper =
            CinemazeroScraper::new("https://cinemazero.it/programmazione/".to_string());

        println!("=== Fetching from The Space Cinema ===\n");
        space_scraper.warm_up(&client).await?;
        let space_films = space_scraper.fetch_films(&client).await.unwrap_or_default();
        print_films(&space_films);

        println!("\n=== Fetching from Cinema Edera ===\n");
        let edera_films = edera_scraper.fetch_films(&client).await.unwrap_or_default();
        print_films(&edera_films);

        println!("\n=== Fetching from Cinema Manzoni ===\n");
        let manzoni_films = manzoni_scraper
            .fetch_films(&client)
            .await
            .unwrap_or_default();
        print_films(&manzoni_films);

        println!("\n=== Fetching from Cinergia Conegliano ===\n");
        let cinergia_films = cinergia_scraper
            .fetch_films(&client)
            .await
            .unwrap_or_default();
        print_films(&cinergia_films);

        println!("\n=== Fetching from Cinemazero Pordenone ===\n");
        let cinemazero_films = cinemazero_scraper
            .fetch_films(&client)
            .await
            .unwrap_or_default();
        print_films(&cinemazero_films);

        let rss_xml = generate_rss_merged(
            "Film in programmazione",
            "https://github.com/",
            "RSS unificato: The Space Cinema (Silea), Cinema Multisala Edera, Cinema Manzoni, Cinergia Conegliano, Cinemazero Pordenone.",
            &[
                (SPACE_NAME, space_films.as_slice()),
                (EDERA_NAME, edera_films.as_slice()),
                (MANZONI_NAME, manzoni_films.as_slice()),
                (CINERGIA_NAME, cinergia_films.as_slice()),
                (CINEMAZERO_NAME, cinemazero_films.as_slice()),
            ],
        )?;
        export.upsert(data::cinema(
            "space-silea",
            SPACE_NAME,
            "Treviso",
            &space_films,
        ));
        export.upsert(data::cinema("edera", EDERA_NAME, "Treviso", &edera_films));
        export.upsert(data::cinema(
            "manzoni",
            MANZONI_NAME,
            "Treviso",
            &manzoni_films,
        ));
        export.upsert(data::cinema(
            "cinergia",
            CINERGIA_NAME,
            "Treviso",
            &cinergia_films,
        ));
        export.upsert(data::cinema(
            "cinemazero",
            CINEMAZERO_NAME,
            "Pordenone",
            &cinemazero_films,
        ));

        let feed_path = "docs/feeds/multisala.xml";
        fs::write(feed_path, rss_xml)?;
        println!("✓ Merged RSS feed saved to: {}", feed_path);
    }

    // --- padova ---
    if feed_filter.is_none() || feed_filter.as_ref() == Some(&Feed::Padova) {
        let padova_scraper =
            FeedPadovaScraper::new("https://www.cinemarex.it/programmazione".to_string());
        let porto_astra_scraper =
            PortoAstraScraper::new("https://portoastra.it/questa-settimana/".to_string());
        let cineplex_moderno_scraper =
            CineplexModernoScraper::new("https://pv.cineplexmoderno.18tickets.it".to_string());
        let multi_astra_scraper =
            MultiAstraScraper::new("https://multiastra.it/film-della-settimana/".to_string());

        println!("\n=== Fetching from Cinema Rex Padova ===\n");
        let padova_films = match padova_scraper.fetch_films(&client).await {
            Ok(films) => films,
            Err(e) => {
                eprintln!("Error fetching Cinema Rex Padova films: {e}");
                Vec::new()
            }
        };
        print_films(&padova_films);

        println!("\n=== Fetching from Cinema Porto Astra Padova ===\n");
        let porto_astra_films = porto_astra_scraper
            .fetch_films(&client)
            .await
            .unwrap_or_default();
        print_films(&porto_astra_films);

        println!("\n=== Fetching from Cineplex Moderno Due Carrare Padova ===\n");
        let cineplex_moderno_films = cineplex_moderno_scraper
            .fetch_films(&client)
            .await
            .unwrap_or_default();
        print_films(&cineplex_moderno_films);

        println!("\n=== Fetching from Multi Astra Padova ===\n");
        let multi_astra_films = multi_astra_scraper
            .fetch_films(&client)
            .await
            .unwrap_or_default();
        print_films(&multi_astra_films);

        let padova_rss_xml = generate_rss_merged(
            "Film in programmazione a Padova",
            "https://portoastra.it/questa-settimana/",
            "Programmazione Cinema Rex Padova, Cinema Porto Astra, Cineplex Moderno Due Carrare e Multi Astra.",
            &[
                ("Cinema Rex Padova", padova_films.as_slice()),
                ("Cinema Porto Astra", porto_astra_films.as_slice()),
                (
                    "Cineplex Moderno Due Carrare",
                    cineplex_moderno_films.as_slice(),
                ),
                ("Multi Astra Padova", multi_astra_films.as_slice()),
            ],
        )?;
        export.upsert(data::cinema(
            "rex-padova",
            "Cinema Rex Padova",
            "Padova",
            &padova_films,
        ));
        export.upsert(data::cinema(
            "porto-astra",
            "Cinema Porto Astra",
            "Padova",
            &porto_astra_films,
        ));
        export.upsert(data::cinema(
            "cineplex-moderno",
            "Cineplex Moderno Due Carrare",
            "Padova",
            &cineplex_moderno_films,
        ));
        export.upsert(data::cinema(
            "multi-astra",
            "Multi Astra Padova",
            "Padova",
            &multi_astra_films,
        ));

        let padova_feed_path = padova_scraper.rss_filename();
        fs::write(&padova_feed_path, padova_rss_xml)?;
        println!("✓ Padova RSS feed saved to: {}", padova_feed_path);
    }

    // --- belluno ---
    if feed_filter.is_none() || feed_filter.as_ref() == Some(&Feed::Belluno) {
        const OFFICINEMA_NAME: &str = "Officinema Feltre";
        const ITALIA_NAME: &str = "Cinema Italia Belluno";
        const LUMIERE_NAME: &str = "Cinema Lumière Belluno";
        let officinema_scraper = OfficinemaScraper::new();

        println!("\n=== Fetching from Officinema Feltre ===\n");
        let officinema_films = match officinema_scraper.fetch_films(&client).await {
            Ok(films) => films,
            Err(e) => {
                eprintln!("Error fetching Officinema films: {e}");
                Vec::new()
            }
        };
        print_films(&officinema_films);

        // Same 18tickets layout as Cineplex Moderno: that scraper works as is.
        println!("\n=== Fetching from Cinema Italia Belluno ===\n");
        let italia_scraper =
            CineplexModernoScraper::new("https://italiabelluno.18tickets.it".to_string());
        let italia_films = italia_scraper
            .fetch_films(&client)
            .await
            .unwrap_or_default();
        print_films(&italia_films);

        println!("\n=== Fetching from Cinema Lumière Belluno ===\n");
        let lumiere_films = match LumiereScraper::new().fetch_films(&client).await {
            Ok(films) => films,
            Err(e) => {
                eprintln!("Error fetching Cinema Lumière films: {e}");
                Vec::new()
            }
        };
        print_films(&lumiere_films);

        let belluno_rss_xml = generate_rss_merged(
            "Film in programmazione in provincia di Belluno",
            "https://www.officinema.it/",
            "Programmazione Officinema Feltre, Cinema Italia Belluno e Cinema Lumière Belluno.",
            &[
                (OFFICINEMA_NAME, officinema_films.as_slice()),
                (ITALIA_NAME, italia_films.as_slice()),
                (LUMIERE_NAME, lumiere_films.as_slice()),
            ],
        )?;
        export.upsert(data::cinema(
            "lumiere-belluno",
            LUMIERE_NAME,
            "Belluno",
            &lumiere_films,
        ));
        export.upsert(data::cinema(
            "italia-belluno",
            ITALIA_NAME,
            "Belluno",
            &italia_films,
        ));
        export.upsert(data::cinema(
            "officinema",
            OFFICINEMA_NAME,
            "Belluno",
            &officinema_films,
        ));

        let belluno_feed_path = officinema_scraper.rss_filename();
        fs::write(&belluno_feed_path, belluno_rss_xml)?;
        println!("✓ Belluno RSS feed saved to: {}", belluno_feed_path);
    }

    // --- vicenza ---
    if feed_filter.is_none() || feed_filter.as_ref() == Some(&Feed::Vicenza) {
        const METROPOLIS_NAME: &str = "Metropolis Bassano del Grappa";
        let metropolis_scraper = MetropolisScraper::new();

        println!("\n=== Fetching from Metropolis Cinemas Bassano ===\n");
        let metropolis_films = match metropolis_scraper.fetch_films(&client).await {
            Ok(films) => films,
            Err(e) => {
                eprintln!("Error fetching Metropolis films: {e}");
                Vec::new()
            }
        };
        print_films(&metropolis_films);

        let vicenza_rss_xml = generate_rss_merged(
            "Film in programmazione in provincia di Vicenza",
            "https://www.metropoliscinemas.it/date-orari",
            "Programmazione Metropolis Cinemas Bassano del Grappa.",
            &[(METROPOLIS_NAME, metropolis_films.as_slice())],
        )?;
        export.upsert(data::cinema(
            "metropolis",
            METROPOLIS_NAME,
            "Vicenza",
            &metropolis_films,
        ));

        let vicenza_feed_path = metropolis_scraper.rss_filename();
        fs::write(&vicenza_feed_path, vicenza_rss_xml)?;
        println!("✓ Vicenza RSS feed saved to: {}", vicenza_feed_path);
    }

    // --- trieste ---
    if feed_filter.is_none() || feed_filter.as_ref() == Some(&Feed::Trieste) {
        let trieste_scraper = CinemaTriesteScraper::new();

        println!("\n=== Fetching from Cinema Ariston Trieste (La Cappella Underground) ===\n");
        let trieste_films = trieste_scraper
            .fetch_films(&client)
            .await
            .unwrap_or_default();
        print_films(&trieste_films);

        let trieste_rss_xml = generate_rss(
            &trieste_films,
            "Cinema Ariston Trieste - La Cappella Underground",
            "https://www.lacappellaunderground.org/ariston/programma/",
            "Programmazione Cinema Ariston - La Cappella Underground",
        )?;
        export.upsert(data::cinema(
            "ariston-trieste",
            "Cinema Ariston Trieste",
            "Trieste",
            &trieste_films,
        ));

        let trieste_feed_path = trieste_scraper.rss_filename();
        fs::write(&trieste_feed_path, trieste_rss_xml)?;
        println!("✓ Trieste RSS feed saved to: {}", trieste_feed_path);
    }

    // --- rassegne ---
    if feed_filter.is_none() || feed_filter.as_ref() == Some(&Feed::Rassegne) {
        let rassegne_scraper = RassegneScraperCristallo::new(
            "https://www.cinemacristallo.com/rassegna-film-dautore/".to_string(),
        );
        let edera_rassegne_scraper =
            RassegneScraperEdera::new("https://www.cinemaedera.it/rassegne.html".to_string());
        let pizzuti_scraper =
            EnricoPizzutiScraper::new("https://www.enricopizzuti.it/".to_string());

        println!("\n=== Fetching from Cinema Cristallo Oderzo - Rassegna Film d'Autore ===\n");
        let rassegne_films = rassegne_scraper
            .fetch_films(&client)
            .await
            .unwrap_or_default();
        print_films(&rassegne_films);

        println!("\n=== Fetching from Cinema Edera - Rassegne ===\n");
        let edera_rassegne_films = edera_rassegne_scraper
            .fetch_films(&client)
            .await
            .unwrap_or_default();
        print_films(&edera_rassegne_films);

        println!("\n=== Fetching from Circolo Enrico Pizzuti ===\n");
        let pizzuti_films = pizzuti_scraper
            .fetch_films(&client)
            .await
            .unwrap_or_default();
        print_films(&pizzuti_films);

        let rassegne_rss_xml = generate_rss_merged(
            "Rassegne",
            "https://github.com/",
            "Rassegne di Cinema Cristallo Oderzo, Cinema Edera e Circolo Enrico Pizzuti.",
            &[
                ("Cinema Cristallo Oderzo", rassegne_films.as_slice()),
                ("Cinema Edera", edera_rassegne_films.as_slice()),
                (PIZZUTI_NAME, pizzuti_films.as_slice()),
            ],
        )?;
        export.upsert(data::cinema(
            "edera-rassegne",
            "Cinema Edera (rassegne)",
            "Treviso",
            &edera_rassegne_films,
        ));
        export.upsert(data::cinema(
            "pizzuti",
            PIZZUTI_NAME,
            "Treviso",
            &pizzuti_films,
        ));

        let rassegne_feed_path = rassegne_scraper.rss_filename();
        fs::write(&rassegne_feed_path, rassegne_rss_xml)?;
        println!("✓ Rassegne RSS feed saved to: {}", rassegne_feed_path);
    }

    // --- berlinale ---
    if feed_filter.is_none() || feed_filter.as_ref() == Some(&Feed::Berlinale) {
        let berlinale_scraper = BerlinaleScraper::new(
            "https://www.berlinale.de/en/programme/on-sale-from-today.html".to_string(),
        );

        println!("\n=== Fetching from Berlinale ===\n");
        let berlinale_films = berlinale_scraper
            .fetch_films(&client)
            .await
            .unwrap_or_default();
        print_films(&berlinale_films);

        let berlinale_rss_xml = generate_rss(
            &berlinale_films,
            "Berlinale - Berlin International Film Festival",
            "https://www.berlinale.de/en/programme/on-sale-from-today.html",
            "Films in the Berlinale programme (on sale / in programme).",
        )?;
        export.upsert(data::cinema(
            "berlinale",
            "Berlinale",
            "Berlino",
            &berlinale_films,
        ));

        let berlinale_feed_path = berlinale_scraper.rss_filename();
        fs::write(&berlinale_feed_path, berlinale_rss_xml)?;
        println!("✓ Berlinale RSS feed saved to: {}", berlinale_feed_path);
    }

    // --- tarantino ---
    if feed_filter.is_none() || feed_filter.as_ref() == Some(&Feed::Tarantino) {
        let new_bev_scraper = NewBevScraper::new();

        println!("\n=== Fetching from The New Beverly Cinema ===\n");
        let new_bev_films = new_bev_scraper
            .fetch_films(&client)
            .await
            .unwrap_or_default();
        print_films(&new_bev_films);

        let new_bev_rss_xml = generate_rss(
            &new_bev_films,
            "The New Beverly Cinema",
            "https://thenewbev.com/schedule/",
            "Schedule and program for The New Beverly Cinema (Quentin Tarantino's revival theater in Los Angeles).",
        )?;

        let new_bev_feed_path = new_bev_scraper.rss_filename();
        fs::write(&new_bev_feed_path, new_bev_rss_xml)?;
        println!("✓ New Beverly RSS feed saved to: {}", new_bev_feed_path);
    }

    // --- vista theatre ---
    if feed_filter.is_none() || feed_filter.as_ref() == Some(&Feed::VistaTheatre) {
        let vista_scraper =
            VistaTheatreScraper::new("https://www.vistatheaterhollywood.com/".to_string());

        println!("\n=== Fetching from Vista Theater Hollywood ===\n");
        let vista_films = vista_scraper.fetch_films(&client).await.unwrap_or_default();
        print_films(&vista_films);

        let vista_rss_xml = generate_rss(
            &vista_films,
            "Vista Theater Hollywood",
            "https://www.vistatheaterhollywood.com/",
            "Now playing at Vista Theater Hollywood — 35mm and 70mm presentations.",
        )?;

        let vista_feed_path = vista_scraper.rss_filename();
        fs::write(&vista_feed_path, vista_rss_xml)?;
        println!("✓ Vista Theatre RSS feed saved to: {}", vista_feed_path);
    }

    export.save(data::DATA_PATH)?;
    println!("✓ JSON data saved to: {}", data::DATA_PATH);

    Ok(())
}
