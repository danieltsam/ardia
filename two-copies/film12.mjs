import { spawn, spawnSync } from "node:child_process";
import { createHash, randomUUID } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, renameSync, writeFileSync } from "node:fs";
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
const cloud = { on: false, folders: [], timer: null, carried: 0 };
const filesIn = (root, at = "") => readdirSync(join(root, at), { withFileTypes: true }).flatMap((e) => (e.name.startsWith(".") ? [] : e.isDirectory() ? filesIn(root, join(at, e.name)) : [join(at, e.name)]));
const carry = () => {
  if (!cloud.on) return;
  for (const [from, to] of [cloud.folders, [...cloud.folders].reverse()]) for (const file of filesIn(from)) {
    if (existsSync(join(to, file))) continue;
    try { mkdirSync(join(to, file, ".."), { recursive: true }); const half = join(to, file, "..", `.carry-${randomUUID()}`); copyFileSync(join(from, file), half); renameSync(half, join(to, file)); cloud.carried += 1; } catch {}
  }
};
const quits = /^(quit|kill|same|film)/.test(mode);
const goesOn = !mode.startsWith("same");
const films = mode.startsWith("film");
const wanted = "Handbook";
const inFolder = mode.endsWith("folder");
const late = mode.startsWith("quitlate");
const waits = Number(mode.match(/^(?:quit|kill|same|film)(\d+)-/)?.[1] ?? (late ? 75 : 0));
const killed = mode.startsWith("kill");
const marks = (copy) => {
  const session = JSON.parse(readFileSync(join(copy.data, "session.json"), "utf8"));
  const here = session.syncMark ?? "";
  const root = join(copy.data, "sync");
  const dir = join(root, `g${JSON.parse(readFileSync(join(root, "CURRENT"), "utf8")).gen}`);
  const names = readdirSync(dir).filter((n) => n.endsWith(".nns")).sort((x, y) => (x === "snapshot.nns" ? -1 : y === "snapshot.nns" ? 1 : x.localeCompare(y)));
  let doc = null;
  for (const name of names) { try { doc = JSON.parse(JSON.parse(readFileSync(join(dir, name), "utf8")).h).doc ?? doc; } catch {} }
  const sync = doc?.sessionMark ?? "";
  return `${sync && sync === here ? "MATCH" : "DIFFER"} (sync's ${sync.slice(-6) || "none"}, the session's ${here.slice(-6) || "none"}), still owed a new match: ${Object.keys(doc?.rebaseScopes ?? {}).length}`;
};
try {
  const all = await Promise.all(["A", "B"].map((name) => start(name)));
  let [a, b] = all;
  copies.push(...all);
  const list = async (copy) => { const found = await copy.call("tabs.list"); return found.tabs ?? found; };
  const named = async (copy, name) => (await list(copy)).find((t) => t.url.endsWith(`:18315/${name}`));
  const ops = async (copy, ...wanted) => { const made = await copy.call("apply", { ops: wanted }); if (!made.ok) throw new Error(`STOP ${copy.name} refused ${JSON.stringify(made).slice(0, 300)}`); return made; };
  const syncAll = async (rounds) => { for (let n = 0; n < rounds; n += 1) { for (const copy of all) await copy.call("sync.now").catch(() => null); await sleep(700); } };
  await ops(a, inFolder ? { op: "group.create", urls: [page("Docs")], name: "Work", pinned: true } : { op: "open", urls: [page("Docs")], pin: "row" }, { op: "open", urls: [page("News")], pin: "row" });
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
    mkdirSync(there, { recursive: true }); cloud.folders = [shared, there]; cloud.on = true; carry(); cloud.timer = setInterval(carry, 200);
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
  await until("B has the pin", async () => named(b, "Docs"), 60_000);
  const on = { A: (await named(a, "Docs")).id, B: (await named(b, "Docs")).id };
  const pin = async (copy) => (await list(copy)).find((t) => t.id === on[copy.name]);
  const look = (t) => (t ? `name ${t.customTitle ?? "-"}, page ${t.url.split("/").pop()} (${t.page}, title ${t.title}), ${t.group ? "in the folder" : t.pinned ? "loose pin" : "ORDINARY TAB"}` : "GONE");
  const tell = async (when) => note(`${mode} ${when} | ${(await Promise.all(all.map(async (copy) => `${copy.name}: ${look(await pin(copy))}`))).join(" | ")}`);
  for (const copy of all) for (const id of (spawnSync("xdotool", ["search", "--class", "ardia-settings"], { env: { ...process.env, ...copy.display }, encoding: "utf8" }).stdout ?? "").split("\n").filter(Boolean)) spawnSync("xdotool", ["windowmove", id, "3000", "0"], { env: { ...process.env, ...copy.display } });
  await sleep(700);
  const record = async (part) => {
    const tapes = await Promise.all(all.map((copy) => {
      const file = join(out, `${mode}-${part}-${copy.name}.mp4`);
      return smoke.startRecorder({ ...smoke.recorderCommand({ display: copy.display.DISPLAY, size: smoke.XVFB_SCREEN, file }), env: { ...process.env, ...copy.display }, file, log: join(copy.dir, `tape-${part}.log`) });
    }));
    const from = Date.now();
    return { at: async (s) => { const left = from + s * 1000 - Date.now(); if (left > 0) await sleep(left); else if (left < -400) note(`${mode} part ${part} is late by ${-left} ms at ${s} s`); }, stop: () => Promise.all(tapes.map((tape) => tape.stop())) };
  };
  const open = async (copy) => { await ops(copy, { op: "tab.activate", tab: on[copy.name] }); await until(`${copy.name} loads the pin`, async () => { const t = await pin(copy); return ["loaded", "adopted"].includes(t.page) && !t.loading; }); };
  await open(b);
  await open(a);
  const quick = mode.startsWith("quick");
  const own = async (copy) => ((await pin(copy))?.pinnedUrl ?? "-").split("/").pop();
  await ops(a, { op: "tab.rename", tab: on.A, title: "Guide" });
  await until("both say Guide", async () => { await syncAll(1); return (await Promise.all(all.map(pin))).every((t) => t.customTitle === "Guide"); });
  await a.call("tabs.navigate", { tab: on.A, url: page("Chapter-2") });
  await until("A goes on", async () => { const t = await pin(a); return t.url.endsWith("Chapter-2") && !t.loading; });
  await syncAll(4);
  await sleep(35_000);
  await tell("START");
  note(`${mode} OWN ADDRESS before anything A ${await own(a)}, B ${await own(b)}`);
  cloud.on = false;
  note(`${mode} A IS OFFLINE, sync still on, ${cloud.carried} files carried so far`);
  for (let n = 0; n < 4 && ((await pin(b))?.pinned || (await pin(b))?.group); n += 1) await ops(b, { op: "tab.unpin", tabs: [on.B] });
  await b.call("sync.now"); await sleep(1500); await b.call("sync.now");
  await tell("B REMOVED THE PIN");
  if (!(await pin(b)) || (await pin(b)).pinned || (await pin(b)).group) throw new Error("STOP B's tab isn't an ordinary tab");
  await sleep(3000);
  await ops(a, { op: "tab.rename", tab: on.A, title: "Manual" });
  await a.call("sync.now"); await sleep(1500);
  await tell("A RENAMED IT TO MANUAL WHILE OFFLINE");
  const tape = await record("1");
  cloud.on = true; carry();
  const joined = Date.now();
  await until("B has the pin again", async () => { const s = await list(b); return s.some((t) => (t.pinned || t.group) && /Docs|Chapter-2/.test(t.url)); }, 60_000);
  const back = Date.now() - joined;
  const t = await pin(b);
  note(`${mode} THE PIN IS BACK ON B after ${back} ms, ${t && (t.pinned || t.group) ? "the old open tab is the pin" : "ANOTHER tab is the pin"}, own address A ${await own(a)}, B ${await own(b)}`);
  if (!quick) await sleep(30_000);
  await ops(a, { op: "tab.rename", tab: on.A, title: "Handbook" });
  const did = Date.now();
  note(`${mode} A RENAMED IT TO HANDBOOK ${did - joined} ms after it was online again`);
  let before = "";
  while (Date.now() - did < 40_000) { const seen = (await Promise.all(all.map(pin))).map((x) => x?.customTitle ?? "none").join(" / "); if (seen !== before) note(`${mode} ${Date.now() - did} ms later the names on A / B are ${seen}`); before = seen; await sleep(250); }
  await tape.stop();
  await syncAll(6);
  await tell("END");
  const names = (await Promise.all(all.map(pin))).map((x) => x?.customTitle ?? "none");
  note(`${mode} RESULT renamed ${quick ? "at once" : "after 30 s"} | now A says ${names[0]}, B says ${names[1]} | ${names.every((n) => n === "Handbook") ? "KEPT" : "UNDONE"}`);
  for (const copy of all) copy.shot("END");
} catch (error) {
  failed = error;
  note(`FAILED ${mode} ${error.stack?.split("\n").slice(0, 3).join(" ")}`);
  for (const copy of copies) { try { copy.shot("failed"); } catch {} }
} finally {
  for (const copy of copies) { for (const line of copy.log().split("\n").filter((l) => /\[sync\]|panicked|slept|discard/i.test(l)).slice(-10)) note(`${copy.name} log ${line.slice(0, 220)}`); await copy.family.stop().catch(() => null); }
  clearInterval(cloud.timer);
  server.close();
}
process.exit(failed ? 1 : 0);
