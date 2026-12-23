// The gallery mods in packages/: their copies match this mod (scripts/mod-packages.mjs), and each opens on its own.
import { test, beforeEach } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fake, log, reset } from "./stub/herdr.mjs";
import { fakeCx } from "./fake-cx.mjs";
import { PACKAGES, problems } from "../../scripts/mod-packages.mjs";

beforeEach(() => reset());

test("each package's copies are the Flockbook mod's files (run node scripts/mod-packages.mjs)", () => {
  assert.deepEqual(PACKAGES.flatMap(problems), []);
});

test("each package's palette entry opens that package", () => {
  for (const { name } of PACKAGES) {
    const mod = JSON.parse(readFileSync(new URL(`../../packages/${name}/mods/${name}/mod.json`, import.meta.url), "utf8"));
    assert.equal(mod.place, "none");
    assert.ok(mod.palette.some((p) => p.command === "mod.open" && p.args?.name === name), name);
  }
});

test("Flockbook Resources: the palette's popup opens the Resources window of this mod and closes itself", async () => {
  const { default: Main } = await import("../../packages/flockbook-resources/mods/flockbook-resources/main.js");
  fake.props = { overlay: "launcher" };
  const m = new Main(); m.init({}, fakeCx());
  const opened = log.overlays.at(-1);
  assert.equal(opened.mod, "flockbook-resources");
  assert.equal(opened.props.view, "resources");
  // No chat to sit beside and no window size: a centered window that stays where it is dragged.
  assert.equal(opened.kind, "window");
  assert.equal(opened.key, "flockbook-resources");
  assert.equal(opened.at, undefined);
  assert.equal(opened.width, 320);
  assert.ok(opened.height > 0 && opened.height <= 1);
  assert.deepEqual(log.closed, ["launcher"]);
});

test("Flockbook Resources: built once with no overlay (herdr-app check), it opens nothing", async () => {
  const { default: Main } = await import("../../packages/flockbook-resources/mods/flockbook-resources/main.js");
  fake.props = {};
  const m = new Main(); m.init({}, fakeCx()); m.render(fakeCx());
  assert.equal(log.overlays.length, 0);
});

test("Flockbook Resources: the window draws with no agent", async () => {
  const { default: Main } = await import("../../packages/flockbook-resources/mods/flockbook-resources/main.js");
  fake.props = { view: "resources", overlay: "o1", drawer: false };
  const m = new Main(); m.init({}, fakeCx());
  assert.ok(m.render(fakeCx()));
});

import { agent, space } from "./fixtures.mjs";
import { textOf, byId } from "./stub/ui.mjs";

test("Flockbook Needs you: the palette's popup opens a Needs you tab with this mod, then closes itself", async () => {
  const { default: Main } = await import("../../packages/flockbook-needs/mods/flockbook-needs/main.js");
  fake.spaces = [space("sp1", { tabs: [{ id: "t1", active: true, name: "1" }] })];
  fake.props = { overlay: "launcher" };
  const m = new Main(); m.init({}, fakeCx());
  assert.deepEqual(log.run.at(-1), ["tab.new", { space: "sp1", name: "Needs you", mod: "flockbook-needs", props: { view: "needs" }, focus: true }]);
  assert.deepEqual(log.closed, ["launcher"]);
});

test("Flockbook Needs you: with its tab already there, the palette shows that tab", async () => {
  const { default: Main } = await import("../../packages/flockbook-needs/mods/flockbook-needs/main.js");
  fake.spaces = [space("sp1", { tabs: [{ id: "t1", active: true, name: "1" }, { id: "t2", active: false, name: "Needs you" }] })];
  fake.panes = [{ id: "p2", tab: "t2", mod: "flockbook-needs" }];
  fake.props = { overlay: "launcher" };
  const m = new Main(); m.init({}, fakeCx());
  assert.deepEqual(log.run.at(-1), ["tab.select", { id: "t2" }]);
});

test("Flockbook Needs you: the tab lists the waiting agents, asks nothing while hidden, and goes to the terminal", async () => {
  const { default: Main } = await import("../../packages/flockbook-needs/mods/flockbook-needs/main.js");
  fake.spaces = [space("sp1", { tabs: [{ id: "t1", active: true, name: "1" }, { id: "t2", active: false, name: "Needs you" }] })];
  fake.panes = [{ id: "p2", tab: "t2", mod: "flockbook-needs" }];
  fake.agents = [agent("a1", "blocked"), agent("a2", "working")];
  fake.props = { view: "needs" };
  const cx = fakeCx();
  const m = new Main(); m.init({}, cx);
  const text = textOf(m.render(cx));
  assert.match(text, /Needs you 1 /);
  assert.match(text, /Go to its terminal/);
  assert.doesNotMatch(text, /Open chat/);
  // Its tab is not the one shown: the tick asks the helper nothing.
  const before = log.exec.length;
  for (const t of cx.timers) t.f(cx);
  await cx.settle();
  assert.equal(log.exec.length, before);
  // No top bar: nothing waits on Herdr's key commands.
  assert.equal(log.run.filter(([n]) => n === "layout.select").length, 0);
});

const USAGE = "../../packages/flockbook-usage/mods/flockbook-usage/";
const jl = (...lines) => ({ code: 0, stdout: lines.map((l) => JSON.stringify(l)).join("\n") + "\n", stderr: "" });
const quotaHelper = (commands = ["quota"]) => (_c, args) => {
  const head = { type: "header", protocol: 1, sidecar: "0.1.0", cmd: args[0] }, end = { type: "end", ok: true };
  if (args[0] === "version") return jl(head, { type: "version", commands }, end);
  if (args[0] === "quota") return jl(head, { type: "quota", agent: "claude", source: "statusline", at: 1, age: 4, windows: [
    { minutes: 300, label: "5h", used: 85, left: 15, level: 20, resets_at: 1300, resets_in: "2h" },
    { minutes: 10080, label: "7d", used: 19, left: 81, level: null, resets_at: 11080, resets_in: "4d" }] }, end);
  return jl(head, end);
};
const forgetHelper = async () => (await import(`${USAGE}sidecar.js`)).forgetCommands();

test("Flockbook Usage: the palette's popup opens the Usage window, and running it again closes that window", async () => {
  const { default: Main } = await import(`${USAGE}main.js`);
  fake.props = { overlay: "launcher" };
  new Main().init({}, fakeCx());
  const opened = log.overlays.at(-1);
  assert.equal(opened.mod, "flockbook-usage");
  assert.equal(opened.props.view, "quota");
  assert.equal(opened.kind, "window");
  assert.equal(opened.key, "flockbook-usage");
  assert.equal(opened.at, undefined);
  assert.equal(opened.width, 300);
  assert.equal(opened.height, opened.props.h);
  assert.deepEqual(log.closed, ["launcher"]);
  fake.props = { overlay: "launcher2" };
  new Main().init({}, fakeCx());
  assert.equal(log.overlays.length, 1, "nothing new opened");
  assert.equal(log.closed.length, 3, "the window and both launchers closed");
});

test("Flockbook Usage: built once with no overlay (herdr-app check), it opens nothing", async () => {
  const { default: Main } = await import(`${USAGE}main.js`);
  fake.props = {};
  const m = new Main(); m.init({}, fakeCx()); m.render(fakeCx());
  assert.equal(log.overlays.length, 0);
});

test("Flockbook Usage: the window shows the bars with no Pin (no top bar), asks every minute, and grows to fit", async () => {
  await forgetHelper();
  fake.exec = quotaHelper();
  const { default: Main } = await import(`${USAGE}main.js`);
  const { cardHeight } = await import(`${USAGE}quota.js`);
  const h0 = cardHeight();
  fake.shared["flockbook.quota.card"] = "o1";
  fake.props = { view: "quota", overlay: "o1", h: h0 };
  const cx = fakeCx();
  const m = new Main(); m.init({}, cx);
  await cx.settle();
  const text = textOf(m.render(cx));
  assert.match(text, /Claude Code.*5h.*15% left.*7d.*81% left/s);
  assert.doesNotMatch(text, /Pin|Follow|Top bar/);
  assert.match(text, /×/);
  // The first reading needs another height: the window opens again under the same key, taller.
  const again = log.overlays.at(-1);
  assert.equal(again.key, "flockbook-usage");
  assert.ok(again.height > h0);
  assert.ok(cx.timers.some((t) => t.ms === 60_000), "asks every minute while open");
});

test("Flockbook Usage: with no helper the window says how to install it alone", async () => {
  await forgetHelper();
  fake.exec = () => ({ code: 127, stdout: "", stderr: "not found" });
  const { default: Main } = await import(`${USAGE}main.js`);
  fake.props = { view: "quota", overlay: "o1", h: 1 };
  const cx = fakeCx();
  const m = new Main(); m.init({}, cx);
  await cx.settle();
  assert.match(textOf(m.render(cx)), /Install the Flockbook helper.*--helper-only/);
});

const CHAT = "../../packages/flockbook-chat/mods/flockbook-chat/";

test("Flockbook Chat: from an agent's tab, the palette opens a chat tab bound to that agent, then closes itself", async () => {
  const { default: Main } = await import(`${CHAT}main.js`);
  fake.spaces = [space("sp1", { tabs: [{ id: "tb-a1", active: true, name: "api" }] })];
  fake.agents = [agent("a1", "working", { tab_name: "api" })];
  fake.props = { overlay: "launcher" };
  new Main().init({}, fakeCx());
  assert.deepEqual(log.run.at(-1), ["tab.new", { space: "sp1", name: "Chat · api", mod: "flockbook-chat", props: { view: "chat", agent: "a1" }, focus: true }]);
  assert.deepEqual(log.closed, ["launcher"]);
});

test("Flockbook Chat: that agent's chat tab already there: the palette shows it", async () => {
  const { default: Main } = await import(`${CHAT}main.js`);
  fake.spaces = [space("sp1", { tabs: [{ id: "tb-a1", active: true, name: "api" }, { id: "t9", active: false, name: "Chat · api" }] })];
  fake.panes = [{ id: "p9", tab: "t9", mod: "flockbook-chat" }];
  fake.agents = [agent("a1", "working", { tab_name: "api" })];
  fake.props = { overlay: "launcher" };
  new Main().init({}, fakeCx());
  assert.deepEqual(log.run.at(-1), ["tab.select", { id: "t9" }]);
});

test("Flockbook Chat: built once with no overlay (herdr-app check), it opens nothing", async () => {
  const { default: Main } = await import(`${CHAT}main.js`);
  fake.props = {};
  const m = new Main(); m.init({}, fakeCx()); m.render(fakeCx());
  assert.equal(log.run.filter(([n]) => n === "tab.new").length, 0);
});

// A layout with the chat and the tab's terminals in one stack.
const chatStack = (active) => ({ type: "column", children: [{ id: "chat-view", type: "stack", active, children: [
  { id: "chat-view-chat", type: "block", content: { mod: "flockbook-chat", props: { view: "panel" } } },
  { id: "main", type: "block", content: { tab: "active" } }] }] });

test("Flockbook Chat in a layout: each tab keeps its view, a tab with no agent shows its terminals", async (t) => {
  const { default: Main, plainTitle, shortFolder } = await import(`${CHAT}main.js`);
  fake.exec = null;
  fake.agents = [agent("a1", "idle", { tab: "tb1" }), agent("a2", "idle", { tab: "tb2" })];
  const go = (id) => { fake.spaces = [space("sp1", { tabs: ["tb1", "tb2", "tb3"].map((t) => ({ id: t, name: t, active: t === id })) })]; };
  const selects = () => log.run.filter(([n]) => n === "layout.select").map(([, a]) => a.child);
  const shows = (child) => { fake.layout = chatStack(child); };
  go("tb1"); shows("main");
  fake.props = { view: "panel" };
  const cx = fakeCx(); const m = new Main(); m.init({}, cx);
  m.follow(cx);
  assert.deepEqual(selects(), [], "a tab opens on its terminals");
  // The palette's entry, a key or the header's button: the launcher switches the shown tab and closes itself.
  // The palette's entry or a key: the launcher only remembers the view. Loading it makes Herdr drop the panel's waiting
  // calls, so the panel shows the chat, and starts to read, a moment later.
  const real = Date.now; let ahead = 0; Date.now = () => real() + ahead; t.after(() => { Date.now = real; });
  const launch = () => { fake.props = { overlay: "launcher" }; new Main().init({}, fakeCx()); fake.props = { view: "panel" }; };
  launch(); m.follow(cx);
  assert.deepEqual(selects(), [], "not while the launcher loads");
  ahead += 400; m.follow(cx);
  assert.deepEqual(selects(), ["chat-view-chat"]);
  shows("chat-view-chat"); m.follow(cx);
  assert.match(textOf(byId(m.render(cx), "chat-switch")), /Chat Terminal/);
  go("tb2"); m.follow(cx);
  assert.equal(selects().at(-1), "main", "another tab was left on its terminals");
  shows("main"); go("tb1"); m.follow(cx);
  assert.equal(selects().at(-1), "chat-view-chat", "back on the first tab: its chat");
  shows("chat-view-chat"); go("tb3"); m.follow(cx);
  assert.equal(selects().at(-1), "main", "no agent there");
  // The switch, and the palette, bring the terminal back.
  go("tb1"); byId(m.render(cx), "chat-to-terminal")._h.on_click(null, cx);
  assert.equal(selects().at(-1), "main");
  assert.deepEqual(log.run.at(-1), ["agent.focus", { terminal: "a1" }]);
  shows("main"); m.follow(cx); launch(); m.follow(cx); ahead += 400; m.follow(cx);
  assert.equal(selects().at(-1), "chat-view-chat");
  assert.equal(log.run.filter(([n]) => n === "tab.new").length, 0);
  assert.equal(plainTitle({ title: "π \u280b \u{f0d20} PARA: Chart areas" }), "PARA: Chart areas");
  assert.equal(plainTitle({ title: "t4n" }), "");
  assert.equal(shortFolder("/home/me/ark/hq"), "~/ark/hq");
});

// An omp session's header gets omp-native's view as a third choice.
const ompTab = async (status, installed = true) => {
  const { default: Main } = await import(`${CHAT}main.js`);
  const { resetNative } = await import(`${CHAT}chatview.js`);
  resetNative();
  fake.readText = async () => (installed ? "{}" : null);
  fake.layout = chatStack("chat-view-chat");
  fake.agents = [agent("a1", status, { tab: "tb1", program: { key: "omp" } })];
  fake.spaces = [space("sp1", { tabs: [{ id: "tb1", name: "tb1", active: true }] })];
  fake.panes = [{ pane: "p1", tab: "tb1", terminal: "a1", status, program: { key: "omp" } }];
  fake.focused = { pane: "p1", terminal: "a1", agent: "a1" };
  fake.props = { view: "panel" };
  const cx = fakeCx(); const m = new Main(); m.init({}, cx);
  m.render(cx); await new Promise((r) => setTimeout(r, 0));
  return { m, cx };
};

test("Flockbook Chat header: an omp session gets Native between Chat and Terminal, which opens omp-native's switch on its pane", async () => {
  const { m, cx } = await ompTab("idle");
  assert.match(textOf(byId(m.render(cx), "chat-switch")), /Chat Native Terminal/);
  byId(m.render(cx), "chat-to-native")._h.on_click(null, cx);
  assert.deepEqual(log.overlays.at(-1), { mod: "omp-native", kind: "dialog", modal: true, width: 360, height: 120, props: { switchTab: "tb1", pane: "p1" } });
  assert.equal(log.run.filter(([n]) => n === "layout.select").at(-1)[1].child, "main", "the terminals are shown, so the native view that replaces them is seen");
  assert.equal(log.notify.length, 0);
});

test("Flockbook Chat header: Native refuses a working or waiting omp with a short reason, and opens nothing", async () => {
  for (const [status, why] of [["working", /working.*wait for the turn/], ["blocked", /waiting for you/]]) {
    reset();
    const { m, cx } = await ompTab(status);
    byId(m.render(cx), "chat-to-native")._h.on_click(null, cx);
    assert.equal(log.overlays.length, 0, status);
    assert.match(log.notify.at(-1).body, why);
    assert.equal(log.run.filter(([n]) => n === "layout.select").length, 0, "the chat stays");
  }
});

test("Flockbook Chat header: no Native choice without omp-native installed, or for another agent", async () => {
  let { m, cx } = await ompTab("idle", false);
  assert.match(textOf(byId(m.render(cx), "chat-switch")), /^Chat Terminal$/);
  const { nativeRefusal } = await import(`${CHAT}chatview.js`);
  assert.match(nativeRefusal({ terminal: "a1", program: { key: "omp" }, status: "idle" }), /not installed/);
  reset();
  ({ m, cx } = await ompTab("idle"));
  fake.agents = [agent("a1", "idle", { tab: "tb1", program: { key: "claude" } })];
  fake.panes = [{ pane: "p1", tab: "tb1", terminal: "a1", status: "idle", program: { key: "claude" } }];
  assert.match(textOf(byId(m.render(cx), "chat-switch")), /^Chat Terminal$/);
  assert.match(nativeRefusal(fake.panes[0]), /only for omp|for omp sessions/);
});

// A split tab: the left omp has its chat paired over it (the terminal folded under), a second omp sits on the right.
const pairedTab = async (status) => {
  const { nativeReady, resetNative } = await import(`${CHAT}chatview.js`);
  resetNative(); fake.readText = async () => "{}"; nativeReady(); await new Promise((r) => setTimeout(r, 0));
  const omp = { key: "omp" };
  fake.layout = chatStack("main");
  fake.spaces = [space("sp1", { tabs: [{ id: "tb1", name: "tb1", active: true }] })];
  fake.panes = [{ pane: "pc", tab: "tb1", mod: "flockbook-chat" }, { pane: "p1", tab: "tb1", terminal: "a1", status, program: omp },
    { pane: "p2", tab: "tb1", terminal: "a2", status: "idle", program: omp }];
  fake.shared["flockbook.chatview.panes"] = { a1: "pc", a2: "other" };
  fake.shared["flockbook.chatview.paired"] = { a1: "111", a2: "222" };
  return fake.panes[1];
};

test("Native from a paired chat in a split tab: the chat closes first and its pairing is forgotten, the other pane's stays", async () => {
  const { openNative } = await import(`${CHAT}chatview.js`);
  const its = await pairedTab("idle");
  assert.equal(openNative(its, { id: "tb1" }), true);
  assert.deepEqual(ran("pane.close"), [{ pane: "pc" }], "only the chat pane closes: no terminal, no other pane");
  assert.deepEqual(fake.shared["flockbook.chatview.panes"], { a2: "other" });
  assert.deepEqual(fake.shared["flockbook.chatview.paired"], { a2: "222" });
  assert.deepEqual(log.overlays.at(-1).props, { switchTab: "tb1", pane: "p1" }, "the switch is for the left terminal's own pane");
  assert.equal(log.overlays.length, 1);
});

test("Native from a paired chat refuses a working omp and leaves the chat, its pairing and the layout alone", async () => {
  const { openNative } = await import(`${CHAT}chatview.js`);
  const its = await pairedTab("working");
  assert.equal(openNative(its, { id: "tb1" }), false);
  assert.match(log.notify.at(-1).body, /working/);
  assert.equal(ran("pane.close").length, 0);
  assert.deepEqual(fake.shared["flockbook.chatview.panes"], { a1: "pc", a2: "other" });
  assert.equal(log.overlays.length, 0);
});

// Two agents side by side, and Herdr's part of pane.split, pane.swap and pane.close.
const splitTab = () => {
  fake.layout = chatStack("main");
  fake.agents = [agent("a1", "idle", { tab: "tb1" }), agent("a2", "idle", { tab: "tb1" })];
  fake.spaces = [space("sp1", { tabs: [{ id: "tb1", name: "tb1", active: true }] })];
  fake.panes = [{ pane: "p1", tab: "tb1", terminal: "a1" }, { pane: "p2", tab: "tb1", terminal: "a2" }];
  fake.focused = { pane: "p1", terminal: "a1", agent: "a1" };
};
const ran = (name) => log.run.filter(([n]) => n === name).map(([, a]) => a);
const key = (Main) => { const cx = fakeCx(); fake.props = { overlay: "launcher" }; new Main().init({}, cx); cx.timers.filter((t) => t.once).forEach((t) => t.f(cx)); };

test("Flockbook Chat in a split tab: the chat takes its agent's pane only, and the key brings the terminal back", async () => {
  const { default: Main } = await import(`${CHAT}main.js`);
  const { PairedPane, chatPane } = await import(`${CHAT}chatview.js`);
  splitTab(); key(Main);
  const { props, ...split } = ran("pane.split")[0];
  assert.deepEqual(split, { direction: "down", pane: "p1", mod: "flockbook-chat" });
  assert.equal(props.agent, "a1"); assert.ok(props.pair, "its own key");
  assert.equal(ran("layout.select").length, 0, "the other pane stays on screen");
  fake.panes.push({ pane: "c1", tab: "tb1", terminal: null, mod: "flockbook-chat" });
  const pair = new PairedPane("a1", props.pair);
  pair.step(false, 0); assert.deepEqual(ran("pane.swap"), [{ pane: "p1", target: "c1" }]);
  pair.step(false, 0); assert.equal(ran("pane.resize").at(-1).direction, "down", "the terminal folds");
  assert.equal(chatPane("a1").pane, "c1");
  fake.focused = { pane: "c1", terminal: null, agent: null }; key(Main);
  assert.deepEqual(ran("pane.close"), [{ pane: "c1" }]);
});

test("Flockbook Chat in a split tab: a terminal that needs you opens under its chat, and folds once answered", async (t) => {
  const { PairedPane } = await import(`${CHAT}chatview.js`);
  const real = Date.now; let ahead = 0; Date.now = () => real() + ahead; t.after(() => { Date.now = real; });
  splitTab(); fake.panes.push({ pane: "c1", tab: "tb1", terminal: null, mod: "flockbook-chat" });
  const pair = new PairedPane("a1", String(Date.now())), directions = () => ran("pane.resize").map((r) => r.direction);
  pair.step(false, 700); pair.step(false, 700);
  pair.step(true, 700); pair.step(true, 300);
  assert.deepEqual(directions(), ["down", "up"], "opened once");
  pair.step(false, 300); pair.step(true, 300); pair.step(false, 300);
  assert.equal(directions().length, 2, "the next question comes at once: it stays open");
  ahead += 900; pair.step(false, 300);
  assert.deepEqual(directions(), ["down", "up", "down"]);
});

test("Flockbook Chat in a layout: on a tab with no agent the key says so, and opens no tab", async () => {
  const { default: Main } = await import(`${CHAT}main.js`);
  splitTab(); fake.agents = []; key(Main);
  assert.deepEqual([log.run, log.notify.length], [[], 1]);
});

test("Flockbook Chat in a split tab: with an omp question on a card, the terminal opens only for the answer", async () => {
  const { default: Main } = await import(`${CHAT}main.js`);
  splitTab(); fake.agents[0].status = "blocked"; fake.props = { view: "chat", agent: "a1", pair: "1" };
  const m = new Main(); m.init({}, fakeCx());
  const say = (e) => { m.view = { cards: { byAgent: new Map([["a1", e]]) } }; return m.needsTerminal("a1"); };
  assert.equal(say({ card: null, at: 0, busy: false }), false, "no word about a card yet");
  const at = Date.now() + 1;
  assert.equal(say({ card: null, at, busy: false }), true, "no card: the question is in the terminal");
  assert.equal(say({ card: { kind: "approval" }, at, busy: false }), true, "read from the screen");
  const card = { kind: "question", question: { agent: "omp" } };
  assert.equal(say({ card, at, busy: false }), false);
  m.answering = true; assert.equal(say({ card, at, busy: false }), true);
  fake.agents[0].status = "working"; assert.equal(say({ card, at, busy: false }), false);
});

test("Flockbook Chat in a split tab: after a restart each chat keeps its own agent", async () => {
  const { PairedPane, chatPane, KEY_PAIRED, KEY_PAIRS } = await import(`${CHAT}chatview.js`);
  splitTab(); const all = [...fake.panes, { pane: "c1", tab: "tb1", mod: "flockbook-chat" }, { pane: "c2", tab: "tb1", mod: "flockbook-chat" }];
  fake.shared[KEY_PAIRS] = { a1: "c1", a2: "c2" }; fake.shared[KEY_PAIRED] = { a1: "k1", a2: "k2" };
  fake.panes = [];   // Herdr fills this after the chats are made
  const two = new PairedPane("a2", "k2"), one = new PairedPane("a1", "k1");
  two.step(false, 0); one.step(false, 0);
  fake.panes = all.filter((p) => p.pane !== "c2");   // another machine's come a few at a time
  two.step(false, 0); one.step(false, 0);
  fake.panes = all; two.step(false, 0); one.step(false, 0);
  assert.deepEqual([chatPane("a1").pane, chatPane("a2").pane], ["c1", "c2"]);
  assert.equal(ran("pane.swap").length, 0);
  assert.ok(two.placed && one.placed);
  // Closed with its ×, then opened again: a new key, a new pane.
  fake.panes = [...all.filter((p) => p.pane !== "c1"), { pane: "c3", tab: "tb1", mod: "flockbook-chat" }];
  new PairedPane("a1", String(Date.now())).step(false, 0);
  assert.deepEqual([chatPane("a1").pane, chatPane("a2").pane], ["c3", "c2"]);
});

test("Flockbook Chat in a split tab: a chat from before, with the shared values lost, moves no pane", async () => {
  const { PairedPane } = await import(`${CHAT}chatview.js`);
  splitTab(); fake.panes.push({ pane: "c1", tab: "tb1", mod: "flockbook-chat" }, { pane: "c2", tab: "tb1", mod: "flockbook-chat" });
  const pair = new PairedPane("a1", String(Date.now() - 3_600_000));
  pair.step(false, 500); pair.step(true, 500);
  assert.equal(log.run.length, 0);
  assert.ok(pair.placed, "it still reads its agent");
});

test("Flockbook Chat: the tab reads its own agent (not the shown tab's), with no top bar", async () => {
  const jl = (...l) => ({ code: 0, stdout: l.map((x) => JSON.stringify(x)).join("\n") + "\n", stderr: "" });
  fake.exec = (_c, args) => args[0] === "feed"
    ? jl({ type: "header", protocol: 1, sidecar: "0.1.0", cmd: "feed" }, { type: "log", path: "/l.jsonl", agent: "claude", cursor: "c1" },
      { type: "splice", at: 0, count: 0 }, { type: "row", id: "u1", k: "user", text: "Fix the login bug" }, { type: "row", id: "a1r", k: "assistant", text: "Looking at it." }, { type: "end", ok: true })
    : jl({ type: "header", protocol: 1, sidecar: "0.1.0", cmd: args[0] }, { type: "end", ok: true });
  const { default: Main } = await import(`${CHAT}main.js`);
  fake.spaces = [space("sp1", { tabs: [{ id: "tb-a1", active: false, name: "api" }, { id: "t9", active: true, name: "Chat · api" }] })];
  fake.panes = [{ id: "p9", tab: "t9", mod: "flockbook-chat" }];
  fake.agents = [agent("a1", "working"), agent("a2", "working", { tab: "t9" })];
  fake.props = { view: "chat", agent: "a1" };
  const cx = fakeCx();
  const m = new Main(); m.init({}, cx); await cx.settle();
  const feeds = log.exec.filter(([, a]) => a[0] === "feed");
  assert.ok(feeds.length >= 1);
  assert.deepEqual(feeds[0][1].slice(0, 3), ["feed", "--terminal", "a1"]);
  assert.equal(log.run.filter(([n]) => n === "layout.select").length, 0, "no top bar");
});

test("Flockbook Chat: with no agent, the tab lists the agents; a click shows that one", async () => {
  fake.exec = () => ({ code: 0, stdout: "", stderr: "" });
  const { default: Main } = await import(`${CHAT}main.js`);
  fake.spaces = [space("sp1", { tabs: [{ id: "t9", active: true, name: "Chat" }] })];
  fake.panes = [{ id: "p9", tab: "t9", mod: "flockbook-chat" }];
  fake.agents = [agent("a1", "working", { tab_name: "api" }), agent("a2", "blocked", { tab_name: "web" })];
  fake.props = { view: "chat" };
  const cx = fakeCx();
  const m = new Main(); m.init({}, cx); await cx.settle();
  const el = m.render(cx);
  assert.match(textOf(el), /Pick an agent to read.*api.*web/s);
  byId(el, "pick-a2")._h.on_click({}, cx);
  assert.equal(m.view.address, "a2");
});
