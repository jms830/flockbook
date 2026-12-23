//! `btw`: the saved answer of omp's side question (read from the session's `btw-history`), and the one Escape that
//! closes its overlay on the person's click.
#![cfg(unix)]

mod common;
use common::{terminal, FakeHc};
use herdr_core::hc::{HcClient, HcSession};
use modfeedkit::{btw, locate};
use serde_json::json;
use std::path::Path;
use herdr_core::PaneScreen;

fn entry(dir: &Path, id: &str, v: serde_json::Value) {
    let d = dir.join("s").join("btw-history");
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join(format!("entry-{id}.json")), v.to_string()).unwrap();
}

#[test]
fn the_newest_answer_to_this_question_after_a_baseline_from_omps_own_data() {
    let t = tempfile::tempdir().unwrap();
    let log = t.path().join("s.jsonl");
    // Nothing saved yet (not even a folder).
    assert_eq!(btw::read(&log, "what is 2+2", 0)["found"], false);
    entry(t.path(), "a", json!({"question": "what is 2+2", "answer": "old", "status": "complete", "createdAt": 100, "updatedAt": 9000}));
    entry(t.path(), "c", json!({"question": "other", "answer": "no", "status": "complete", "createdAt": 2000, "updatedAt": 2100}));
    // The baseline: the newest earlier entry for the question (updatedAt does not count: a follow-up touches it).
    let base = btw::read(&log, " what is 2+2 ", 0);
    assert_eq!((base["created"].as_u64(), base["answer"].as_str()), (Some(100), Some("old")), "{base}");
    // The same question again: the old answer is not the new one until omp saved a newer entry.
    assert_eq!(btw::read(&log, "what is 2+2", 100)["found"], false, "the earlier answer must not show for the new question");
    entry(t.path(), "d", json!({"question": "what is 2+2", "answer": "", "status": "running", "createdAt": 3000, "updatedAt": 3000}));
    let got = btw::read(&log, "what is 2+2", 100);
    assert_eq!((got["found"].as_bool(), got["status"].as_str(), got["created"].as_u64()), (Some(true), Some("running"), Some(3000)), "{got}");
    entry(t.path(), "d", json!({"question": "what is 2+2", "answer": "4", "status": "complete", "createdAt": 3000, "updatedAt": 3100}));
    let got = btw::read(&log, "what is 2+2", 100);
    assert_eq!((got["answer"].as_str(), got["status"].as_str()), (Some("4"), Some("complete")), "{got}");
}

#[test]
fn a_failed_question_says_why() {
    let t = tempfile::tempdir().unwrap();
    entry(t.path(), "e", json!({"question": "q", "answer": "", "status": "error", "error": "no key", "createdAt": 10, "updatedAt": 11}));
    let got = btw::read(&t.path().join("s.jsonl"), "q", 0);
    assert_eq!((got["status"].as_str(), got["error"].as_str()), (Some("error"), Some("no key")));
}

// The screen of omp 19.8.12 with /btw's answer open (captured from a scratch terminal, width cut to 80).
const OPEN: &str = "\
 hello
 hello. What are we working on?
╭─ /btw what is 4+4 ─────────────────────────────────────────────────────────╮
│                                                                            │
│ 4 + 4 = 8.                                                                 │
│                                                                            │
│ c to copy · f to follow up · \u{f12b7} to close                                  │
╰────────────────────────────────────────────────────────────────────────────╯
────────────────────────────────────────────────────────────────────────────────
❯
────────────────────────────────────────────────────────────────────────────────
";

#[test]
fn the_overlay_is_found_by_its_question() {
    assert!(btw::overlay_open(OPEN, "what is 4+4"));
    assert!(btw::overlay_open(OPEN, "  what is 4+4 "));
    assert!(!btw::overlay_open(OPEN, "what is 4+5"), "another question's overlay");
    assert!(!btw::overlay_open(OPEN, "what is 4"), "a part of the title is not the question");
    assert!(!btw::overlay_open(&OPEN.replace("/btw what is 4+4", "a table"), "what is 4+4"));
    assert!(!btw::overlay_open(" /btw what is 4+4 in a message\n", "what is 4+4"));
    // A title omp cut short.
    assert!(btw::overlay_open("╭─ /btw what is 4+… ───╮\n", "what is 4+4"));
    assert!(!btw::overlay_open("╭─ /btw what is 5+… ───╮\n", "what is 4+4"));
    assert!(!btw::overlay_open("❯\n", "what is 4+4"));
}

fn close(fake: &FakeHc, seen: &str, now: &str, screen: &str, question: &str, kind: Option<&str>) -> String {
    let hc = HcClient::new(HcSession::new(&fake.path), 10, 60);
    let omp = |s: &str| vec![terminal("t1", &[s], Some(4242), Some("idle"), None)];
    fake.set_terminals(omp(seen));
    let pane = locate::pane(&hc.snapshot().unwrap(), "t1").unwrap().clone();
    fake.set_terminals(omp(now));
    fake.set_screen("t1", screen);
    btw::close(&pane, &hc, Some(Path::new("/l/a.jsonl")), question, kind, Some("/l/a.jsonl")).result
}

#[test]
fn close_presses_escape_only_while_that_overlay_is_on_screen() {
    let fake = FakeHc::start();
    assert_eq!(close(&fake, "omp", "omp", OPEN, "what is 4+4", Some("omp")), "sent");
    assert_eq!(fake.keys(), vec![vec!["esc".to_string()]]);
}

#[test]
fn close_sends_nothing_otherwise() {
    let fake = FakeHc::start();
    let closed = OPEN.lines().filter(|l| !l.starts_with(['╭', '│', '╰'])).collect::<Vec<_>>().join("\n");
    assert_eq!(close(&fake, "omp", "omp", &closed, "what is 4+4", Some("omp")), "not-open", "already closed");
    assert_eq!(close(&fake, "omp", "omp", OPEN, "what is 9+9", Some("omp")), "not-open", "another question's overlay");
    assert_eq!(close(&fake, "omp", "omp", OPEN, "what is 4+4", Some("claude")), "changed", "the chat showed another agent");
    assert_eq!(close(&fake, "omp", "claude", OPEN, "what is 4+4", Some("omp")), "changed", "another agent runs there now");
    assert!(fake.keys().is_empty(), "{:?}", fake.keys());
}
