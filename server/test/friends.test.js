// npm test: the real server on this computer, with an empty memory of its own
import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const PORT = 9121;
const memory = mkdtempSync(join(tmpdir(), "rustify-friends-"));
let server;
const raw = (body, method = "POST") => fetch(`http://127.0.0.1:${PORT}/`, { method, body });
const key = (who) => who.padEnd(64, "x");
// the same as in the server: the code of the owner has to be known before the start
const OWNER = [...createHash("sha256").update(key("owner")).digest().subarray(16, 26)].map((b) => "0123456789ABCDEFGHJKMNPQRSTVWXYZ"[b & 31]).join("");
const say = async (who, more = {}) => (await raw(JSON.stringify({ key: key(who), name: who, cover: "", ...more }))).json();
const song = (name, more = {}) => ({ track: JSON.stringify({ name }), length: 200_000, ms: 1000, playing: true, ...more });

before(async () => {
  server = spawn(process.execPath, ["node_modules/wrangler/bin/wrangler.js", "dev", "--port", PORT, "--persist-to", memory, "--var", `OWNER:${OWNER}`], { stdio: "ignore" });
  for (let i = 0; i < 150; i++) { try { await raw(undefined, "GET"); return; } catch { await new Promise((r) => setTimeout(r, 200)); } }
  throw new Error("the server does not start");
}, { timeout: 40_000 });
after(() => { if (process.platform === "win32") spawnSync("taskkill", ["/PID", server.pid, "/T", "/F"]); else server.kill(); try { rmSync(memory, { recursive: true, force: true, maxRetries: 5 }); } catch {} });

test("a code makes friends of both, and they see the songs", async () => {
  const [a, b] = [await say("a", { song: song("One") }), await say("b")];
  assert.match(a.code, /^[0-9A-HJKMNP-TV-Z]{10}$/);
  assert.deepEqual([a.friends, b.friends], [[], []]);
  const typed = ` ${a.code.slice(0, 5).toLowerCase()}-${a.code.slice(5)} `;
  const [seen] = (await say("b", { add: typed })).friends;
  assert.deepEqual([seen.name, JSON.parse(seen.track).name, seen.playing, seen.ms], ["a", "One", true, 1000]);
  assert.ok(seen.ago < 5000);
  assert.equal((await say("a")).friends[0].name, "b");
  assert.equal((await say("b", { add: a.code })).friends.length, 1, "not twice");
  assert.ok(!JSON.stringify(await say("b")).includes(a.code), "the code of a friend stays with the friend");
});

test("a song ends by itself, a pause and hiding are seen", async () => {
  const { code } = await say("c");
  await say("d", { add: code });
  const seen = async (song) => { await say("c", { song }); return (await say("d")).friends[0]; };
  const over = await seen(song("Two", { length: 5000, ms: 20_000 }));
  assert.equal(over.playing, true, "the next song may still come");
  assert.equal((await seen(song("Two", { playing: false }))).playing, false);
  assert.equal((await say("d")).friends[0].track, song("Two").track, "what was played last stays");
  assert.equal((await seen(null)).track, "");
});

test("wrong codes", async () => {
  const { code } = await say("e");
  assert.equal((await say("e", { add: code })).wrong, "self");
  for (const add of ["ZZZZZZZZZZ", "'; DROP TABLE people", "-"]) assert.equal((await say("e", { add })).wrong, "code");
});

test("who was taken out does not come back alone", async () => {
  const [f, g] = [await say("f"), await say("g")];
  const [friend] = (await say("f", { add: g.code })).friends;
  assert.deepEqual((await say("f", { drop: friend.id })).friends, []);
  assert.deepEqual((await say("g")).friends, []);
  assert.equal((await say("g", { add: f.code })).wrong, "code");
  assert.equal((await say("f", { add: g.code })).friends.length, 1);
  assert.equal((await say("g", { drop: "nobody" })).friends.length, 1);
});

test("who leaves is forgotten", async () => {
  const { code } = await say("h");
  await say("i", { add: code });
  assert.deepEqual(await say("h", { leave: true }), {});
  assert.deepEqual((await say("i")).friends, []);
  assert.equal((await say("i", { add: code })).wrong, "code");
});

test("the owner of Rustify is added without a code", async () => {
  assert.equal((await say("k")).owner, false, "not there yet");
  assert.equal((await say("k", { add: "owner" })).wrong, "code");
  const own = await say("owner");
  assert.deepEqual([own.code, own.owner], [OWNER, false], "not offered to the owner");
  assert.equal((await say("k")).owner, true);
  const added = await say("k", { add: "owner" });
  assert.deepEqual([added.friends[0].name, added.owner, added.wrong], ["owner", false, undefined]);
  const [friend] = (await say("owner")).friends;
  assert.equal(friend.name, "k");
  await say("owner", { drop: friend.id });
  assert.equal((await say("k")).owner, false, "who was taken out is not offered it again");
  assert.ok(!JSON.stringify(await say("l")).includes(OWNER));
});

/// An open connection: what the server tells by itself, one after the other.
const watch = async (who) => {
  const socket = new WebSocket(`ws://127.0.0.1:${PORT}/`, { headers: { "rustify-key": key(who) } });
  const [came, waiting] = [[], []];
  socket.onmessage = ({ data }) => { const next = waiting.shift(); next ? next(data) : came.push(data); };
  const closed = async () => { for (let i = 0; i < 100 && socket.readyState < WebSocket.CLOSING; i++) await new Promise((r) => setTimeout(r, 30)); return socket.readyState >= WebSocket.CLOSING; };
  const next = () => came.length ? Promise.resolve(came.shift()) : new Promise((done, fail) => { waiting.push(done); setTimeout(() => fail(new Error("nothing came")), 3000).unref(); });
  return { socket, closed, came, next, news: async () => JSON.parse(await next()) };
};

test("who is connected sees everything at once", async () => {
  const { code } = await say("m");
  await say("n");
  const n = await watch("n");
  assert.deepEqual((await n.news()).friends, []);
  await say("m", { add: (await say("n")).code });
  assert.equal((await n.news()).friends[0].name, "m", "added by the other");
  await say("m", { song: song("Live") });
  const [friend] = (await n.news()).friends;
  assert.deepEqual([JSON.parse(friend.track).name, friend.playing], ["Live", true]);
  await say("m", { song: null });
  assert.equal((await n.news()).friends[0].track, "");
  await say("n", { drop: friend.id });
  assert.deepEqual((await n.news()).friends, []);
  await say("n", { add: code });
  assert.equal((await n.news()).friends.length, 1);
  await say("m");
  n.socket.send("?");
  assert.equal(await n.next(), ".", "nothing new was not told");
  await say("m", { leave: true });
  assert.deepEqual((await n.news()).friends, []);
  const again = await watch("n");
  assert.equal((await again.news()).friends.length, 0);
  assert.ok(await n.closed()); // a new connection takes the place of the old one
  await say("n", { leave: true });
  assert.ok(await again.closed());
});

test("a stranger is not connected", async () => { const o = await watch("nobody"); assert.ok(await o.closed()); assert.deepEqual(o.came, []); });

test("nonsense is refused", async () => {
  for (const body of ["", "{", "null", "[]", '{"key":"short"}', JSON.stringify({ key: key("j"), name: "x".repeat(9000) })]) assert.equal((await raw(body)).status, 400);
  assert.equal((await raw(undefined, "GET")).status, 405);
  const strange = await say("j", { name: { a: 1 }, cover: 7, add: ["x"], drop: {}, song: { track: 5, length: "long", ms: -1 } });
  assert.deepEqual([strange.friends, strange.wrong], [[], "code"]);
});
