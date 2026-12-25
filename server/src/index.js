// Friends inside Rustify: who knows whom, and what everybody listens to. One request tells the own song and brings the friends.
// A person is a random key that never leaves their computer but to here; only its hash is kept.
// Another device of theirs has a key of its own and stands for the same person, once it has said the code that the first one shows.
import { DurableObject } from "cloudflare:workers";

const LETTERS = "0123456789ABCDEFGHJKMNPQRSTVWXYZ"; // no I, L, O, U: they are read as others
const MOST = 100; // friends
const CUTS = 5000; // songs with parts that are left out
const FILES = 500; // own files with another name or cover
const CURVES = 200_000; // songs whose picture is kept for all
const SONG = /^spotify:track:[0-9A-Za-z]{22}$/;
const FILE = /^[0-9a-f]{32}$/; // what is in a file, as a number
const PART = 12; // so many of them go into one answer: each may have a cover
const PIECE = 1 << 20; // bytes: a file goes in pieces of this size
const LARGEST = 50 * PIECE; // no file is larger
const SONGS = 1000; // own files of a person
const ROW = 60_000; // letters of what a device plays and what comes there
const SHELF = 300 * PIECE; // so much of a person waits here for the other device, the rest goes after it
const SHELVES = 2000 * PIECE; // and of all
const WEEK = 7 * 86_400_000; // then a file that nobody has fetched goes; it comes again when the other device does
const SOON = 600_000; // milliseconds: so long a code for another device is good
const LATE = 10_000; // milliseconds: the next song is told a little after the end of the last one

async function person(key) {
  const hash = new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(key)));
  return { id: [...hash.slice(0, 16)].map((b) => b.toString(16).padStart(2, "0")).join(""), code: [...hash.slice(16, 26)].map((b) => LETTERS[b & 31]).join("") };
}

const words = (text, most) => (typeof text === "string" ? text.slice(0, most) : "");
const number = (n, most = 86_400_000) => (Number.isFinite(n) && n > 0 ? Math.min(Math.round(n), most) : 0);
const clean = (code) => words(code, 40).toUpperCase().replace(/[^0-9A-Z]/g, "").replace(/[IL]/g, "1").replace(/O/g, "0");

export class Friends extends DurableObject {
  constructor(ctx, env) {
    super(ctx, env);
    this.sql = ctx.storage.sql;
    this.week = Number(env.WEEK) || WEEK; // the tests do not wait so long
    this.sql.exec(`
      CREATE TABLE IF NOT EXISTS people (id TEXT PRIMARY KEY, code TEXT UNIQUE NOT NULL, name TEXT NOT NULL, cover TEXT NOT NULL, track TEXT NOT NULL DEFAULT '', length INTEGER NOT NULL DEFAULT 0, ms INTEGER NOT NULL DEFAULT 0, playing INTEGER NOT NULL DEFAULT 0, at INTEGER NOT NULL DEFAULT 0) WITHOUT ROWID;
      CREATE TABLE IF NOT EXISTS friends (who TEXT NOT NULL, whom TEXT NOT NULL, PRIMARY KEY (who, whom)) WITHOUT ROWID;
      CREATE TABLE IF NOT EXISTS gone (who TEXT NOT NULL, whom TEXT NOT NULL, PRIMARY KEY (who, whom)) WITHOUT ROWID;
      CREATE TABLE IF NOT EXISTS devices (id TEXT PRIMARY KEY, who TEXT NOT NULL) WITHOUT ROWID;
      CREATE TABLE IF NOT EXISTS links (who TEXT PRIMARY KEY, code TEXT NOT NULL, until INTEGER NOT NULL) WITHOUT ROWID;
      CREATE TABLE IF NOT EXISTS cuts (who TEXT NOT NULL, song TEXT NOT NULL, parts TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (who, song)) WITHOUT ROWID;
      CREATE TABLE IF NOT EXISTS files (who TEXT NOT NULL, file TEXT NOT NULL, look TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (who, file));
      CREATE TABLE IF NOT EXISTS curves (song TEXT PRIMARY KEY, curve TEXT NOT NULL) WITHOUT ROWID;
      CREATE TABLE IF NOT EXISTS tellers (who TEXT PRIMARY KEY, device TEXT NOT NULL) WITHOUT ROWID;
      CREATE TABLE IF NOT EXISTS rows (who TEXT PRIMARY KEY, device TEXT NOT NULL, row TEXT NOT NULL, at INTEGER NOT NULL) WITHOUT ROWID;
      CREATE TABLE IF NOT EXISTS boxes (device TEXT PRIMARY KEY, who TEXT NOT NULL, todo INTEGER NOT NULL DEFAULT 0) WITHOUT ROWID;
      CREATE TABLE IF NOT EXISTS songs (who TEXT NOT NULL, file TEXT NOT NULL, name TEXT NOT NULL, size INTEGER NOT NULL, stored INTEGER NOT NULL DEFAULT 0, at INTEGER NOT NULL DEFAULT 0, late INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (who, file)) WITHOUT ROWID;
      CREATE TABLE IF NOT EXISTS had (device TEXT NOT NULL, file TEXT NOT NULL, here INTEGER NOT NULL, PRIMARY KEY (device, file)) WITHOUT ROWID;
      CREATE TABLE IF NOT EXISTS pieces (who TEXT NOT NULL, file TEXT NOT NULL, n INTEGER NOT NULL, bytes BLOB NOT NULL, PRIMARY KEY (who, file, n));`);
    ctx.setWebSocketAutoResponse(new WebSocketRequestResponsePair("?", ".")); // to see that the connection still lives; the server sleeps on
  }

  /// Somebody stays connected: whatever changes for them is told at once.
  fetch(request) {
    const device = request.headers.get("id"), id = this.who(device);
    if (!this.all("SELECT 1 FROM people WHERE id = ?", id).length) return new Response("", { status: 403 });
    this.hangUp("device " + device);
    const { 0: client, 1: server } = new WebSocketPair();
    this.ctx.acceptWebSocket(server, [id, "device " + device]);
    if (this.all("SELECT 1 FROM songs WHERE who = ? AND late = 1 LIMIT 1", id).length) this.plan(id, device);
    server.send(JSON.stringify(this.news(id, device)));
    return new Response(null, { status: 101, webSocket: client });
  }
  webSocketMessage() {}
  webSocketClose(socket, code) { try { socket.close(code); } catch {} }
  /// All connections of a person, or the one of "device " and its id.
  hangUp(tag) { for (const socket of this.ctx.getWebSockets(tag)) socket.close(1000); }
  tell(ids, but) {
    for (const id of ids) for (const socket of this.ctx.getWebSockets(id)) {
      const device = this.ctx.getTags(socket).find((t) => t.startsWith("device "))?.slice(7);
      if (device !== but) try { socket.send(JSON.stringify(this.news(id, device))); } catch {} // it is just closing
    }
  }
  friendsOf(id) { return this.all("SELECT whom FROM friends WHERE who = ?", id).map((f) => f.whom); }

  all(query, ...values) { return this.sql.exec(query, ...values).toArray(); }

  /// The person for whom a device stands.
  who(device) { return this.all("SELECT who FROM devices WHERE id = ?", device)[0]?.who ?? device; }

  answer({ id: device, code }, body) {
    const now = Date.now();
    let id = this.who(device);
    if (body.leave && id !== device) { // only this device goes
      this.all("DELETE FROM devices WHERE id = ?", device);
      this.all("DELETE FROM rows WHERE device = ?", device);
      this.unbox(id, "device = ?", device);
      this.hangUp("device " + device);
      this.tell([id]);
      return {};
    }
    if (body.leave) {
      const left = this.friendsOf(id);
      this.all("DELETE FROM people WHERE id = ?", id);
      for (const table of ["friends", "gone"]) this.all(`DELETE FROM ${table} WHERE who = ? OR whom = ?`, id, id);
      this.unbox(id, "who = ?", id);
      for (const table of ["devices", "links", "cuts", "files", "tellers", "rows", "songs", "pieces"]) this.all(`DELETE FROM ${table} WHERE who = ?`, id);
      this.hangUp(id);
      this.tell(left);
      return {};
    }
    let wrong;
    if (body.join) { wrong = this.join(device, id, clean(body.join), now); id = this.who(device); }
    const [name, cover] = [words(body.name, 60), words(body.cover, 200)];
    const [old] = this.all("SELECT name, cover FROM people WHERE id = ?", id);
    if (!old) this.all("INSERT INTO people (id, code, name, cover) VALUES (?, ?, ?, ?)", id, code, name, cover);
    else if (old.name !== name || old.cover !== cover) this.all("UPDATE people SET name = ?, cover = ? WHERE id = ?", name, cover, id);
    const before = this.own(id, "", now), there = this.own(id, device, now), news = body.song !== undefined && (body.song?.playing || !there); // other devices do not know that a file still plays here
    if (!news) {} else if (body.song === null) this.all("UPDATE people SET track = '', playing = 0, at = 0 WHERE id = ?", id);
    else if (body.song) {
      const { track, length, ms, playing } = body.song;
      this.all("UPDATE people SET track = ?, length = ?, ms = ?, playing = ?, at = ? WHERE id = ?", words(track, 4000), number(length), number(ms), playing ? 1 : 0, now, id);
      this.all("INSERT OR REPLACE INTO tellers VALUES (?, ?)", id, device);
    }
    if (news && (before || this.own(id, "", now))) this.tell([id], device);
    if (news || (old && (old.name !== name || old.cover !== cover))) this.tell(this.friendsOf(id));
    if (body.add) wrong = this.add(id, clean(body.add === "owner" ? this.env.OWNER : body.add));
    if (body.drop) {
      const whom = words(body.drop, 40);
      if (this.all("DELETE FROM friends WHERE who = ? AND whom = ? RETURNING who", id, whom).length) {
        this.all("DELETE FROM friends WHERE who = ? AND whom = ?", whom, id);
        this.all("INSERT OR IGNORE INTO gone VALUES (?, ?)", id, whom);
        this.tell([id, whom]);
      }
    }
    const cuts = body.cuts ? this.cuts(id, body.cuts, now) : undefined;
    const files = body.files ? this.files(id, body.files, now) : undefined;
    const curve = body.curves ? this.curves(body.curves) : undefined;
    const songs = body.songs ? this.songs(id, device, body.songs) : undefined;
    if (body.row !== undefined) this.row(id, device, body.row, now);
    const done = body.do && typeof body.do === "object" ? this.pass(id, device, body.do) : undefined;
    return { ...this.news(id, device), wrong, cuts, files, curve, songs, done, link: body.link ? this.link(id, now) : undefined };
  }

  /// A new code for another device.
  link(id, now) {
    const code = [...crypto.getRandomValues(new Uint8Array(8))].map((b) => LETTERS[b & 31]).join("");
    this.all("INSERT OR REPLACE INTO links VALUES (?, ?, ?)", id, code, now + SOON);
    return code;
  }

  /// The device stands for the person who has shown it the code; what it had by itself goes along.
  join(device, old, code, now) {
    this.all("DELETE FROM links WHERE until < ?", now);
    const [found] = this.all("SELECT who FROM links WHERE code = ?", code);
    if (!found) return "code";
    const id = found.who;
    if (id === old) return device === old ? "self" : undefined;
    this.all("DELETE FROM links WHERE who = ?", id);
    if (old === device) { // it was a person of its own
      const friends = this.friendsOf(old).filter((f) => f !== id);
      for (const f of friends) if (!this.all("SELECT 1 FROM gone WHERE (who = ? AND whom = ?) OR (who = ? AND whom = ?)", id, f, f, id).length) this.all("INSERT OR IGNORE INTO friends VALUES (?, ?), (?, ?)", id, f, f, id);
      this.all("INSERT OR IGNORE INTO cuts SELECT ?, song, parts, ? FROM cuts WHERE who = ?", id, this.last(id) + 1, old);
      this.all("UPDATE devices SET who = ? WHERE who = ?", id, old);
      this.all("DELETE FROM people WHERE id = ?", old);
      for (const table of ["friends", "gone"]) this.all(`DELETE FROM ${table} WHERE who = ? OR whom = ?`, old, old);
      this.all("INSERT OR IGNORE INTO songs (who, file, name, size) SELECT ?, file, name, size FROM songs WHERE who = ?", id, old);
      this.all("UPDATE boxes SET who = ? WHERE who = ?", id, old);
      for (const table of ["links", "cuts", "files", "tellers", "rows", "songs", "pieces"]) this.all(`DELETE FROM ${table} WHERE who = ?`, old);
      this.hangUp(old);
      this.tell(friends);
    }
    this.hangUp("device " + device); // it comes again as the other person
    this.all("INSERT OR REPLACE INTO devices VALUES (?, ?)", device, id);
    this.all("UPDATE boxes SET who = ? WHERE device = ?", id, device);
    this.plan(id);
    this.tell([id]);
  }

  /// The number of the last change of the parts that are left out, or of the names of own files.
  last(id, table = "cuts") { return this.all(`SELECT max(at) AS at FROM ${table} WHERE who = ?`, id)[0].at ?? 0; }

  /// Keeps how own files are called on a device and what covers they have, and gives back what has changed since the number that it knows, a part at a time.
  /// A file is known by what is in it; null: it is called as the file says again.
  files(id, { set, since }, now) {
    let room = FILES - this.all("SELECT count(*) AS n FROM files WHERE who = ?", id)[0].n, at = Math.max(now, this.last(id, "files") + 1), changed = false;
    for (const [file, look] of Object.entries(set && typeof set === "object" ? set : {})) {
      if (!FILE.test(file) || (look !== null && typeof look !== "object")) continue;
      const new_ = look === null ? "" : JSON.stringify({ uri: /^spotify:local:/.test(look.uri) ? words(look.uri, 600) : "", file: words(look.file, 300), ms: number(look.ms), name: words(look.name, 300), artist: words(look.artist, 300), cover: /^[0-9A-Za-z_-]*$/.test(look.cover) ? words(look.cover, 120_000) : "" });
      const [old] = this.all("SELECT look FROM files WHERE who = ? AND file = ?", id, file);
      if (old ? old.look === new_ : new_ === "" || room-- <= 0) continue;
      this.all("INSERT OR REPLACE INTO files VALUES (?, ?, ?, ?)", id, file, new_, at++);
      changed = true;
    }
    if (changed) this.tell([id]);
    const rows = this.all("SELECT file, look, at FROM files WHERE who = ? AND at > ? ORDER BY at LIMIT ?", id, number(since, Number.MAX_SAFE_INTEGER), PART);
    return { at: rows.at(-1)?.at ?? number(since, Number.MAX_SAFE_INTEGER), looks: Object.fromEntries(rows.map((r) => [r.file, r.look ? JSON.parse(r.look) : null])) };
  }

  // ---------- own files on the way to the other devices of the same person ----------

  /// A device says which files it has now and which are gone from it, and hears which it can fetch and which are wanted from it.
  /// What a device once had does not come to it again: it was taken out there.
  songs(id, device, { have, gone }) {
    this.all("INSERT OR IGNORE INTO boxes (device, who) VALUES (?, ?)", device, id);
    let room = SONGS - this.all("SELECT count(*) AS n FROM songs WHERE who = ?", id)[0].n;
    for (const [file, song] of Object.entries(have && typeof have === "object" ? have : {})) {
      if (!FILE.test(file) || !Array.isArray(song) || !Number.isInteger(song[1]) || song[1] < 1 || song[1] > LARGEST) continue;
      if (!this.all("SELECT 1 FROM songs WHERE who = ? AND file = ?", id, file).length) {
        if (room-- <= 0) continue;
        this.all("INSERT INTO songs (who, file, name, size) VALUES (?, ?, ?, ?)", id, file, words(song[0], 200), song[1]);
      }
      this.all("INSERT OR REPLACE INTO had VALUES (?, ?, 1)", device, file);
    }
    for (const file of Array.isArray(gone) ? gone.slice(0, SONGS) : []) this.all("UPDATE had SET here = 0 WHERE device = ? AND file = ?", device, words(file, 32));
    this.plan(id, device);
    return this.work(id, device);
  }

  /// What a device can do now: files to fetch, and files that are missing elsewhere.
  work(id, device) {
    const missing = "EXISTS (SELECT 1 FROM boxes b WHERE b.who = s.who AND b.device != ? AND NOT EXISTS (SELECT 1 FROM had h WHERE h.device = b.device AND h.file = s.file)";
    const get = this.all("SELECT file, name, size FROM songs s WHERE who = ? AND stored = 1 AND NOT EXISTS (SELECT 1 FROM had h WHERE h.device = ? AND h.file = s.file) LIMIT 20", id, device);
    const here = this.all("SELECT device FROM boxes WHERE who = ?", id).map((b) => b.device).filter((b) => this.ctx.getWebSockets("device " + b).length);
    let room = Math.min(SHELF - this.shelf(id), SHELVES - this.shelf());
    const want = this.all(`SELECT file, size FROM songs s WHERE who = ? AND stored = 0 AND EXISTS (SELECT 1 FROM had h WHERE h.device = ? AND h.file = s.file AND h.here = 1) AND ${missing} AND (s.late = 0 OR b.device IN (SELECT value FROM json_each(?)))) LIMIT 20`, id, device, device, JSON.stringify(here));
    return { get: get.map((s) => ({ ...s, parts: Math.ceil(s.size / PIECE) })), want: want.filter((s) => (room -= s.size) >= 0).map((s) => s.file) };
  }
  /// How much waits here.
  shelf(id) { return this.all(`SELECT coalesce(sum(size), 0) AS n FROM songs WHERE stored = 1 ${id ? "AND who = ?" : ""}`, ...(id ? [id] : []))[0].n; }

  /// Files that everybody has now leave the server; the devices for which there is something to do hear of it.
  plan(id, but) {
    const boxes = this.all("SELECT device, todo FROM boxes WHERE who = ?", id);
    for (const { file } of this.all("SELECT file FROM songs s WHERE who = ? AND at > 0 AND NOT EXISTS (SELECT 1 FROM boxes b WHERE b.who = s.who AND NOT EXISTS (SELECT 1 FROM had h WHERE h.device = b.device AND h.file = s.file))", id)) this.clear(id, file, 0);
    for (const { device, todo } of boxes) {
      const { get, want } = boxes.length > 1 ? this.work(id, device) : { get: [], want: [] }, new_ = get.length + want.length ? 1 : 0;
      if (new_ !== todo) this.all("UPDATE boxes SET todo = ? WHERE device = ?", new_, device);
      if (new_ && device !== but) for (const socket of this.ctx.getWebSockets("device " + device)) try { socket.send(JSON.stringify(this.news(id, device))); } catch {}
    }
  }
  clear(id, file, late) {
    this.all("DELETE FROM pieces WHERE who = ? AND file = ?", id, file);
    this.all("UPDATE songs SET stored = 0, at = 0, late = ? WHERE who = ? AND file = ?", late, id, file);
  }
  /// Devices that go take along what was known of them.
  unbox(id, which, value) {
    this.all(`DELETE FROM had WHERE device IN (SELECT device FROM boxes WHERE ${which})`, value);
    this.all(`DELETE FROM boxes WHERE ${which}`, value);
    this.plan(id);
  }

  /// A piece of a file that another device waits for.
  async put({ id: device }, file, n, bytes) {
    const id = this.who(device), [song] = this.all("SELECT size, stored, at FROM songs s WHERE who = ? AND file = ? AND EXISTS (SELECT 1 FROM had h WHERE h.device = ? AND h.file = s.file)", id, file, device);
    const parts = song && Math.ceil(song.size / PIECE);
    if (!song || !(n >= 0 && n < parts) || bytes.byteLength !== (n < parts - 1 ? PIECE : song.size - PIECE * (parts - 1))) return false;
    if (song.stored) return true;
    if (!song.at && song.size > Math.min(SHELF - this.shelf(id), SHELVES - this.shelf())) return false;
    this.all("INSERT OR REPLACE INTO pieces VALUES (?, ?, ?, ?)", id, file, n, bytes);
    const all = this.all("SELECT count(*) AS n FROM pieces WHERE who = ? AND file = ?", id, file)[0].n === parts;
    this.all("UPDATE songs SET stored = ?, at = ?, late = 0 WHERE who = ? AND file = ?", all ? 1 : 0, Date.now(), id, file);
    if (all) this.plan(id, device);
    if (!(await this.ctx.storage.getAlarm())) await this.ctx.storage.setAlarm(Date.now() + this.week);
    return true;
  }
  piece({ id: device }, file, n) { return this.all("SELECT bytes FROM pieces WHERE who = ? AND file = ? AND n = ?", this.who(device), file, n)[0]?.bytes; }

  /// Nothing waits longer than a week.
  async alarm() {
    for (const { who, file } of this.all("SELECT who, file FROM songs WHERE at > 0 AND at <= ?", Date.now() - this.week)) { this.clear(who, file, 1); this.plan(who); }
    const [{ at }] = this.all("SELECT min(at) AS at FROM songs WHERE at > 0");
    if (at) await this.ctx.storage.setAlarm(at + this.week);
  }

  /// How songs sound, as somebody has heard them: the first one draws a song for all, and nobody is told who that was.
  curves({ get, set }) {
    let room = CURVES - this.all("SELECT count(*) AS n FROM curves")[0].n;
    for (const [song, c] of Object.entries(set && typeof set === "object" ? set : {}).slice(0, 50)) {
      if (!SONG.test(song) || typeof c !== "object" || !c || !/^[0-o]{10,20000}$/.test(c.loud) || !Array.isArray(c.marks) || room-- <= 0) continue;
      this.all("INSERT OR IGNORE INTO curves VALUES (?, ?)", song, JSON.stringify({ ms: number(c.ms), marks: c.marks.slice(0, 100).map((m) => number(m)), loud: c.loud }));
    }
    const [found] = typeof get === "string" ? this.all("SELECT curve FROM curves WHERE song = ?", get) : [];
    return found && JSON.parse(found.curve);
  }

  /// The own file that plays on another device of the person: only that device knows of it, Spotify does not.
  own(id, device, now) {
    const [p] = this.all("SELECT p.track, p.length, p.ms, p.at, t.device FROM people p JOIN tellers t ON t.who = p.id WHERE p.id = ? AND p.playing = 1", id);
    if (!p || p.device === device || now >= p.at + Math.max(p.length - p.ms, 0) + LATE) return;
    try { if (JSON.parse(p.track).uri !== "") return; } catch { return; }
    return { track: p.track, ms: p.ms, playing: true, ago: Math.max(now - p.at, 0) };
  }

  // ---------- one device steers what another one of the same person plays ----------

  /// What a device plays and what comes there, for the other devices of the person; null: nothing more.
  row(id, device, row, now) {
    const text = row && typeof row === "object" ? JSON.stringify(row) : "", [old] = this.all("SELECT device FROM rows WHERE who = ?", id);
    if (text ? text.length > ROW : old?.device !== device) return; // another one plays now
    if (text) this.all("INSERT OR REPLACE INTO rows VALUES (?, ?, ?, ?)", id, device, text, Math.max(now, (this.all("SELECT at FROM rows WHERE who = ?", id)[0]?.at ?? 0) + 1));
    else this.all("DELETE FROM rows WHERE who = ?", id);
    this.tell([id], device);
  }
  /// Passes on what another device wants of the one that plays, or says that it is not there.
  pass(id, device, { to, skip, play, ms }) {
    const [row] = this.all("SELECT device FROM rows WHERE who = ?", id), sockets = row && row.device !== device ? this.ctx.getWebSockets("device " + row.device) : [];
    const wish = JSON.stringify({ do: { to: typeof to === "string" ? words(to, 100) : undefined, skip: skip === 1 || skip === -1 ? skip : undefined, play: typeof play === "boolean" ? play : undefined, ms: Number.isInteger(ms) && ms >= 0 && ms < 86_400_000 ? ms : undefined } });
    let heard = false;
    for (const socket of sockets) try { socket.send(wish); heard = true; } catch {} // it is just closing
    return heard;
  }

  /// Keeps the parts of songs that a device tells, and gives back all that has changed since the number that it knows. With `first` only songs that are not known yet are taken.
  cuts(id, { set, first, since }, now) {
    const told = Object.entries(set && typeof set === "object" ? set : {}).filter(([song, parts]) => SONG.test(song) && Array.isArray(parts) && parts.length <= 50 && parts.every((p) => Array.isArray(p) && p.length === 2 && p.every((ms) => Number.isInteger(ms) && ms >= 0 && ms < 86_400_000) && p[0] < p[1]));
    let room = CUTS - this.all("SELECT count(*) AS n FROM cuts WHERE who = ?", id)[0].n, changed = false;
    const at = Math.max(now, this.last(id) + 1);
    for (const [song, parts] of told) {
      const [old] = this.all("SELECT parts FROM cuts WHERE who = ? AND song = ?", id, song), new_ = JSON.stringify(parts);
      if (old ? first || old.parts === new_ : room-- <= 0) continue;
      this.all("INSERT OR REPLACE INTO cuts VALUES (?, ?, ?, ?)", id, song, new_, at);
      changed = true;
    }
    if (changed) this.tell([id]);
    return Object.fromEntries(this.all("SELECT song, parts FROM cuts WHERE who = ? AND at > ?", id, number(since, Number.MAX_SAFE_INTEGER)).map((c) => [c.song, JSON.parse(c.parts)]));
  }

  /// What a person sees.
  news(id, device) {
    const now = Date.now();
    const [{ code }] = this.all("SELECT code FROM people WHERE id = ?", id);
    const friends = this.all("SELECT p.* FROM friends f JOIN people p ON p.id = f.whom WHERE f.who = ?", id).map((p) => {
      const end = p.at + Math.max(p.length - p.ms, 0);
      const playing = p.playing === 1 && now < end + LATE;
      return { id: p.id, name: p.name, cover: p.cover, track: p.track, ms: p.ms, playing, ago: Math.max(now - (p.playing === 1 && !playing ? end : p.at), 0) };
    });
    const devices = this.all("SELECT count(*) AS n FROM devices WHERE who = ?", id)[0].n; // beside the first one
    const [row] = this.all("SELECT row, at FROM rows WHERE who = ? AND device != ?", id, device);
    return { code, friends, owner: this.offersOwner(id), devices, cut: this.last(id), file: this.last(id, "files"), here: this.own(id, device, now), row: row && { ...JSON.parse(row.row), at: row.at, ago: Math.max(now - row.at, 0) }, todo: this.all("SELECT 1 FROM boxes WHERE device = ? AND todo = 1", device).length > 0 || undefined };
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
    const key = request.headers.get("rustify-key"), file = request.headers.get("file"), n = Number(request.headers.get("part") ?? NaN);
    if (isKey(key) && FILE.test(file) && Number.isInteger(n)) { // a piece of an own file
      if (request.method === "GET") { const bytes = await friends.piece(await person(key), file, n); return new Response(bytes ?? "", { status: bytes ? 200 : 404 }); }
      if (request.method === "PUT" && Number(request.headers.get("content-length") ?? PIECE + 1) <= PIECE) return new Response("", { status: (await friends.put(await person(key), file, n, await request.arrayBuffer())) ? 200 : 400 });
    }
    if (request.method !== "POST") return new Response("Rustify", { status: 405 });
    let body;
    try {
      const text = await request.text();
      body = text.length <= 200_000 ? JSON.parse(text) : null;
    } catch {}
    if (!isKey(body?.key) || (!body.cuts && !body.files && !body.curves && !body.songs && !body.row && JSON.stringify(body).length > 8000)) return new Response("", { status: 400 });
    return Response.json(await friends.answer(await person(body.key), body));
  },
};
