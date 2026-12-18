import { test } from "node:test";
import assert from "node:assert/strict";
import {
  type CinemaData,
  addDays,
  esc,
  italianDate,
  screenFor,
  todayInRome,
} from "../src/screens.ts";

const oneFilm = { title: "Film", url: "https://example.org/f", shows: [] };

const data: CinemaData = {
  generated_at: "2026-12-18T08:00:00+01:00",
  cinemas: [
    {
      id: "porto-astra",
      name: "Cinema Porto Astra",
      province: "Padova",
      updated_at: "2026-12-18T08:00:00+01:00",
      films: [
        {
          title: "Late film",
          url: "https://example.org/late",
          running_time: 120,
          shows: [{ date: "2026-12-18", times: ["21:00"] }],
        },
        {
          title: "Early <film> & co",
          url: "https://example.org/early",
          shows: [
            { date: "2026-12-18", times: ["16:30", "19:30"] },
            { date: "2026-12-19", times: ["18:00"] },
          ],
        },
        { title: "No dates", url: "https://example.org/nodates", shows: [] },
      ],
    },
    { id: "edera", name: "Edera", province: "Treviso", updated_at: "", films: [oneFilm] },
    { id: "astra", name: "Astra", province: "Padova", updated_at: "", films: [oneFilm] },
    // No films (scraper found nothing): hidden, and so is a province with only such cinemas.
    { id: "empty", name: "Empty", province: "Padova", updated_at: "", films: [] },
    { id: "berlinale", name: "Berlinale", province: "Berlino", updated_at: "", films: [] },
  ],
};

const TODAY = "2026-12-18";
const labels = (rows: { text: string }[][]) => rows.map((r) => r.map((b) => b.text));

test("dates", () => {
  assert.equal(addDays("2026-12-31", 1), "2027-01-01");
  assert.equal(italianDate("2026-12-18"), "venerdì 18 dicembre");
  assert.equal(todayInRome(new Date("2026-12-18T23:30:00Z")), "2026-12-19"); // already 00:30 in Rome
  assert.equal(esc(`a<b>&"c"`), "a&lt;b&gt;&amp;&quot;c&quot;");
});

test("home lists provinces sorted", () => {
  const s = screenFor(data, "home", TODAY);
  assert.deepEqual(labels(s.keyboard), [["📍 Padova"], ["📍 Treviso"]]);
  assert.equal(s.keyboard[0][0].callback_data, "p:Padova");
});

test("province lists its cinemas", () => {
  const s = screenFor(data, "p:Padova", TODAY);
  assert.deepEqual(labels(s.keyboard), [["Astra"], ["Cinema Porto Astra"], ["⬅️ Province"]]);
  assert.equal(s.keyboard[1][0].callback_data, "c:porto-astra:0");
});

test("today's schedule: sorted by first show, escaped, undated listed", () => {
  const s = screenFor(data, "c:porto-astra:0", TODAY);
  assert.match(s.text, /Oggi, venerdì 18 dicembre/);
  assert.ok(s.text.indexOf("Early &lt;film&gt; &amp; co") < s.text.indexOf("Late film"));
  assert.match(s.text, /16:30 · 19:30/);
  assert.match(s.text, /Late film<\/a> <i>\(120′\)<\/i>/);
  assert.match(s.text, /In programmazione.*\n• <a href="https:\/\/example.org\/nodates">No dates/);
  assert.deepEqual(labels(s.keyboard), [["Giorno dopo ▶️"], ["⬅️ Cinema", "🏠 Province"]]);
  assert.equal(s.keyboard[1][0].callback_data, "p:Padova");
});

test("tomorrow and day navigation", () => {
  const s = screenFor(data, "c:porto-astra:1", TODAY);
  assert.match(s.text, /Domani, sabato 19 dicembre/);
  assert.match(s.text, /18:00/);
  assert.doesNotMatch(s.text, /Late film/);
  assert.deepEqual(labels(s.keyboard)[0], ["◀️ Giorno prima", "Giorno dopo ▶️"]);

  const last = screenFor(data, "c:porto-astra:6", TODAY);
  assert.match(last.text, /Giovedì 24 dicembre/);
  assert.match(last.text, /Nessuna proiezione/);
  assert.deepEqual(labels(last.keyboard)[0], ["◀️ Giorno prima"]);
});

test("unknown buttons fall back to home", () => {
  assert.match(screenFor(data, "c:does-not-exist:0", TODAY).text, /Scegli la provincia/);
  assert.match(screenFor(data, "garbage", TODAY).text, /Scegli la provincia/);
});
