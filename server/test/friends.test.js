// npm test: the real server on this computer, with an empty memory of its own
import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const PORT = 9121;
const memory = mkdtempSync(join(tmpdir(), "rustify-friends-"));
let server;
const raw = (body, method = "POST") => fetch(`http://127.0.0.1:${PORT}/`, { method, body });
const key = (who) => who.padEnd(64, "x");
const say = async (who, more = {}) => (await raw(JSON.stringify({ key: key(who), name: who, cover: "", ...more }))).json();
const song = (name, more = {}) => ({ track: JSON.stringify({ name }), length: 200_000, ms: 1000, playing: true, ...more });

before(async () => {
  server = spawn(process.execPath, ["node_modules/wrangler/bin/wrangler.js", "dev", "--port", PORT, "--persist-to", memory], { stdio: "ignore" });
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

test("nonsense is refused", async () => {
  for (const body of ["", "{", "null", "[]", '{"key":"short"}', JSON.stringify({ key: key("j"), name: "x".repeat(9000) })]) assert.equal((await raw(body)).status, 400);
  assert.equal((await raw(undefined, "GET")).status, 405);
  const strange = await say("j", { name: { a: 1 }, cover: 7, add: ["x"], drop: {}, song: { track: 5, length: "long", ms: -1 } });
  assert.deepEqual([strange.friends, strange.wrong], [[], "code"]);
});
