//! `btw`: the answer omp saved for a `/btw <question>`. omp keeps each side question in `btw-history/entry-<id>.json`
//! beside the session log (the log's path without `.jsonl`); the log itself only counts the tokens. `read` only reads.
//! `close` presses Escape on the person's click, only while that question's overlay is on omp's screen.

use crate::cards::{self, Done};
use herdr_core::{keygate, Pane, PaneScreen};
use serde_json::{json, Value};
use std::path::Path;

/// The newest entry of this session that asked `question` (compared trimmed) with a `createdAt` greater than
/// `after` (omp's own clock, as an earlier call gave it: 0 for any). A line `btw`: `found` false while there is none;
/// else `created`, `status` (omp's: running, complete, error, ...) and `answer`, or `error` text.
pub fn read(log: &Path, question: &str, after: u64) -> Value {
    let dir = log.with_extension("").join("btw-history");
    let question = question.trim();
    let newest = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("entry-") && e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| serde_json::from_slice::<Value>(&std::fs::read(e.path()).ok()?).ok())
        .filter(|v| v["question"].as_str().is_some_and(|q| q.trim() == question) && v["createdAt"].as_u64().is_some_and(|t| t > after))
        .max_by_key(|v| v["createdAt"].as_u64().unwrap_or(0));
    match newest {
        Some(v) => json!({"type": "btw", "found": true, "created": v["createdAt"], "status": v["status"], "answer": v["answer"].as_str().unwrap_or(""), "error": v["error"]}),
        None => json!({"type": "btw", "found": false}),
    }
}

/// Whether the overlay of `/btw <question>` is on `screen`: a box title line "╭─ /btw <question> ───…". A title that
/// omp cut short ends in "…" and must be the start of the question.
pub fn overlay_open(screen: &str, question: &str) -> bool {
    let question = question.trim();
    screen.lines().any(|l| {
        let Some(t) = l.trim().strip_prefix('╭').map(|t| t.trim_matches(|c: char| c == '─' || c == '╮' || c.is_whitespace())) else { return false };
        t.strip_prefix("/btw ").is_some_and(|t| t == question || (t.ends_with('…') && question.starts_with(t.trim_end_matches('…'))))
    })
}

/// One Escape, only to omp, only to the agent the chat showed (`expect_*`, as `send`), and only while the overlay of
/// this question is on screen (read again right before the key). Otherwise nothing goes out: `not-open` says it
/// is closed already.
pub fn close<S: PaneScreen + ?Sized>(pane: &Pane, screen: &S, log: Option<&Path>, question: &str, expect_kind: Option<&str>, expect_path: Option<&str>) -> Done {
    let Some(agent) = &pane.agent else { return cards::agent_changed() };
    if expect_kind.is_some_and(|k| k != agent.kind) || expect_path.is_some_and(|p| Some(p.into()) != log.map(|l| l.to_string_lossy())) {
        return cards::agent_changed();
    }
    if agent.kind != "omp" {
        return Done::new("unsupported", Some("Only omp has a /btw overlay."));
    }
    let gate = cards::gate(pane);
    let open = |s: &str| overlay_open(s, question);
    if !keygate::passes(screen, Some(&gate), &pane.id, Some(&open), None) {
        return if keygate::passes(screen, Some(&gate), &pane.id, None, None) { Done::new("not-open", Some("The /btw answer is already closed in the terminal.")) } else { cards::refused(pane) };
    }
    match screen.send_named_keys(&["Escape".to_string()], &pane.id) {
        Ok(()) => Done::new("sent", None),
        Err(herdr_core::HerdrError::Timeout(_)) => Done::new("unconfirmed", Some("no answer in time; the key may still arrive")),
        Err(_) => Done::new("failed", Some("herdr-core did not take the key")),
    }
}
