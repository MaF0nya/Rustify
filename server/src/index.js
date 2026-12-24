// Friends inside Rustify: who knows whom, and what everybody listens to. One request tells the own song and brings the friends.
// A person is a random key that never leaves their computer but to here; only its hash is kept.
import { DurableObject } from "cloudflare:workers";

const LETTERS = "0123456789ABCDEFGHJKMNPQRSTVWXYZ"; // no I, L, O, U: they are read as others
const MOST = 100; // friends
const LATE = 10_000; // milliseconds: the next song is told a little after the end of the last one

async function person(key) {
  const hash = new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(key)));
  return { id: [...hash.slice(0, 16)].map((b) => b.toString(16).padStart(2, "0")).join(""), code: [...hash.slice(16, 26)].map((b) => LETTERS[b & 31]).join("") };
}

const words = (text, most) => (typeof text === "string" ? text.slice(0, most) : "");
const number = (n) => (Number.isFinite(n) && n > 0 ? Math.min(Math.round(n), 86_400_000) : 0);
const clean = (code) => words(code, 40).toUpperCase().replace(/[^0-9A-Z]/g, "").replace(/[IL]/g, "1").replace(/O/g, "0");

export class Friends extends DurableObject {
  constructor(ctx, env) {
    super(ctx, env);
    this.sql = ctx.storage.sql;
    this.sql.exec(`
      CREATE TABLE IF NOT EXISTS people (id TEXT PRIMARY KEY, code TEXT UNIQUE NOT NULL, name TEXT NOT NULL, cover TEXT NOT NULL, track TEXT NOT NULL DEFAULT '', length INTEGER NOT NULL DEFAULT 0, ms INTEGER NOT NULL DEFAULT 0, playing INTEGER NOT NULL DEFAULT 0, at INTEGER NOT NULL DEFAULT 0) WITHOUT ROWID;
      CREATE TABLE IF NOT EXISTS friends (who TEXT NOT NULL, whom TEXT NOT NULL, PRIMARY KEY (who, whom)) WITHOUT ROWID;
      CREATE TABLE IF NOT EXISTS gone (who TEXT NOT NULL, whom TEXT NOT NULL, PRIMARY KEY (who, whom)) WITHOUT ROWID;`);
    ctx.setWebSocketAutoResponse(new WebSocketRequestResponsePair("?", ".")); // to see that the connection still lives; the server sleeps on
  }

  /// Somebody stays connected: whatever changes for them is told at once.
  fetch(request) {
    const id = request.headers.get("id");
    if (!this.all("SELECT 1 FROM people WHERE id = ?", id).length) return new Response("", { status: 403 });
    this.hangUp(id);
    const { 0: client, 1: server } = new WebSocketPair();
    this.ctx.acceptWebSocket(server, [id]);
    server.send(JSON.stringify(this.news(id)));
    return new Response(null, { status: 101, webSocket: client });
  }
  webSocketMessage() {}
  webSocketClose(socket, code) { try { socket.close(code); } catch {} }
  hangUp(id) { for (const socket of this.ctx.getWebSockets(id)) socket.close(1000); }
  tell(ids) {
    for (const id of ids) for (const socket of this.ctx.getWebSockets(id)) try { socket.send(JSON.stringify(this.news(id))); } catch {} // it is just closing
  }
  friendsOf(id) { return this.all("SELECT whom FROM friends WHERE who = ?", id).map((f) => f.whom); }

  all(query, ...values) { return this.sql.exec(query, ...values).toArray(); }

  answer({ id, code }, body) {
    const now = Date.now();
    if (body.leave) {
      const left = this.friendsOf(id);
      this.all("DELETE FROM people WHERE id = ?", id);
      for (const table of ["friends", "gone"]) this.all(`DELETE FROM ${table} WHERE who = ? OR whom = ?`, id, id);
      this.hangUp(id);
      this.tell(left);
      return {};
    }
    const [name, cover] = [words(body.name, 60), words(body.cover, 200)];
    const [old] = this.all("SELECT name, cover FROM people WHERE id = ?", id);
    if (!old) this.all("INSERT INTO people (id, code, name, cover) VALUES (?, ?, ?, ?)", id, code, name, cover);
    else if (old.name !== name || old.cover !== cover) this.all("UPDATE people SET name = ?, cover = ? WHERE id = ?", name, cover, id);
    if (body.song === null) this.all("UPDATE people SET track = '', playing = 0, at = 0 WHERE id = ?", id);
    else if (body.song) {
      const { track, length, ms, playing } = body.song;
      this.all("UPDATE people SET track = ?, length = ?, ms = ?, playing = ?, at = ? WHERE id = ?", words(track, 4000), number(length), number(ms), playing ? 1 : 0, now, id);
    }
    if (body.song !== undefined || (old && (old.name !== name || old.cover !== cover))) this.tell(this.friendsOf(id));
    const wrong = body.add ? this.add(id, clean(body.add === "owner" ? this.env.OWNER : body.add)) : undefined;
    if (body.drop) {
      const whom = words(body.drop, 40);
      if (this.all("DELETE FROM friends WHERE who = ? AND whom = ? RETURNING who", id, whom).length) {
        this.all("DELETE FROM friends WHERE who = ? AND whom = ?", whom, id);
        this.all("INSERT OR IGNORE INTO gone VALUES (?, ?)", id, whom);
        this.tell([id, whom]);
      }
    }
    return { ...this.news(id), wrong };
  }

  /// What a person sees.
  news(id) {
    const now = Date.now();
    const [{ code }] = this.all("SELECT code FROM people WHERE id = ?", id);
    const friends = this.all("SELECT p.* FROM friends f JOIN people p ON p.id = f.whom WHERE f.who = ?", id).map((p) => {
      const end = p.at + Math.max(p.length - p.ms, 0);
      const playing = p.playing === 1 && now < end + LATE;
      return { id: p.id, name: p.name, cover: p.cover, track: p.track, ms: p.ms, playing, ago: Math.max(now - (p.playing === 1 && !playing ? end : p.at), 0) };
    });
    return { code, friends, owner: this.offersOwner(id) };
  }

  /// Whether the owner of Rustify (their code is a secret of the server) is here and can still be added by this person.
  offersOwner(id) {
    const [owner] = this.all("SELECT id FROM people WHERE code = ?", clean(this.env.OWNER));
    return !!owner && owner.id !== id && !this.all("SELECT 1 FROM friends WHERE who = ? AND whom = ? UNION SELECT 1 FROM gone WHERE who = ? AND whom = ?", id, owner.id, owner.id, id).length;
  }

  /// Both see each other at once: who gives the code away has agreed. Who was taken out does not come back by an old code.
  add(id, code) {
    const [other] = this.all("SELECT id FROM people WHERE code = ?", code);
    if (!other || this.all("SELECT 1 FROM gone WHERE who = ? AND whom = ?", other.id, id).length) return "code";
    if (other.id === id) return "self";
    for (const who of [id, other.id]) if (this.all("SELECT count(*) AS n FROM friends WHERE who = ?", who)[0].n >= MOST) return "full";
    this.all("INSERT OR IGNORE INTO friends VALUES (?, ?), (?, ?)", id, other.id, other.id, id);
    this.all("DELETE FROM gone WHERE who = ? AND whom = ?", id, other.id);
    this.tell([id, other.id]);
  }
}

const isKey = (key) => typeof key === "string" && key.length >= 32 && key.length <= 100;

export default {
  async fetch(request, env) {
    const friends = env.FRIENDS.getByName("all");
    if (request.headers.get("Upgrade") === "websocket") {
      const key = request.headers.get("rustify-key");
      return isKey(key) ? friends.fetch("https://friends/", { headers: { Upgrade: "websocket", id: (await person(key)).id } }) : new Response("", { status: 400 });
    }
    if (request.method !== "POST") return new Response("Rustify", { status: 405 });
    let body;
    try {
      const text = await request.text();
      body = text.length <= 8000 ? JSON.parse(text) : null;
    } catch {}
    if (!isKey(body?.key)) return new Response("", { status: 400 });
    return Response.json(await friends.answer(await person(body.key), body));
  },
};
