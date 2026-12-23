// omp's answer to a `/btw <question>` sent from the reply box. omp shows it as an overlay in its terminal and saves it in
// the session's btw-history, not in the log, so the chat asks the helper's `btw` (read only) from its own tick and shows
// the answer under the list, in the reading column, until the next message is sent. Only omp's own `created` stamps
// are compared (the app's clock may be another machine's): before the send the newest answer to the question is
// noted, and the answer shown is one created after it.
import { div } from "gpui-kit";
import { v_flex } from "gpui-base";
import * as sidecar from "./sidecar.js";
import { button, fill } from "./ui.js";

export const BTW_MS = 2000;       // how often the answer is looked for
export const BTW_GIVE_UP_MS = 120000;

// The question of "/btw <question>", or null (a bare /btw opens a screen and is never sent).
export const btwQuestion = (text) => /^\/btw\s+([\s\S]*\S)/.exec(String(text ?? "").trim())?.[1] ?? null;

const lineOf = (r) => (r.error ? null : r.lines.find((x) => x.type === "btw") ?? null);

export class Btw {
  constructor() { this.items = new Map(); this.busy = false; }

  // Before a /btw to omp goes out: omp's `created` of the newest answer to this question (0: none), or null when it
  // cannot be known (not omp, not a /btw, a helper without `btw`): then nothing is shown for it.
  async before(address, text, agent) {
    const question = agent === "omp" ? btwQuestion(text) : null;
    if (!question || !(await sidecar.hasCommand("btw"))) return null;
    const l = lineOf(await sidecar.btw(address, question, 0));
    return l ? (l.found ? l.created : 0) : null;
  }

  // A message went out from the box to `address`: a /btw to omp (with its `after` from `before`) starts a wait for
  // its answer; any other message takes the old answer away.
  sent(address, text, agent, after = null) {
    const question = agent === "omp" ? btwQuestion(text) : null;
    if (question && after != null) this.items.set(address, { question, after, at: Date.now(), askedAt: 0, state: "waiting", text: "", note: null });
    else this.items.delete(address);
  }
  of(address) { return this.items.get(address) ?? null; }

  async poll(cx, address, now = Date.now()) {
    const e = this.items.get(address);
    if (!e || e.state !== "waiting" || this.busy || now - e.askedAt < BTW_MS) return;
    e.askedAt = now;
    if (now - e.at > BTW_GIVE_UP_MS) { e.state = "gone"; e.text = "omp saved no answer for this question. Look in its terminal."; return cx.notify?.(); }
    this.busy = true;
    try {
      if (!(await sidecar.hasCommand("btw"))) { this.items.delete(address); return; }
      const l = lineOf(await sidecar.btw(address, e.question, e.after));
      if (!l?.found || l.status === "running" || this.items.get(address) !== e) return;
      e.state = "done"; e.text = l.answer || l.error || `omp ended the question (${l.status}).`;
      cx.notify?.();
    } finally { this.busy = false; }
  }

  // "Close in terminal", on the click only: the helper presses Escape if this question's overlay is on omp's screen now.
  async close(cx, address, seen) {
    const e = this.items.get(address);
    if (!e || e.closing) return;
    e.closing = true; e.note = null; cx.notify?.();
    try {
      const r = await sidecar.btwClose(address, e.question, seen);
      const done = r.error ? null : r.lines.find((x) => x.type === "done");
      e.note = r.error ? r.error.message : done?.result === "sent" ? "Closed in the terminal." : done?.result === "not-open" ? "Already closed in the terminal." : done?.message || "Not closed. Close it in the terminal.";
      if (done?.result === "sent" || done?.result === "not-open") e.shut = true;
    } finally { e.closing = false; cx.notify?.(); }
  }
}

export function btwView(e, t, onClose) {
  return v_flex().id("btw").w_full().gap(4).px(14).py(10).rounded(14).bg(fill(t, 1))
    .child(div().text_size(11.5).text_color(t.dim).child(`/btw ${e.question}`))
    .child(div().id("btw-answer").max_h(200).overflow_y_scrollbar().text_size(14).text_color(e.state === "done" ? t.foreground : t.muted)
      .child(e.state === "waiting" ? "Waiting for omp's answer…" : e.text))
    .when(e.state === "done" && !e.shut, (el) => el.child(div().flex().flex_row().pt(4)
      .child(button(t, "btw-close", e.closing ? "Closing…" : "Close in terminal", onClose, { small: true, off: Boolean(e.closing) }))))
    .when(Boolean(e.note), (el) => el.child(div().text_size(11.5).text_color(t.muted).child(e.note)));
}
