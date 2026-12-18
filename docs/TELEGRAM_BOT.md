# Bot Telegram

Il bot mostra i film del giorno in modo interattivo:

1. `/start` → scegli la **provincia** (Treviso, Padova, Pordenone, …)
2. scegli il **cinema**
3. vedi i **film di oggi** con gli orari; con *Giorno dopo / Giorno prima* sfogli i prossimi 6 giorni.

## Come funziona

```
Runner di casa (ogni giorno)            Cloudflare Worker (sempre disponibile)
┌──────────────────────────┐            ┌─────────────────────────────────┐
│ scraper Rust             │   commit   │ telegram-bot/src/index.ts       │
│  ├─ docs/feeds/*.xml     │ ─────────▶ │ legge cinemas.json da GitHub    │
│  └─ docs/data/           │  su main   │ (cache 30 min)                  │
│       cinemas.json       │            └───────────────▲─────────────────┘
└──────────────────────────┘                            │ webhook
                                                  Telegram ◀──▶ utenti
```

- Lo **scraper** gira sul runner di casa (per i ban degli IP di GitHub) e scrive `docs/data/cinemas.json`: ogni cinema con id, nome, provincia e film. Per ogni film, `shows` contiene gli orari già interpretati: `[{"date": "2026-12-18", "times": ["16:30", "19:30"]}]`. L'interpretazione dei formati dei vari siti sta in `src/schedule.rs`.
- Il **bot** è un *Cloudflare Worker*: un piccolo programma che Cloudflare esegue solo quando serve. Non c'è niente da tenere acceso.
- **Webhook**: a ogni messaggio o pulsante premuto, Telegram chiama l'indirizzo del worker (`/webhook`), e il worker risponde chiamando le API di Telegram. Un codice segreto (`WEBHOOK_SECRET`) garantisce che solo Telegram possa chiamarlo.
- Il **deploy** è automatico: a ogni push su `main` che tocca `telegram-bot/`, la GitHub Action `Deploy Telegram bot` lo pubblica. Questa Action non contatta i cinema, quindi può girare sui server di GitHub.
- Il piano gratuito di Cloudflare permette 100.000 richieste al giorno: per questo bot il margine è enorme.

## Configurazione (una volta sola)

### 1. Crea il bot su Telegram

1. Apri una chat con **@BotFather** e scrivi `/newbot`.
2. Scegli un nome e uno username che finisca con `bot`.
3. Copia il **token** (`123456789:AAH...`). È la password del bot: non metterlo nel codice né su GitHub.

### 2. Prepara Cloudflare

1. Crea un account gratuito su [dash.cloudflare.com](https://dash.cloudflare.com).
2. Apri **Workers & Pages**. La prima volta ti chiede di scegliere un sottodominio `*.workers.dev`: sceglilo (es. `mario`). Il bot avrà indirizzo `https://cinema-bot.mario.workers.dev`.
3. Copia l'**Account ID**: lo trovi nella pagina *Workers & Pages* (colonna a destra) o nella home dell'account.
4. Crea un **API token**: icona profilo → *My Profile* → *API Tokens* → *Create Token* → modello **Edit Cloudflare Workers** → *Continue to summary* → *Create Token*. Copialo subito: non verrà più mostrato.

### 3. Collega GitHub a Cloudflare

Nel repository: *Settings → Secrets and variables → Actions → New repository secret*. Aggiungi:

| Nome | Valore |
|---|---|
| `CLOUDFLARE_API_TOKEN` | l'API token del punto 2.4 |
| `CLOUDFLARE_ACCOUNT_ID` | l'Account ID del punto 2.3 |

Poi lancia il primo deploy: *Actions → Deploy Telegram bot → Run workflow*. Quando finisce, nel log del passo *Deploy to Cloudflare* trovi l'indirizzo del worker.

### 4. Dai al worker il token del bot

Su Cloudflare: *Workers & Pages → cinema-bot → Settings → Variables and Secrets → Add*. Aggiungi due variabili di tipo **Secret**:

| Nome | Valore |
|---|---|
| `TELEGRAM_TOKEN` | il token di BotFather |
| `WEBHOOK_SECRET` | una stringa casuale a tua scelta, solo lettere, numeri, `_` e `-` (es. il risultato di `openssl rand -hex 32`) |

I secret restano salvati anche nei deploy successivi.

### 5. Collega Telegram al worker

Apri nel browser (con il tuo indirizzo e il tuo `WEBHOOK_SECRET`):

```
https://cinema-bot.mario.workers.dev/setup?secret=IL_TUO_WEBHOOK_SECRET
```

Se vedi `"setWebhook":{"ok":true,...}` è fatto. Apri il bot su Telegram e premi **Avvia**.

> Se avevi avviato la versione precedente del bot sulla macchina di casa, spegnila: `sudo systemctl disable --now cinema-bot`. Un bot con webhook attivo non può essere usato anche in long polling.

## Uso quotidiano

Non c'è niente da fare: lo scraper aggiorna `cinemas.json` ogni mattina e il bot lo rilegge entro 30 minuti.

- **Log del bot:** Cloudflare → *Workers & Pages → cinema-bot → Logs*.
- **Il bot non risponde:** riapri l'indirizzo `/setup?secret=...`; controlla che i due secret del punto 4 ci siano.
- **Dati vecchi o vuoti:** controlla che l'Action *Update RSS feeds* sul runner di casa sia andata a buon fine.
- **Token finito per sbaglio in un commit:** su @BotFather usa `/revoke`, poi aggiorna `TELEGRAM_TOKEN` su Cloudflare.

## Modificare il bot

Il codice sta in `telegram-bot/`:

- `src/screens.ts`: le schermate (testi e pulsanti). Funzioni pure, senza rete.
- `src/index.ts`: riceve i messaggi da Telegram e risponde.
- `test/screens.test.ts`: i test delle schermate.

```bash
cd telegram-bot && npm install
```

```bash
npm test && npm run typecheck
```

Fai il push su `main` e la Action pubblica la nuova versione.

## Aggiungere un cinema

In `src/main.rs` (lo scraper Rust), dopo lo scraping, aggiungi una riga:

```rust
export.upsert(data::cinema("id-breve", "Nome del cinema", "Provincia", &films));
```

L'`id` deve essere corto (finisce dentro i pulsanti di Telegram, max 64 byte) e senza `:`. Se compare una provincia nuova, il bot la mostra da solo: non serve toccare il worker.

Se il nuovo sito scrive gli orari in un formato strano, aggiungi un esempio nei test di `src/schedule.rs` e lancia `cargo test`.
