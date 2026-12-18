# Bot Telegram

Il bot mostra i film del giorno in modo interattivo:

1. `/start` → scegli la **provincia** (Treviso, Padova, Pordenone, …)
2. scegli il **cinema**
3. vedi i **film di oggi** con gli orari, e con i pulsanti *Giorno dopo / Giorno prima* sfogli i prossimi 6 giorni.

## Come funziona

```
GitHub Action (ogni giorno)          Bot (gira sempre, sul tuo PC/server)
┌─────────────────────────┐          ┌──────────────────────────────┐
│ cargo run --release     │          │ cargo run --features bot     │
│  ├─ docs/feeds/*.xml    │  push    │   --bin bot                  │
│  └─ docs/data/          │ ───────▶ │ scarica cinemas.json ogni    │
│       cinemas.json      │  GitHub  │ 30 min e risponde agli utenti│
└─────────────────────────┘          └──────────────────────────────┘
```

- Lo **scraper** ora scrive, oltre agli RSS, anche `docs/data/cinemas.json`: ogni cinema con id, nome, provincia e film (con gli orari).
- Il **bot** non fa scraping: legge quel JSON (di default dal file `raw.githubusercontent.com` del branch `main`).
- Gli orari dei vari siti sono scritti in formati diversi: `src/schedule.rs` li interpreta per capire quali film ci sono in un certo giorno. I film senza date riconoscibili compaiono sotto "In programmazione (orari sul sito)".

## 1. Crea il bot su Telegram (una volta sola)

1. Su Telegram apri una chat con **@BotFather**.
2. Scrivi `/newbot`, scegli un nome (es. *Cinema Veneto*) e uno username che finisca con `bot` (es. `cinema_veneto_bot`).
3. BotFather ti risponde con un **token** tipo `123456789:AAH...`. È la password del bot: non metterlo nel codice né su GitHub.
4. (Facoltativo) `/setdescription` e `/setuserpic` per descrizione e immagine.

## 2. Avvia il bot

Serve una macchina sempre accesa con Rust installato (va bene quella del runner self-hosted).

```bash
export TELOXIDE_TOKEN="123456789:AAH..."   # il token di BotFather
export TZ=Europe/Rome                      # così "oggi" è l'ora italiana
cargo run --release --features bot --bin bot
```

Ora apri il tuo bot su Telegram e premi **Avvia** (`/start`).

Il bot usa il *long polling*: non servono porte aperte, domini o certificati.

### Variabili d'ambiente

| Variabile | Obbligatoria | Significato |
|---|---|---|
| `TELOXIDE_TOKEN` | sì | token di BotFather |
| `TZ` | consigliata | fuso orario, `Europe/Rome` |
| `DATA_URL` | no | URL del JSON (default: `https://raw.githubusercontent.com/arkanoider/cinema-scrape/main/docs/data/cinemas.json`) |
| `DATA_FILE` | no | legge un file locale invece di `DATA_URL` (utile se il bot gira nella stessa cartella dello scraper: `DATA_FILE=docs/data/cinemas.json`) |
| `RUST_LOG` | no | livello di log, es. `info` o `debug` |

## 3. Provarlo senza Telegram

Il comando `preview` stampa nel terminale la schermata che il bot mostrerebbe (non serve il token):

```bash
DATA_FILE=docs/data/cinemas.json cargo run --features bot --bin bot -- preview
```

```bash
DATA_FILE=docs/data/cinemas.json cargo run --features bot --bin bot -- preview p:Padova
```

```bash
DATA_FILE=docs/data/cinemas.json cargo run --features bot --bin bot -- preview c:porto-astra:0
```

L'argomento è lo stesso "codice" dei pulsanti: `p:<provincia>` per la lista dei cinema, `c:<id cinema>:<giorni da oggi>` per la programmazione.

## 4. Tenerlo acceso (Linux, systemd)

Crea `/etc/systemd/system/cinema-bot.service`:

```ini
[Unit]
Description=Cinema Telegram bot
After=network-online.target

[Service]
WorkingDirectory=/percorso/di/cinema-scrape
ExecStart=/percorso/di/cinema-scrape/target/release/bot
Environment=TELOXIDE_TOKEN=123456789:AAH...
Environment=TZ=Europe/Rome
Restart=always

[Install]
WantedBy=multi-user.target
```

Poi:

```bash
cargo build --release --features bot --bin bot
```

```bash
sudo systemctl enable --now cinema-bot
```

## Aggiungere un cinema

In `src/main.rs`, dopo lo scraping, aggiungi una riga:

```rust
export.upsert(data::cinema("id-breve", "Nome del cinema", "Provincia", &films));
```

L'`id` deve essere corto (finisce dentro i pulsanti di Telegram, max 64 byte) e senza `:`. Se compare una provincia nuova, il bot la mostra da solo.

Se il nuovo sito scrive gli orari in un formato strano, aggiungi un esempio nei test di `src/schedule.rs` e lancia `cargo test`.
