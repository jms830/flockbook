// omp's answer to a `/btw <question>` sent from the reply box. omp shows it as an overlay in its terminal and saves it in
// the session's btw-history, not in the log, so the chat asks the helper's `btw` (read only) from its own tick and shows
// the answer under the list, in the reading column, until the next message is sent.
import { div } from "gpui-kit";
import { v_flex } from "gpui-base";
import * as sidecar from "./sidecar.js";
import { fill } from "./ui.js";

export const BTW_MS = 2000;       // how often the answer is looked for
export const BTW_GIVE_UP_MS = 120000;

// The question of "/btw <question>", or null (a bare /btw opens a screen and is never sent).
export const btwQuestion = (text) => /^\/btw\s+([\s\S]*\S)/.exec(String(text ?? "").trim())?.[1] ?? null;

export class Btw {
  constructor() { this.items = new Map(); this.busy = false; }

  // A message went out from the box to `address`: a /btw to omp starts a wait for its answer; any other message
  // takes the old answer away. `since`: when the send began (the answer is not older).
  sent(address, text, agent, since = Date.now()) {
    const question = agent === "omp" ? btwQuestion(text) : null;
    if (question) this.items.set(address, { question, since: since - 1000, at: Date.now(), askedAt: 0, state: "waiting", text: "" });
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
      const r = await sidecar.btw(address, e.question, e.since);
      const l = r.error ? null : r.lines.find((x) => x.type === "btw");
      if (!l?.found || l.status === "running" || this.items.get(address) !== e) return;
      e.state = "done"; e.text = l.answer || l.error || `omp ended the question (${l.status}).`;
      cx.notify?.();
    } finally { this.busy = false; }
  }
}

export function btwView(e, t) {
  return v_flex().id("btw").w_full().gap(4).px(14).py(10).rounded(14).bg(fill(t, 1))
    .child(div().text_size(11.5).text_color(t.dim).child(`/btw ${e.question}`))
    .child(div().id("btw-answer").max_h(200).overflow_y_scrollbar().text_size(14).text_color(e.state === "done" ? t.foreground : t.muted)
      .child(e.state === "waiting" ? "Waiting for omp's answer…" : e.text));
}
