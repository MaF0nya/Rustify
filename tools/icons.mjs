// Copies the drawings of Spotify's icons from the installed Spotify to assets/spotify/icons.txt, once.
// They belong to Spotify: only for this computer. The numbers are places in the lists of Spotify 1.2.x from
// December 2026; with another version look at the sheet first (node tools/icons.mjs sheet.html).
// A line of the result: name, view box, fill rule (w or e), path.
import { readFileSync, readdirSync, writeFileSync, mkdirSync } from "node:fs";
const dir = process.env.APPDATA + "/Spotify/Apps/xpui", out = new URL("../assets/spotify/", import.meta.url);
const modules = readFileSync(dir + "/xpui-modules.js", "utf8"), first = [], more = [];
for (const m of modules.matchAll(/_C\)\(\[((?:\{size:\d+,svgContent:(?:\\"(?:(?!\\").)*\\"|"(?:[^"\\]|\\.)*"|`[^`]*`|'(?:[^'\\]|\\.)*')\},?)+)\]/g)) {
  const sizes = {}; for (const p of m[1].matchAll(/size:(\d+),svgContent:\\?["'`](.*?)\\?["'`]\}/g)) sizes[p[1]] = p[2].replace(/\\\\?'/g, "'");
  first.push(sizes);
}
const seen = new Set(first.flatMap((o) => Object.values(o)));
for (const f of [...readdirSync(dir).filter((f) => f.endsWith(".js")).map((f) => dir + "/" + f), dir + "/helper/spicetifyWrapper.js"]) {
  const s = readFileSync(f, "utf8").replace(/\\"/g, '"').replace(/\\\\/g, "\\"), add = (v, svg) => { if (!seen.has(svg)) { seen.add(svg); more.push([v, svg]); } };
  for (const m of s.matchAll(/size:(\d+),svgContent:["'`]((?:(?!["`]\}).)*)["'`]\}/g)) add(m[1], m[2]);
  for (const m of s.matchAll(/viewBox:"0 0 (\d+) \d+"[^]{0,400}?children:([^]{0,4000}?)\}\)\}?\)/g)) { const p = [...m[2].matchAll(/d:"([^"]+)"/g)].map((x) => `<path d="${x[1]}"/>`).join(""); if (p) add(m[1], p); }
}
const LIST = { home: 81, homefull: 28, search: 109, browse: 30, bell: 92, friends: 77, back: 51, forward: 52, list: 85, lines: 88, play: 100, pause: 95, previous: 111, next: 112, downloaded: 63, pencil: 64,
  plus: 103, mix: 124, dots: 91, microphone: 34, queue: 107, devices: 59, mute: 132, volume1: 133, volume2: 134, volume3: 135, pip: 96, up: 53, down: 50, saved: 48, clock: 121, note: 122, person: 128, trash: 57,
  check: 49, cross: 137, save: 102, heart: 79, external: 69, addqueue: 36, addto: 35, gear: 74, album: 37, artist: 41, computer: 61, laptop: 58, phone: 8, speaker: 60, folder: 72 };
const MORE = { shuffle: [103, 104], repeat1: [53, 54], repeat: [55, 56], fullscreen: [160], link: [20, 21], exitfull: [67, 68] };
const lines = [], put = (name, box, svg) => { for (const p of svg.matchAll(/<path([^>]*)>/g)) lines.push([name, box, /evenodd/.test(p[1]) ? "e" : "w", p[1].match(/ d=["']([^"']+)/)[1]].join("\t")); };
for (const [name, n] of Object.entries(LIST)) for (const [size, svg] of Object.entries(first[n])) put(name + size, `0 0 ${size} ${size}`, svg);
for (const [name, list] of Object.entries(MORE)) for (const n of list) put(name + more[n][0], `0 0 ${more[n][0]} ${more[n][0]}`, more[n][1]);
const cart = JSON.parse(readFileSync(dir + "/spicetify-routes-marketplace.json", "utf8")).icon;
put("cart24", "151.909 72.923 76.465 68.262", cart);
if (process.argv[2]) { const names = [...new Set(lines.map((l) => l.split("\t")[0]))]; writeFileSync(process.argv[2], `<meta charset=utf-8><style>body{background:#112;color:#9ab;font:10px Arial;display:grid;grid-template-columns:repeat(16,75px);margin:4px;text-align:center}div{height:58px}</style>` + names.map((n) => { const own = lines.map((l) => l.split("\t")).filter((l) => l[0] === n); return `<div><svg viewBox="${own[0][1]}" width=34 height=34 fill=#fff>${own.map((l) => `<path d="${l[3]}" fill-rule="${l[2] === "e" ? "evenodd" : "nonzero"}"/>`).join("")}</svg><br>${n}</div>`; }).join("")); }
mkdirSync(out, { recursive: true }); writeFileSync(new URL("icons.txt", out), lines.join("\n") + "\n"); console.log(lines.length, "paths");
