// Cloudflare Worker for the cinema Telegram bot (webhook mode).
//
// Telegram calls POST /webhook for every message or button press; we answer
// by calling the Telegram Bot API. Nothing needs to run at home.
//
// Routes:
//   POST /webhook                 updates from Telegram (checked with WEBHOOK_SECRET)
//   GET  /setup?secret=<secret>   one-time: tells Telegram to use /webhook
//   GET  /                        health check
//
// Configuration (Cloudflare dashboard → Workers → cinema-bot → Settings → Variables and Secrets):
//   TELEGRAM_TOKEN   secret: the token from @BotFather
//   WEBHOOK_SECRET   secret: any random string (letters, digits, _ and -)
//   DATA_URL         plain variable, set in wrangler.toml

import { type CinemaData, type Screen, provincesScreen, screenFor, todayInRome } from "./screens.ts";

export interface Env {
  TELEGRAM_TOKEN: string;
  WEBHOOK_SECRET: string;
  DATA_URL: string;
  /** Only for local tests: a fake Telegram server. Default: https://api.telegram.org */
  TELEGRAM_API?: string;
}

// Minimal subset of Telegram's Update object.
interface Update {
  message?: { chat: { id: number }; text?: string };
  callback_query?: {
    id: string;
    data?: string;
    message?: { message_id: number; chat: { id: number } };
  };
}

const UNAVAILABLE = "😕 Dati dei cinema non disponibili al momento, riprova più tardi.";

/** Call a Telegram Bot API method. */
async function telegram(env: Env, method: string, body: unknown): Promise<{ ok: boolean; description?: string }> {
  const res = await fetch(`${env.TELEGRAM_API ?? "https://api.telegram.org"}/bot${env.TELEGRAM_TOKEN}/${method}`, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify(body),
  });
  return res.json();
}

/** Download cinemas.json; Cloudflare caches it for 30 minutes. */
async function loadData(env: Env): Promise<CinemaData | null> {
  try {
    const res = await fetch(env.DATA_URL, { cf: { cacheTtl: 1800, cacheEverything: true } });
    if (!res.ok) throw new Error(`HTTP ${res.status}`);
    return (await res.json()) as CinemaData;
  } catch (e) {
    console.error("could not load cinema data:", e);
    return null;
  }
}

function screenPayload(screen: Screen) {
  return {
    text: screen.text,
    parse_mode: "HTML",
    link_preview_options: { is_disabled: true },
    reply_markup: { inline_keyboard: screen.keyboard },
  };
}

async function handleUpdate(update: Update, env: Env): Promise<void> {
  // Any message (e.g. /start) shows the province menu.
  if (update.message) {
    const chat_id = update.message.chat.id;
    const data = await loadData(env);
    if (!data) {
      await telegram(env, "sendMessage", { chat_id, text: UNAVAILABLE });
      return;
    }
    await telegram(env, "sendMessage", { chat_id, ...screenPayload(provincesScreen(data)) });
    return;
  }

  // A button was pressed: replace the message with the new screen.
  const q = update.callback_query;
  if (q) {
    // Stop the loading spinner on the button.
    await telegram(env, "answerCallbackQuery", { callback_query_id: q.id });
    if (!q.message) return;
    const chat_id = q.message.chat.id;
    const data = await loadData(env);
    if (!data) {
      await telegram(env, "sendMessage", { chat_id, text: UNAVAILABLE });
      return;
    }
    const screen = screenFor(data, q.data ?? "home", todayInRome());
    const res = await telegram(env, "editMessageText", {
      chat_id,
      message_id: q.message.message_id,
      ...screenPayload(screen),
    });
    // Pressing a button that leads to the same content is harmless.
    if (!res.ok && !res.description?.includes("message is not modified")) {
      console.error("editMessageText failed:", res.description);
    }
  }
}

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    const url = new URL(request.url);

    if (request.method === "POST" && url.pathname === "/webhook") {
      // Only Telegram knows the secret (we gave it in /setup).
      if (request.headers.get("X-Telegram-Bot-Api-Secret-Token") !== env.WEBHOOK_SECRET) {
        return new Response("unauthorized", { status: 401 });
      }
      try {
        await handleUpdate((await request.json()) as Update, env);
      } catch (e) {
        // Always answer 200, otherwise Telegram keeps re-sending the same update.
        console.error("error handling update:", e);
      }
      return new Response("ok");
    }

    if (url.pathname === "/setup") {
      if (!env.TELEGRAM_TOKEN || !env.WEBHOOK_SECRET) {
        return new Response("Mancano i secret TELEGRAM_TOKEN e/o WEBHOOK_SECRET.", { status: 500 });
      }
      if (url.searchParams.get("secret") !== env.WEBHOOK_SECRET) {
        return new Response("unauthorized", { status: 401 });
      }
      const webhook = await telegram(env, "setWebhook", {
        url: `${url.origin}/webhook`,
        secret_token: env.WEBHOOK_SECRET,
        allowed_updates: ["message", "callback_query"],
      });
      const commands = await telegram(env, "setMyCommands", {
        commands: [{ command: "start", description: "Scegli provincia e cinema" }],
      });
      return Response.json({ setWebhook: webhook, setMyCommands: commands });
    }

    return new Response("Cinema bot attivo 🎬");
  },
} satisfies ExportedHandler<Env>;
