// The chat and the tab's own terminals in one place: a layout holds both in a stack, and a tab shows one of them.
//   { "id": "chat-view", "type": "stack", "active": "main", "children": [
//     { "id": "chat-view-chat", "type": "block", "content": { "mod": "flockbook-chat", "props": { "view": "panel" } } },
//     { "id": "main", ... the layout's { "tab": "active" } block, with the id its layout options name } ] }
// The agent stays in its terminal either way: only what is drawn changes. Herdr has one stack for all tabs, so the
// panel (packages/flockbook-chat) selects the shown tab's own choice each time the tab changes.
import { layout, panes, run, shared, setShared } from "herdr";

export const STACK = "chat-view", CHAT = "chat-view-chat";
// The ids of the tabs shown as a chat, oldest first. Any other tab shows its terminals.
export const KEY_CHATS = "flockbook.chatview.tabs";
const KEPT = 200;

const find = (node, id) => {
  if (!node || typeof node !== "object") return null;
  if (node.id === id) return node;
  for (const c of node.children ?? []) { const hit = find(c, id); if (hit) return hit; }
  return null;
};
export const chatStack = () => find(layout(), STACK);
export const chatShown = () => chatStack()?.active === CHAT;
export const prefersChat = (tab) => Boolean(tab && (shared(KEY_CHATS) ?? []).includes(tab.id));

export function showChatView(chat) {
  const stack = chatStack();
  const child = chat ? CHAT : stack?.children?.find((c) => c.id !== CHAT)?.id;
  if (child && stack.active !== child) run("layout.select", { stack: STACK, child });
}

export function rememberView(tab, chat) {
  if (!tab || !chatStack()) return;
  const rest = (shared(KEY_CHATS) ?? []).filter((id) => id !== tab.id);
  setShared(KEY_CHATS, chat ? [...rest, tab.id].slice(-KEPT) : rest);
}

export function chooseChatView(tab, chat) {
  rememberView(tab, chat);
  if (tab) showChatView(chat);
}

// A split tab shows the chat in one pane instead: a pane of its own in the place of the agent's terminal, which stays
// under it folded to a sliver. The terminal keeps its pane, so Herdr still lists its agent, alerts you and recovers it
// (terminal.park would end all three). Folding is by height only: the terminal's lines keep their width.
const MOD = "flockbook-chat";
// Terminal address → the id of its chat pane.
export const KEY_PAIRS = "flockbook.chatview.panes";
// Terminal address → the `pair` prop of that chat pane: Herdr keeps a pane's props, so a chat knows it was paired before.
export const KEY_PAIRED = "flockbook.chatview.paired";
const OPEN_SHARE = 0.55;   // of the chat's height, for a terminal that needs you
const FRESH_MS = 30_000;   // a chat this new still has to be put in its place
const CALM_MS = 800;       // answered this long before the terminal folds again
const FAR = 10_000;        // px: Herdr stops the border at the pane's smallest height

export const isSplit = (tab) => Boolean(tab) && panes().filter((p) => p.tab === tab.id).length > 1;
const pairs = () => shared(KEY_PAIRS) ?? {};
const paneOf = (terminal) => panes().find((p) => p.terminal === terminal) ?? null;
export function chatPane(terminal) {
  const id = pairs()[terminal];
  return id ? panes().find((p) => p.pane === id && p.mod === MOD) ?? null : null;
}
export const chatPaneAgent = (pane) => Object.keys(pairs()).find((t) => pairs()[t] === pane) ?? null;

export function openChatPane(terminal) {
  const its = paneOf(terminal);
  if (its && !chatPane(terminal)) run("pane.split", { direction: "down", pane: its.pane, mod: MOD, props: { view: "chat", agent: terminal, pair: String(Date.now()) } });
}
export function closeChatPane(terminal) {
  const chat = chatPane(terminal);
  if (!chat) return;
  run("pane.focus", { terminal });
  run("pane.close", { pane: chat.pane });
}

// Run by the chat pane itself, a step at a time: Herdr answers each command with the next panes().
export class PairedPane {
  constructor(terminal, key) {
    this.terminal = terminal; this.key = key;
    // Opened a while ago, by the time in its key: not a new chat either, also when Herdr lost what mods share. It then
    // shows its agent where it is, and moves no pane.
    this.state = (shared(KEY_PAIRED) ?? {})[terminal] === key || !(Date.now() - Number(key) < FRESH_MS) ? "back" : "new";
  }

  get placed() { return this.state !== "new" && this.state !== "swapped"; }

  step(blocked, height) {
    const its = paneOf(this.terminal);
    // Herdr started again: its panes come a few at a time (another machine's), so wait for this chat's own.
    if (this.state === "back") { if (its && chatPane(this.terminal)) this.fold(chatPane(this.terminal)); return; }
    if (this.state === "new") {
      const taken = Object.values(pairs());
      const me = its && panes().find((p) => p.mod === MOD && p.tab === its.tab && !taken.includes(p.pane));
      if (!me) return;
      const live = Object.entries(pairs()).filter(([, id]) => panes().some((p) => p.pane === id));
      setShared(KEY_PAIRS, { ...Object.fromEntries(live), [this.terminal]: me.pane });
      setShared(KEY_PAIRED, { ...Object.fromEntries(live.map(([t]) => [t, (shared(KEY_PAIRED) ?? {})[t]])), [this.terminal]: this.key });
      run("pane.swap", { pane: its.pane, target: me.pane });
      this.state = "swapped";
      return;
    }
    const me = chatPane(this.terminal);
    if (!me || !its || me.tab !== its.tab) return;
    if (this.state === "swapped") { this.fold(me); return; }
    // A question or an approval is on the terminal's screen, which a sliver has no room for.
    if (blocked) {
      this.calm = null;
      if (this.state === "folded" && height > 0) { run("pane.resize", { pane: me.pane, direction: "up", px: Math.round(height * OPEN_SHARE) }); this.state = "open"; }
    } else if (this.state === "open") {
      this.calm ??= Date.now();
      if (Date.now() - this.calm >= CALM_MS) this.fold(me);
    }
  }

  fold(me) { run("pane.resize", { pane: me.pane, direction: "down", px: FAR }); this.state = "folded"; this.calm = null; }
}
