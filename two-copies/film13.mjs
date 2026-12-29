import { spawn, spawnSync } from "node:child_process";
import { createHash, randomUUID } from "node:crypto";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, symlinkSync, writeFileSync } from "node:fs";
import http from "node:http";
import { tmpdir, totalmem } from "node:os";
import { join, resolve } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { pathToFileURL } from "node:url";

const repo = process.cwd();
const smoke = await import(pathToFileURL(join(repo, "scripts/linux/smoke-gpui.mjs")).href);
const reauth = await import(pathToFileURL(join(repo, "scripts/linux/reauth-check.mjs")).href);
const [pkg, outArg, mode = "menu", nth = "1"] = process.argv.slice(2);
const out = resolve(outArg);
mkdirSync(out, { recursive: true });
const scratch = mkdtempSync(join(tmpdir(), "two-"));
const layout = smoke.resolveAppLayout(resolve(pkg));
smoke.checkLayout(layout);
const note = (text) => console.log(`NOTE ${text}`);
const words = [...readFileSync(join(repo, "packages/core-rs/crates/ardia-sync-core/src/wordlist.rs"), "utf8").matchAll(/"([a-z]+)"/g)].map((m) => m[1]);
if (words.length !== 2048) throw new Error(`word list has ${words.length}`);
const phraseOf = (key) => {
  const bits = [...key, createHash("sha256").update(key).digest()[0]].map((b) => b.toString(2).padStart(8, "0")).join("");
  return bits.match(/.{11}/g).map((b) => words[parseInt(b, 2)]).join(" ");
};
const server = http.createServer((req, res) => { const path = decodeURIComponent(req.url.slice(1)) || "Start"; const name = path.replaceAll("-", " "); const next = { Docs: "Chapter-2", Chat: "Team-room" }[path]; res.setHeader("content-type", "text/html"); const color = { Docs: "1d4ed8", "Chapter-2": "dc2626", Chat: "15803d", "Team-room": "ea580c" }[path] ?? "6b7280"; res.end(`<title>${name}</title><link rel="icon" href="data:image/svg+xml,%3Csvg xmlns=%27http://www.w3.org/2000/svg%27 viewBox=%270 0 32 32%27%3E%3Crect width=%2732%27 height=%2732%27 rx=%277%27 fill=%27%23${color}%27/%3E%3C/svg%3E"><body style="margin:60px;font:28px sans-serif"><h1 style="font-size:56px">${name}</h1>${next ? `<a href="/${next}" style="position:fixed;inset:0;padding:220px 60px">Go to ${next.replaceAll("-", " ")}</a>` : ""}`); });
await new Promise((done) => server.listen(18315, "127.0.0.1", done));
const page = (name) => `http://127.0.0.1:18315/${name}`;
const until = async (what, probe, ms = 40_000) => {
  for (const end = Date.now() + ms; Date.now() < end; await sleep(300)) { const found = await probe(); if (found) return found; }
  throw new Error(`waited in vain: ${what}`);
};

async function start(name, again = false) {
  const dir = join(scratch, name);
  const data = join(dir, "data");
  if (!again) { mkdirSync(data, { recursive: true, mode: 0o700 }); smoke.seedSession(data); }
  const marker = randomUUID();
  const plan = reauth.launchPlan({ launcher: layout.launcher, args: ["--no-onboarding", "--ozone-platform=x11", "--no-sandbox"], scratch: dir, dataDir: data, marker, base: process.env });
  if (!again) for (const path of [plan.env.HOME, plan.env.XDG_RUNTIME_DIR]) mkdirSync(path, { mode: 0o700 });
  const own = plan.args.indexOf(reauth.KEYRING_SESSION);
  if (own < 0) throw new Error("STOP the password store of the test has moved");
  plan.args[own] = join(repo, "two-copies/keyring-again");
  const proc = spawn(plan.command, plan.args, { cwd: layout.runtime, env: plan.env, detached: true, stdio: ["ignore", "pipe", "pipe"] });
  const family = smoke.watchProcessFamily(proc.pid, { marker });
  let log = "";
  for (const stream of [proc.stdout, proc.stderr]) stream.on("data", (chunk) => (log += chunk));
  const client = await until(`${name} opens its socket`, () => smoke.tryConnectUnix(join(data, smoke.SOCKET_NAME)).catch(() => null), 90_000);
  let id = 0;
  const call = (method, params = {}) => client.request(++id, method, params);
  const hello = await until(`${name} says hello`, () => call("hello", { protocol: smoke.CONTROL_PROTOCOL }).catch(() => null));
  await until(`${name} has a window`, async () => smoke.statusReady(await call("status").catch(() => null)));
  const display = smoke.xDisplayOf(smoke.markedEnvirons(marker), { DISPLAY: process.env.DISPLAY, XAUTHORITY: process.env.XAUTHORITY });
  note(`${name} is Ardia ${hello.version}`);
  let shots = 0;
  const shot = (label) => writeFileSync(join(out, `${mode}-${nth}-${name}-${String(++shots).padStart(2, "0")}-${label}.png`), smoke.encodePng(smoke.captureX11Frame(display, join(dir, "frame.ppm"))));
  const input = (...actions) => call("input", { window: "settings", actions });
  const click = async (at, wait = 900) => { await input({ type: "click", x: at[0], y: at[1] }); await sleep(wait); };
  const settings = async () => {
    await call("open_url", { url: "ardia://settings/general" });
    await until("Settings opens", () => /"ardia-settings"/.test(spawnSync("xwininfo", ["-root", "-tree"], { encoding: "utf8", env: { ...process.env, ...display } }).stdout));
    await sleep(1200);
    await click(reauth.SETTINGS_SPOTS.search);
    await input({ type: "text", text: "sync" });
    await sleep(700);
    await click(reauth.SETTINGS_SPOTS.firstResult, 1300);
  };
  const shotTo = (file) => writeFileSync(file, smoke.encodePng(smoke.captureX11Frame(display, join(dir, "frame.ppm"))));
  const press = (text) => {
    const image = smoke.captureX11Frame(display, join(dir, "frame.ppm"));
    const file = join(dir, "read.png");
    writeFileSync(file, smoke.encodePng(image));
    spawnSync("convert", [file, "-colorspace", "Gray", "-resize", "200%", file]);
    const rows = spawnSync("tesseract", [file, "-", "--psm", "11", "tsv"], { encoding: "utf8" }).stdout.split("\n").slice(1).map((l) => l.split("\t")).filter((c) => c[11]?.trim()).map((c) => ({ x: +c[6], y: +c[7], w: +c[8], h: +c[9], text: c[11].trim().replace(/[^A-Za-z]/g, "") }));
    const want = text.split(" ");
    const hits = rows.map((r, n) => ({ r, last: rows[n + want.length - 1], ok: want.every((w, k) => rows[n + k]?.text === w && Math.abs(rows[n + k].y - r.y) < 24) })).filter((h) => h.ok).sort((x, y) => y.r.y - x.r.y);
    if (!hits.length) throw new Error(`"${text}" isn't on ${name}'s screen: ${rows.map((r) => r.text).join(" ").slice(0, 500)}`);
    const { r, last } = hits[0];
    smoke.clickX11(display, { x: Math.round((r.x + last.x + last.w) / 4), y: Math.round((r.y + r.h / 2) / 2) }, 1);
  };
  return { name, dir, data, press, shotTo, call, click, input, shot, settings, display, family, log: () => log };
}

const find = (root, wanted) => { for (const e of readdirSync(root, { withFileTypes: true })) { const at = join(root, e.name); if (e.name === wanted) return at; if (e.isDirectory()) { try { const deep = find(at, wanted); if (deep) return deep; } catch {} } } return null; };
const keyOf = (copy) => { const name = readdirSync(copy.data).find((n) => n.startsWith("sync-key-")); return name ? readFileSync(join(copy.data, name)) : null; };
const copies = [];
let failed = null;
const quick = mode.startsWith("quick");
const renames = mode.endsWith("rename");
try {
  const all = await Promise.all(["A", "B"].map((name) => start(name)));
  let [a, b] = all;
  copies.push(...all);
  const list = async (copy) => { const found = await copy.call("tabs.list"); return found.tabs ?? found; };
  const named = async (copy, name) => (await list(copy)).find((t) => t.url.endsWith(`:18315/${name}`));
  const ops = async (copy, ...wanted) => { const made = await copy.call("apply", { ops: wanted }); if (!made.ok) throw new Error(`STOP ${copy.name} refused ${JSON.stringify(made).slice(0, 300)}`); return made; };
  const syncAll = async (rounds) => { for (let n = 0; n < rounds; n += 1) { for (const copy of all) await copy.call("sync.now").catch(() => null); await sleep(700); } };
  let phrase = "";
  await ops(a, { op: "group.create", urls: [page("News")], name: "Work", pinned: true }, { op: "group.create", urls: [page("Plan")], name: "Trips", pinned: true }, { op: "open", urls: [page("Docs")], pin: "row" });
  await sleep(1500);
  {
    await a.settings();
    await a.click(reauth.SETTINGS_SPOTS.turnOn, 0);
    await until("A turns sync on", async () => (await a.call("sync.status")).enabled === true);
    await sleep(1500);
    await a.click(reauth.SETTINGS_SPOTS.kitClose);
    const key = await until("A has a key", () => keyOf(a));
    const shared = await until("A has its folder", () => find(a.dir, "Ardia Sync"));
    const there = join(b.dir, shared.slice(a.dir.length));
    if (!existsSync(there)) { mkdirSync(join(there, ".."), { recursive: true }); symlinkSync(shared, there); }
    phrase = phraseOf(key);
    const say = (text) => (text.length > 120 ? [text.slice(0, 120), ...say(text.slice(120))] : [text]);
    await b.settings();
    await b.click([772, 586], 1200);
    for (const part of say(phraseOf(key))) await b.input({ type: "text", text: part });
    await sleep(800);
    await b.click([612, 434], 0);
    await until("B joins", async () => (await b.call("sync.status")).enabled === true);
    await sleep(1500);
    await b.click([641, 358], 900);
    await syncAll(5);
  }
  await until("B has the pins", async () => (await Promise.all(["Docs", "News", "Plan"].map((n) => named(b, n)))).every(Boolean), 60_000);
  const on = { A: (await named(a, "Docs")).id, B: (await named(b, "Docs")).id };
  const pin = async (copy) => (await list(copy)).find((t) => t.id === on[copy.name]);
  const place = async (copy, t) => { if (!t.group) return t.pinned ? "loose pin" : "ordinary tab"; const mates = (await list(copy)).filter((x) => x.group === t.group).map((x) => x.url.split("/").pop()); return mates.includes("News") ? "in Work" : mates.includes("Plan") ? "in Trips" : "in another folder"; };
  const all18315 = async (copy) => (await list(copy)).filter((t) => /Docs|Chapter-2/.test(t.url));
  const tell = async (when) => note(`${mode} ${when} | ${(await Promise.all(all.map(async (copy) => `${copy.name}: ${(await Promise.all((await all18315(copy)).map(async (t) => `${t.url.split("/").pop()} ${await place(copy, t)}, name ${t.customTitle ?? "-"}, ${t.page}${t.id === on[copy.name] ? "" : ", another tab"}`))).join(" + ") || "none"}`))).join(" | ")}`);
  const record = async (part) => {
    const tapes = await Promise.all(all.map((copy) => {
      const file = join(out, `${mode}-${part}-${copy.name}.mp4`);
      return smoke.startRecorder({ ...smoke.recorderCommand({ display: copy.display.DISPLAY, size: smoke.XVFB_SCREEN, file }), env: { ...process.env, ...copy.display }, file, log: join(copy.dir, `tape-${part}.log`) });
    }));
    const from = Date.now();
    return { at: async (s) => { const left = from + s * 1000 - Date.now(); if (left > 0) await sleep(left); else if (left < -400) note(`${mode} part ${part} is late by ${-left} ms at ${s} s`); }, stop: () => Promise.all(tapes.map((tape) => tape.stop())) };
  };
  const open = async (copy) => { await ops(copy, { op: "tab.activate", tab: on[copy.name] }); await until(`${copy.name} loads the pin`, async () => { const t = await pin(copy); return ["loaded", "adopted"].includes(t.page) && !t.loading; }); };
  const folderOf = async (copy, name) => (await named(copy, name)).group;
  const own = async (when) => { const x = await pin(a); note(`${mode} ${when} | own address ${(x?.pinnedUrl ?? "-").split("/").pop()}, shows ${x?.url.split("/").pop()}, ${x?.pinned ?? "no pin"}, ${x ? await place(a, x) : "GONE"}`); };
  const click = mode.startsWith("click");
  const stops = mode.endsWith("off");
  const xa = (...args) => spawnSync("xdotool", args.map(String), { env: { ...process.env, ...a.display }, encoding: "utf8" });
  const drag = async (from, to) => { xa("mousemove", 90, from); await sleep(250); xa("mousedown", 1); await sleep(250); for (let y = from; Math.abs(y - to) > 4; y += Math.sign(to - from) * 4) { xa("mousemove", 92, y); await sleep(35); } xa("mousemove", 92, to); await sleep(700); a.shot(`DRAG-to-${to}`); xa("mouseup", 1); await sleep(1300); };
  await own("1 JUST PINNED");
  await open(a);
  await own("2 OPENED");
  if (click) { xa("mousemove", 700, 600); await sleep(200); xa("click", 1); } else await a.call("tabs.navigate", { tab: on.A, url: page("Chapter-2") });
  await until("A goes on", async () => { const t = await pin(a); return t.url.endsWith("Chapter-2") && !t.loading && t.title === "Chapter 2"; });
  await own(`3 WENT ON BY ${click ? "A CLICK ON A LINK" : "COMMAND"}`);
  await syncAll(5);
  await own("4 SYNCED");
  if (stops) {
    const tap = async (words) => { for (let n = 0; ; n += 1) { try { a.press(words); break; } catch (e) { if (n === 5) throw e; await sleep(700); } } await sleep(900); };
    await a.settings(); await tap("Advanced"); await tap("Stop Syncing"); await a.click([585, 392], 1200); await tap("Keep Sync Data");
    await until("A's sync is off", async () => (await a.call("sync.status")).enabled !== true);
    await own("5 SYNC TURNED OFF");
  }
  for (const id of (xa("search", "--class", "ardia-settings").stdout ?? "").split("\n").filter(Boolean)) xa("windowmove", id, 3000, 0);
  await sleep(600);
  a.shot("BEFORE");
  await own("6 RIGHT BEFORE THE DRAG");
  await drag(173, 252);
  await own("7 RIGHT AFTER THE DRAG INTO THE FOLDER");
  a.shot("AFTER");
  await sleep(4000);
  await own("8 FOUR SECONDS LATER");
  note(`${mode} RESULT own address after the drag ${((await pin(a))?.pinnedUrl ?? "-").split("/").pop()}`);
} catch (error) {
  failed = error;
  note(`FAILED ${mode} ${error.stack?.split("\n").slice(0, 3).join(" ")}`);
  for (const copy of copies) { try { copy.shot("failed"); } catch {} }
} finally {
  for (const copy of copies) { for (const line of copy.log().split("\n").filter((l) => /\[sync\]|panicked|slept|discard/i.test(l)).slice(-10)) note(`${copy.name} log ${line.slice(0, 220)}`); await copy.family.stop().catch(() => null); }
  server.close();
}
process.exit(failed ? 1 : 0);
