import path from "node:path";
const ts = process.argv[2] as string;
const name = process.argv[3] as string;
const { Rig, browserPath } = await import(path.join(ts, "tests/old-calls/rig.ts"));
const PROGRAM = path.join(ts, "dist/ardia-ts");
const say = (text: string) => console.log(`PROBE ${name} ${text}`);
const rig = await Rig.open(browserPath());
const DELAY = 300;
const ADD = `document.body.insertAdjacentHTML('beforeend', '<h2 class=late>late</h2>')`;
const site = Bun.serve({ port: 0, hostname: "127.0.0.1", idleTimeout: 60, async fetch(asked) {
  const at = new URL(asked.url);
  if (at.pathname === "/data") { await Bun.sleep(DELAY); return new Response("ok"); }
  return new Response(`<!doctype html><title>Page</title><p>first</p><script>fetch('/data').then(() => ${ADD})</script>`, { headers: { "content-type": "text/html" } });
} });
const url = `http://127.0.0.1:${site.port}/`;
const place = await rig.place("watch", "plain");
let drops = 0, dropped = 0;
const proxy = Bun.serve({
  port: 0, hostname: "127.0.0.1", idleTimeout: 0,
  async fetch(request, server) {
    const at = new URL(request.url);
    if (at.pathname.startsWith("/devtools/")) return server.upgrade(request, { data: { path: at.pathname } } as any) ? undefined : new Response("no", { status: 400 });
    const text = await (await fetch(`http://127.0.0.1:${place.port}${at.pathname}`)).text();
    return new Response(text.replaceAll(`127.0.0.1:${place.port}`, `127.0.0.1:${proxy.port}`).replaceAll(`localhost:${place.port}`, `127.0.0.1:${proxy.port}`), { headers: { "content-type": "application/json" } });
  },
  websocket: {
    maxPayloadLength: 256 * 1024 * 1024,
    open(ws: any) {
      ws.data.queue = [];
      const up = new WebSocket(`ws://127.0.0.1:${place.port}${ws.data.path}`);
      ws.data.up = up;
      up.onopen = () => { for (const one of ws.data.queue.splice(0)) up.send(one); };
      up.onmessage = (event) => { ws.send(String(event.data)); };
      up.onclose = () => ws.close();
    },
    message(ws: any, data) {
      let text = String(data);
      const message = JSON.parse(text);
      if (message.method === "Network.enable" && message.sessionId && drops > 0) {
        drops -= 1; dropped += 1;
        ws.data.up.send(JSON.stringify({ id: 900000 + dropped, method: "Target.detachFromTarget", params: { sessionId: message.sessionId } }));
      }
      if (ws.data.up.readyState === 1) ws.data.up.send(text); else ws.data.queue.push(text);
    },
    close(ws: any) { ws.data.up?.close(); },
  },
} as any);
const script = async (body: string, drop: number) => {
  drops = drop; dropped = 0;
  const got = await rig.run(PROGRAM, ["browse", "--port", String(proxy.port), "--session", "w", "script", "--close", "--json"], place, `const count = p => p.evaluate(() => document.querySelectorAll('.late').length); ${body}`);
  let value: unknown; try { value = JSON.parse(got.out).data.value; } catch { value = `exit ${got.exit} ${(got.out + got.err).slice(0, 200)}`; }
  return { value, dropped };
};
const cases: [string, string][] = [
  ["withTab", `return await withTab('${url}', count)`],
  ["goto", `return await withTab('about:blank', async p => { await p.goto('${url}'); return count(p); })`],
];
await script("return 1", 0);
for (const drop of [0, 1]) for (const [label, body] of cases) {
  const seen: string[] = []; let lost = 0;
  for (let turn = 0; turn < 10; turn += 1) { const got = await script(body, drop); seen.push(String(got.value)); lost += got.dropped; }
  const good = seen.filter((one) => one === "1").length;
  say(`${label}, session dropped ${drop ? "while Network is switched on" : "never"}: late content there in ${good} of 10 (drops ${lost})${good + seen.filter((one) => one === "0").length < 10 ? " OTHER " + seen.find((one) => one !== "0" && one !== "1") : ""}`);
}
await rig.run(PROGRAM, ["browse", "--port", String(proxy.port), "--session", "w", "close"], place);
await place.done(); proxy.stop(true); site.stop(true); rig.close(); process.exit(0);
