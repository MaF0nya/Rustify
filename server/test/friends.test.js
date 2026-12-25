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

test("a phone stands for the same person as the computer", async () => {
  const [pc, friend, own] = [await say("pc"), await say("friend"), await say("phones friend")];
  await say("pc", { add: friend.code });
  await say("phone", { add: own.code });
  await say("phone", { add: pc.code }); // they were friends of each other before
  const { link } = await say("pc", { link: true });
  assert.match(link, /^[0-9A-HJKMNP-TV-Z]{8}$/);
  assert.equal((await say("pc")).link, undefined);
  assert.equal((await say("friend", { add: link })).wrong, "code", "it is no code of a friend");
  assert.equal((await say("pc", { join: link })).wrong, "self");
  assert.equal((await say("phone", { join: "ZZZZ-ZZZZ" })).wrong, "code");
  const [onPc, onPhone] = [await watch("pc"), await watch("phone")];
  await onPc.news(); await onPhone.news();
  const phone = await say("phone", { join: link.toLowerCase() });
  assert.deepEqual([phone.wrong, phone.code, phone.devices, phone.friends.map((f) => f.name).sort()], [undefined, pc.code, 1, ["friend", "phones friend"]]);
  assert.ok(await onPhone.closed());
  assert.equal((await onPc.news()).friends.length, 2, "the computer sees it at once");
  assert.equal((await say("other", { join: link })).wrong, "code", "a code is good for one device");
  const again = await watch("phone");
  assert.equal((await again.news()).friends.length, 2);
  onPc.socket.send("?");
  while ((await onPc.next()) !== "."); // the phone has not taken its place
  await say("phone", { song: song("Shared") });
  assert.equal(JSON.parse((await say("friend")).friends[0].track).name, "Shared");
  assert.equal((await say("friend")).friends.length, 1);
  await say("phone", { leave: true });
  assert.equal((await say("friend")).friends.length, 1, "only the phone has gone");
  assert.deepEqual((await say("phone")).friends, []);
  await say("phone", { join: (await say("pc", { link: true })).link });
  await say("pc", { leave: true });
  assert.deepEqual((await say("friend")).friends, []);
  assert.deepEqual([(await say("phone")).friends, (await say("phone")).code === pc.code], [[], false]);
});

test("the parts that are left out are the same on both", async () => {
  const track = (n) => "spotify:track:" + String(n).padStart(22, "0");
  await say("one");
  await say("two", { join: (await say("one", { link: true })).link });
  assert.deepEqual((await say("one", { cuts: { since: 0, first: true, set: { [track(1)]: [[0, 5000]], [track(2)]: [[10, 700]], nonsense: [[1, 2]], [track(3)]: [[5, 1]], [track(4)]: "x" } } })).cuts, { [track(1)]: [[0, 5000]], [track(2)]: [[10, 700]] });
  const two = await say("two", { cuts: { since: 0, first: true, set: { [track(1)]: [[9, 99]], [track(5)]: [[1, 1000]] } } });
  assert.deepEqual(two.cuts, { [track(1)]: [[0, 5000]], [track(2)]: [[10, 700]], [track(5)]: [[1, 1000]] }, "what is known stays");
  const line = await watch("one");
  assert.equal((await line.news()).cut, two.cut);
  await say("two", { cuts: { since: two.cut, set: { [track(2)]: [] } } });
  const { cut } = await line.news();
  assert.ok(cut > two.cut);
  assert.deepEqual((await say("one", { cuts: { since: two.cut } })).cuts, { [track(2)]: [] });
  assert.deepEqual((await say("one", { cuts: { since: cut } })).cuts, {});
  assert.equal((await say("one", { cuts: { since: cut, set: { [track(2)]: [] } } })).cut, cut, "the same is no change");
  assert.deepEqual((await say("stranger", { cuts: { since: 0 } })).cuts, {});
});

test("own files are called the same on both, and only the other device is told that one plays", async () => {
  const file = (n) => String(n).padStart(32, "a");
  const look = { uri: "", file: "track01", ms: 5000, name: "Name", artist: "Who", cover: "QUJD-_" };
  await say("pc");
  await say("phone", { join: (await say("pc", { link: true })).link });
  const [pc, phone] = [await watch("pc"), await watch("phone")];
  await pc.news(); await phone.news();
  const set = Object.fromEntries(Array.from({ length: 14 }, (_, n) => [file(n), { ...look, ms: n + 1 }]));
  await say("pc", { files: { since: 0, set: { ...set, nonsense: look, [file(99)]: "x" } } });
  assert.ok((await phone.news()).file > 0);
  const { files: first } = await say("phone", { files: { since: 0 } });
  assert.deepEqual([Object.keys(first.looks).length, first.looks[file(0)]], [12, { ...look, ms: 1 }]);
  const { files: rest, file: last } = await say("phone", { files: { since: first.at } });
  assert.deepEqual([Object.keys(rest.looks).length, rest.at], [2, last]);
  await say("pc", { files: { since: last, set: { [file(1)]: null, [file(2)]: { ...look, ms: 3 } } } });
  assert.deepEqual((await say("phone", { files: { since: last } })).files.looks, { [file(1)]: null }, "gone, and the same is no change");
  await pc.news(); await pc.news(); await phone.news();

  const mine = { track: JSON.stringify({ uri: "", name: "Mine" }), length: 200_000, ms: 1000 };
  assert.equal((await say("phone", { song: { ...mine, playing: true } })).here, undefined, "it knows itself");
  assert.equal(JSON.parse((await pc.news()).here.track).name, "Mine");
  await say("pc", { song: song("Old", { playing: false }) });
  assert.equal(JSON.parse((await say("pc")).here.track).name, "Mine", "the pause of what played before does not end it");
  await say("phone", { song: { ...mine, playing: false } });
  assert.equal((await pc.news()).here, undefined);
  await say("phone", { song: { track: JSON.stringify({ uri: "spotify:track:1", name: "S" }), length: 9000, ms: 1, playing: true } });
  assert.equal((await say("pc")).here, undefined, "a song of Spotify is seen there");
});

test("whoever hears a song first draws it for all", async () => {
  const track = "spotify:track:" + "7".padStart(22, "0");
  const curve = { ms: 4000, marks: [2000], loud: "0123456789ABCDEFo" };
  assert.equal((await say("ear", { curves: { get: track } })).curve, undefined);
  await say("ear", { curves: { set: { [track]: { ...curve, who: "ear" }, nonsense: curve, ["spotify:track:" + "8".padStart(22, "0")]: { ...curve, loud: "<b>" } } } });
  await say("other ear", { curves: { set: { [track]: { ...curve, ms: 1 } } } });
  assert.deepEqual((await say("stranger", { curves: { get: track } })).curve, curve);
  assert.equal((await say("stranger", { curves: { get: "nonsense" } })).curve, undefined);
});

test("a stranger is not connected", async () => { const o = await watch("nobody"); assert.ok(await o.closed()); assert.deepEqual(o.came, []); });

test("nonsense is refused", async () => {
  for (const body of ["", "{", "null", "[]", '{"key":"short"}', JSON.stringify({ key: key("j"), name: "x".repeat(9000) }), JSON.stringify({ key: key("j"), cuts: {}, name: "x".repeat(200_000) })]) assert.equal((await raw(body)).status, 400);
  assert.equal((await raw(undefined, "GET")).status, 405);
  const strange = await say("j", { name: { a: 1 }, cover: 7, add: ["x"], drop: {}, song: { track: 5, length: "long", ms: -1 } });
  assert.deepEqual([strange.friends, strange.wrong], [[], "code"]);
});
