// Flockbook Chat, on its own: an agent's conversation read as a chat (Markdown, code, tables, pictures, tool
// calls folded), with a reply box and the agent's approval cards. The other files are copies from the Flockbook mod
// (scripts/mod-packages.mjs); change them there.
// Two ways to show it:
//  - A layout with the "chat-view" stack (chatview.js): props.view "panel" is the chat in the place of the tab's
//    terminals, for the shown tab's agent, with a Chat | Terminal switch in its header. The palette's "Flockbook: Chat"
//    (mod.open, also from a key or a button of the layout) switches the shown tab. A mod's own command would not do:
//    Herdr gives those to a copy on screen only, and the chat is not while the terminals are. In a split tab the chat
//    takes only its agent's pane (chatview.js PairedPane).
//  - Any other layout: a tab beside the agent's terminal. The palette's "Flockbook: Chat" (mod.open) opens this mod as
//    a tiny popup; that copy opens a chat tab for the agent of the tab you are on (that agent's chat tab when there is
//    one; with no agent there, a tab to pick one) and closes itself. The tab is this mod again with props.view "chat".
import { View, div, svg, image } from "gpui-kit";
import { h_flex, v_flex } from "gpui-base";
import { notify, props, closeOverlay, run, spaces, panes, agents, focused, home, theme, setShared } from "herdr";
import { ChatView } from "./chat.js";
import { MenuView } from "./menu.js";
import { ViewerView } from "./viewer.js";
import { agentName, currentAgent, KEY_AGENT, tabAgents } from "./state.js";
import { chatPane, chatPaneAgent, chatShown, chatStack, chooseChatView, closeChatPane, isSplit, nativeReady, openChatPane, openNative, PairedPane, prefersChat, rememberView, showChatView } from "./chatview.js";
import { fill, statusMark } from "./ui.js";
import { loadConfig } from "./config.js";

const NAME = "flockbook-chat";
const FOLLOW_MS = 100;   // how soon the stack shows the view of a tab you went to
const SETTLE_MS = 300;   // how long after a launcher's choice the panel shows it (openChat)
const ROOM_MS = 700;     // for the terminal to open and its agent to draw in it, before an answer's keys
const CARD_WAIT_MS = 4000;   // no word about a card after this long: the terminal opens
// omp's questions are read from its log; other cards are read from the screen, which a folded terminal has no room for.
const fromLog = (card) => card?.kind === "question" && card.question?.agent === "omp";
const activeSpace = () => spaces().find((s) => s.active) ?? null;
const activeTab = () => activeSpace()?.tabs?.find((t) => t.active) ?? null;
const chatTabs = (space) => (space?.tabs ?? []).filter((t) => panes().some((p) => p.tab === t.id && p.mod === NAME));
export const tabName = (a) => (a ? `Chat · ${agentName(a)}` : "Chat");
const hasAgent = (tab) => Boolean(tab && tabAgents(tab.id).length);

// A program's own title without its status marks: "π ⠙ <icon> PARA: Chart areas" is "PARA: Chart areas".
export function plainTitle(p) {
  const s = String(p?.title ?? "");
  if (!s || s === p.terminal || /^t[0-9a-z]+$/.test(s)) return "";
  return s.replace(/^π\s+\S\s+/u, "").replace(/\p{Co}/gu, "").trim();
}
// A folder as a person reads it, also one on another machine.
export const shortFolder = (cwd) => (!cwd ? "" : cwd === home() ? "~" : cwd.replace(/^\/(?:home|Users)\/[^/]+(?=\/|$)/, "~"));

// The agent of the tab you are on: the focused one, else its first.
export function agentHere() {
  const tab = activeTab();
  if (!tab) return null;
  const list = agents().filter((a) => a.tab === tab.id);
  const f = focused();
  return list.find((a) => f && (a.address === f.agent || a.address === f.terminal)) ?? list[0] ?? null;
}

// Opens the chat of the agent here: its chat tab when the space has one by that name, else a new one. On a chat
// tab already, or with no agent here and a chat tab to pick in, that tab.
export function openChat() {
  const space = activeSpace(), here = activeTab();
  // Only remembered here. Loading this launcher makes Herdr drop the other copies' waiting calls, and the panel does not run
  // until it was on screen once: the launcher shows the view a moment later (init), or the panel when it runs (follow).
  if (chatStack() && isSplit(here)) {
    const f = focused();
    const agent = chatPaneAgent(f?.pane) ?? agentHere()?.address;
    if (agent) return () => (chatPane(agent) ? closeChatPane(agent) : openChatPane(agent));
  }
  if (chatStack() && hasAgent(here)) { rememberView(here, !prefersChat(here)); return () => showChatView(prefersChat(activeTab())); }
  if (chatStack()) { notify({ title: "No agent in this tab yet", body: "Start one, then switch to its chat.", level: "info", timeout: 4000 }); return; }
  if (here && chatTabs(space).some((t) => t.id === here.id)) return;
  const a = agentHere();
  const name = tabName(a);
  const tab = chatTabs(space).find((t) => t.name === name);
  if (tab) { run("tab.select", { id: tab.id }); return; }
  run("tab.new", { ...(space ? { space: space.id } : {}), name, mod: NAME, props: { view: "chat", ...(a ? { agent: a.address } : {}) }, focus: true });
}

// Whether this mod's tab is the one shown.
const onScreen = () => {
  const tab = activeTab();
  return Boolean(tab && panes().some((p) => p.tab === tab.id && p.mod === NAME));
};

export default class FlockbookChat extends View {
  init(_props, cx) {
    const p = props() ?? {};
    // The chat's own popups: a row's menu (Copy message, Open picture) and the picture viewer.
    if (p.view === "menu") { this.view = new MenuView(cx); return; }
    if (p.view === "viewer") { this.view = new ViewerView(cx); return; }
    if (p.view === "chat") {
      cx?.spawn?.(async (cx) => { await loadConfig(); cx.notify?.(); });
      const view = (cx) => { this.view = new ChatView(cx, { onScreen }); };
      if (!p.pair) { view(cx); return; }
      // Reads only once it is in its place: a launcher that opened it closes meanwhile, and Herdr drops a read then.
      this.pair = new PairedPane(p.agent, p.pair);
      cx?.timer?.every?.(FOLLOW_MS, (cx) => {
        this.pair.step(this.needsTerminal(p.agent), this.height ?? 0);
        if (this.view || !this.pair.placed) return;
        view(cx); this.view.takeKeys(); cx.notify();
        this.view.cards.room = async (cx, card) => {
          if (!fromLog(card)) return null;
          this.answering = true;
          await new Promise((done) => { cx.timer.after(ROOM_MS, done); });
          return () => { this.answering = false; };
        };
      });
      return;
    }
    if (p.view === "panel") {
      cx?.spawn?.(async (cx) => { await loadConfig(); cx.notify?.(); });
      this.panel = true;
      this.view = new ChatView(cx, { onScreen: chatShown });
      cx?.timer?.every?.(FOLLOW_MS, (cx) => this.follow(cx));
      return;
    }
    this.view = null;
    // The launcher: only when Herdr opened it as an overlay (not when `herdr-app check` builds it once).
    if (p.overlay != null) {
      const show = openChat();
      if (show && cx?.timer) {
        cx.timer.after(SETTLE_MS, () => { show(); closeOverlay(p.overlay); });
        return;
      }
      closeOverlay(p.overlay);
    }
  }

  // The stack is one for all tabs: a tab you go to gets the view it was left in, and one with no agent its terminals.
  follow(cx) {
    const tab = activeTab();
    // Split while it showed the chat: the chat moves to its agent's pane, and the new pane is seen.
    if (prefersChat(tab) && isSplit(tab)) { const a = agentHere(); rememberView(tab, false); if (a) openChatPane(a.address); }
    const chat = hasAgent(tab) && prefersChat(tab);
    // The same tab, now with the other view: a launcher chose it. Another tab: at once.
    if (tab && tab.id === this.tab && chat !== this.chat) {
      this.chose ??= Date.now();
      if (Date.now() - this.chose < SETTLE_MS) return;
    }
    this.chose = null; this.tab = tab?.id; this.chat = chat;
    showChatView(chat);
    const on = chat ? tab.id : null;
    if (on === this.on) return;
    this.on = on;
    // The keys go to what is on screen, not to the terminal behind it.
    if (chat) cx.timer.after(FOLLOW_MS, () => { if (this.on === on) this.view.takeKeys(); });
    cx.notify();
  }

  // Whether the terminal opens under the chat: its agent waits, and no card here can answer it folded. A card from the
  // log needs the terminal only while its answer is typed there.
  needsTerminal(agent) {
    if (agents().find((a) => a.address === agent)?.status !== "blocked") { this.blockedAt = null; return false; }
    this.blockedAt ??= Date.now();
    const e = this.view?.cards.byAgent.get(agent);
    if (fromLog(e?.card)) return Boolean(this.answering);
    return Boolean(e && !e.busy && e.at >= this.blockedAt) || Date.now() - this.blockedAt > CARD_WAIT_MS;
  }

  toTerminal() {
    const a = currentAgent();
    setShared(KEY_AGENT, null);
    chooseChatView(activeTab(), false);
    if (a) run("agent.focus", { terminal: a.address });
  }

  // The omp terminal this chat reads, when it has one pane of its own (a split tab folds it under the chat).
  toNative() {
    const a = currentAgent();
    const p = a && panes().find((x) => x.terminal === a.address);
    if (p && openNative(p, activeTab())) setShared(KEY_AGENT, null);
  }

  header(t, cx) {
    const a = currentAgent(), p = a && panes().find((x) => x.terminal === a.address), pic = (p ?? a)?.program;
    const name = p?.name || plainTitle(p) || agentName(a);
    const where = [shortFolder(p?.cwd), p?.branch].filter(Boolean).join(" · ");
    // omp's own view is the third choice, for an omp session when omp-native is installed.
    const native = pic?.key === "omp" && nativeReady(() => cx?.notify?.());
    const choice = (id, label, go) => h_flex().id(id).h(18).px(8).items_center().rounded(5).text_color(t.muted).cursor_pointer()
      .hover((s) => s.text_color(t.foreground)).on_click(go).child(label);
    return h_flex().id("chat-head").flex_none().w_full().h(32).px(14).gap(8).items_center().text_size(12.5).bg(t.background)
      .when(Boolean(pic?.icon), (el) => el.child(pic.tint ? svg(pic.icon).size(14).flex_none().text_color(t.foreground) : image(pic.icon).w(14).h(14).flex_none()))
      .child(div().flex_none().max_w(420).truncate().font_medium().text_color(t.foreground).child(name))
      .child(div().flex_1().min_w(0).truncate().text_color(t.dim).child(where))
      .when(Boolean(a?.status) && a.status !== "idle", (el) => el.child(statusMark(a.status, t, 13)))
      .child(h_flex().id("chat-switch").flex_none().h(22).p(2).gap(2).items_center().rounded(7).bg(fill(t, 1)).text_size(11.5)
        .child(h_flex().h(18).px(8).items_center().rounded(5).bg(fill(t, 3)).font_medium().text_color(t.foreground).child("Chat"))
        .when(native, (el) => el.child(choice("chat-to-native", "Native", () => this.toNative())))
        .child(choice("chat-to-terminal", "Terminal", () => this.toTerminal())));
  }

  async close(cx) { await this.view?.close?.(cx); }

  render(cx) {
    if (!this.view) return this.pair ? div().size_full().bg(theme().background) : div();
    if (this.pair) return div().size_full().on_size_change((s) => { this.height = s?.height ?? 0; }).child(this.view.render(cx));
    if (!this.panel) return this.view.render(cx);
    const t = theme();
    return v_flex().size_full().bg(t.background).child(this.header(t, cx)).child(div().flex_1().min_h(0).w_full().child(this.view.render(cx)));
  }
}
