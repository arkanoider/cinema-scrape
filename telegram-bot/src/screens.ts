// Screens of the bot: text + buttons. Pure functions, no network:
// easy to test (see test/screens.test.ts).
//
// Navigation is stateless: every button carries in its `callback_data`
// everything needed to draw the next screen.
//
//   "home"              → list of provinces
//   "p:<province>"      → cinemas of that province
//   "c:<cinemaId>:<n>"  → films of that cinema, n days from today (0 = today)

// ---- Data format (docs/data/cinemas.json, written by the Rust scraper) ----

export interface DayShows {
  date: string; // "YYYY-MM-DD"
  times: string[]; // ["16:30", "19:30"]
}

export interface Film {
  title: string;
  url: string;
  running_time?: number | null;
  shows?: DayShows[];
}

export interface Cinema {
  id: string;
  name: string;
  province: string;
  updated_at: string;
  films: Film[];
}

export interface CinemaData {
  generated_at: string;
  cinemas: Cinema[];
}

// ---- Telegram types (only what we use) ----

export interface Button {
  text: string;
  callback_data: string;
}

export interface Screen {
  text: string; // Telegram HTML
  keyboard: Button[][];
}

/** How many days ahead the user can browse. */
export const MAX_DAYS_AHEAD = 6;
/** Telegram messages are limited to 4096 characters. */
const MAX_MESSAGE_LEN = 3900;

const WEEKDAYS = ["domenica", "lunedì", "martedì", "mercoledì", "giovedì", "venerdì", "sabato"];
const MONTHS = [
  "gennaio", "febbraio", "marzo", "aprile", "maggio", "giugno",
  "luglio", "agosto", "settembre", "ottobre", "novembre", "dicembre",
];

const button = (text: string, callback_data: string): Button => ({ text, callback_data });

/** Escape text for Telegram's HTML parse mode. */
export function esc(s: string): string {
  return s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
}

/** Today's date in Italy, as "YYYY-MM-DD". */
export function todayInRome(now: Date = new Date()): string {
  // en-CA formats dates as YYYY-MM-DD
  return new Intl.DateTimeFormat("en-CA", { timeZone: "Europe/Rome" }).format(now);
}

/** "2026-12-18" + 1 → "2026-12-19" */
export function addDays(date: string, days: number): string {
  const d = new Date(`${date}T12:00:00Z`);
  d.setUTCDate(d.getUTCDate() + days);
  return d.toISOString().slice(0, 10);
}

/** "2026-12-18" → "venerdì 18 dicembre" */
export function italianDate(date: string): string {
  const d = new Date(`${date}T12:00:00Z`);
  return `${WEEKDAYS[d.getUTCDay()]} ${d.getUTCDate()} ${MONTHS[d.getUTCMonth()]}`;
}

/** Cinemas with at least one film: the others (scraper found nothing) are hidden. */
function visibleCinemas(data: CinemaData): Cinema[] {
  return data.cinemas.filter((c) => c.films.length > 0);
}

/** Provinces with at least one visible cinema. */
function provinces(data: CinemaData): string[] {
  return [...new Set(visibleCinemas(data).map((c) => c.province))].sort((a, b) => a.localeCompare(b, "it"));
}

export function provincesScreen(data: CinemaData): Screen {
  return {
    text: "🎬 <b>Che film danno oggi?</b>\n\nScegli la provincia:",
    keyboard: provinces(data).map((p) => [button(`📍 ${p}`, `p:${p}`)]),
  };
}

export function cinemasScreen(data: CinemaData, province: string): Screen {
  const cinemas = visibleCinemas(data)
    .filter((c) => c.province === province)
    .sort((a, b) => a.name.localeCompare(b.name, "it"));
  return {
    text: `📍 <b>${esc(province)}</b>\n\nScegli il cinema:`,
    keyboard: [
      ...cinemas.map((c) => [button(c.name, `c:${c.id}:0`)]),
      [button("⬅️ Province", "home")],
    ],
  };
}

export function scheduleScreen(cinema: Cinema, offset: number, today: string): Screen {
  const day = addDays(today, offset);
  const dateText =
    offset === 0 ? `Oggi, ${italianDate(day)}` :
    offset === 1 ? `Domani, ${italianDate(day)}` :
    italianDate(day).replace(/^./, (c) => c.toUpperCase());

  let text = `🎬 <b>${esc(cinema.name)}</b>\n📅 ${dateText}\n`;

  // Films playing that day, ordered by first show.
  const showing = cinema.films
    .map((film) => ({ film, times: film.shows?.find((s) => s.date === day)?.times }))
    .filter((x): x is { film: Film; times: string[] } => x.times !== undefined)
    .sort((a, b) => (a.times[0] ?? "99").localeCompare(b.times[0] ?? "99"));

  // Films whose showtimes could not be dated: listed separately.
  const undated = cinema.films.filter((f) => !f.shows || f.shows.length === 0);

  let truncated = false;
  const add = (entry: string): boolean => {
    if (text.length + entry.length > MAX_MESSAGE_LEN) {
      truncated = true;
      return false;
    }
    text += entry;
    return true;
  };

  if (showing.length === 0) text += "\nNessuna proiezione trovata per questo giorno.\n";
  for (const { film, times } of showing) {
    let entry = `\n• <a href="${esc(film.url)}">${esc(film.title)}</a>`;
    if (film.running_time) entry += ` <i>(${film.running_time}′)</i>`;
    entry += `\n   🕒 ${times.length > 0 ? times.join(" · ") : "orari sul sito"}\n`;
    if (!add(entry)) break;
  }

  if (undated.length > 0 && !truncated) {
    add("\n📌 <b>In programmazione</b> (orari sul sito):\n");
    for (const film of undated) {
      if (!add(`• <a href="${esc(film.url)}">${esc(film.title)}</a>\n`)) break;
    }
  }
  if (truncated) text += "\n… elenco troncato\n";
  if (cinema.updated_at) text += `\n<i>Dati aggiornati al ${esc(cinema.updated_at.slice(0, 10))}</i>`;

  const nav: Button[] = [];
  if (offset > 0) nav.push(button("◀️ Giorno prima", `c:${cinema.id}:${offset - 1}`));
  if (offset < MAX_DAYS_AHEAD) nav.push(button("Giorno dopo ▶️", `c:${cinema.id}:${offset + 1}`));

  return {
    text,
    keyboard: [
      nav,
      [button("⬅️ Cinema", `p:${cinema.province}`), button("🏠 Province", "home")],
    ],
  };
}

/** Which screen a button press (its callback_data) leads to. */
export function screenFor(data: CinemaData, callback: string, today: string): Screen {
  if (callback.startsWith("p:")) return cinemasScreen(data, callback.slice(2));
  const m = /^c:(.+):(\d+)$/.exec(callback);
  if (m) {
    const cinema = data.cinemas.find((c) => c.id === m[1]);
    if (cinema) {
      const offset = Math.min(Number(m[2]), MAX_DAYS_AHEAD);
      return scheduleScreen(cinema, offset, today);
    }
  }
  return provincesScreen(data);
}
