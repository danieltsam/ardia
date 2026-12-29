import { readFileSync, writeFileSync } from "node:fs";
const lib = "scripts/agent/film-flow-lib.mjs";
const text = readFileSync(lib, "utf8");
const at = process.env.PIN_FROM ? JSON.parse(process.env.PIN_FROM) : { x: 100, y: 132 };
const to = process.env.PIN_TO ? JSON.parse(process.env.PIN_TO) : { x: 100, y: 216 };
const scenario = `  "pin-folder-drag": {
    name: "pin-folder-drag",
    description: "Drag a pin that shows another page from one folder into another, then press Cmd+Return to go back to its own page",
    route: new URL("../../film/start.html", import.meta.url).href,
    fps: DEFAULT_FPS,
    window: "main",
    holdSec: 1,
    seed: { sidebarOpen: true, settings: { tabLayout: "sidebar", addressBar: "toolbar" }, env: {} },
    actions: [
      { type: "rpc", method: "new_tab", params: { url: new URL("../../film/contents.html", import.meta.url).href }, saveAs: "book", label: "open-book" },
      { type: "rpc", method: "new_tab", params: { url: new URL("../../film/notes.html", import.meta.url).href, background: true }, saveAs: "notes", label: "open-notes" },
      { type: "wait", ms: 1500, label: "settle-open" },
      { type: "rpc", method: "apply", params: { ops: [{ op: "group.create", tabs: ["$book.tab"], name: "To Read", color: "blue", pinned: true }] }, label: "first-folder" },
      { type: "rpc", method: "apply", params: { ops: [{ op: "group.create", tabs: ["$notes.tab"], name: "Reading Now", color: "green", pinned: true }] }, label: "second-folder" },
      { type: "wait", ms: 2000, label: "settle-folders", capture: "own-page" },
      { type: "rpc", method: "navigate", params: { tab: "$book.tab", url: new URL("../../film/chapter.html", import.meta.url).href }, label: "read-on" },
      { type: "wait", ms: 2000, label: "settle-chapter", capture: "other-page" },
      ...dragMain("drag-pin", [${JSON.stringify(at)}, { x: ${at.x + 8}, y: ${at.y + 12} }, ${JSON.stringify(to)}]),
      { type: "wait", ms: 2000, label: "settle-dropped", capture: "dropped" },
      { type: "rpc", method: "input", params: { actions: [{ type: "key", key: "cmd-enter" }] }, label: "command-return" },
      { type: "wait", ms: 2500, label: "settle-returned", capture: "after-command-return" },
    ],
    keyframes: [
      { label: "own-page", atSec: 3.0 },
      { label: "other-page", atSec: 5.0 },
      { label: "dropped", atSec: 9.0 },
      { label: "after-command-return", atSec: 11.5 },
    ],
  },
`;
const helper = `const dragMain = (label, path) => dragRule(label, path).map((step) => step.params?.window === "settings" ? { ...step, params: { actions: step.params.actions } } : step);
const grainDial =`;
const mark = `  "settings-rule-drag": {`;
if (text.split(mark).length !== 2 || text.split("const grainDial =").length !== 2) throw new Error("film-flow-lib changed");
writeFileSync(lib, text.replace(mark, () => scenario + mark).replace("const grainDial =", () => helper));
