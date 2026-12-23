//! `btw`: the saved answer of omp's side question, read from the session's `btw-history`.

use modfeedkit::btw;
use serde_json::json;

fn entry(dir: &std::path::Path, id: &str, v: serde_json::Value) {
    let d = dir.join("s").join("btw-history");
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join(format!("entry-{id}.json")), v.to_string()).unwrap();
}

#[test]
fn the_newest_answer_to_this_question_since_it_was_sent() {
    let t = tempfile::tempdir().unwrap();
    let log = t.path().join("s.jsonl");
    // Nothing saved yet (not even a folder).
    assert_eq!(btw::read(&log, "what is 2+2", 0)["found"], false);
    entry(t.path(), "a", json!({"question": "what is 2+2", "answer": "old", "status": "complete", "createdAt": 100, "updatedAt": 150}));
    entry(t.path(), "b", json!({"question": "what is 2+2", "answer": "4", "status": "complete", "createdAt": 1000, "updatedAt": 1200}));
    entry(t.path(), "c", json!({"question": "other", "answer": "no", "status": "complete", "createdAt": 2000, "updatedAt": 2100}));
    entry(t.path(), "d", json!({"question": "what is 2+2", "answer": "", "status": "running", "createdAt": 3000, "updatedAt": 3000}));
    let got = btw::read(&log, " what is 2+2 ", 500);
    assert_eq!((got["found"].as_bool(), got["answer"].as_str(), got["status"].as_str()), (Some(true), Some(""), Some("running")), "{got}");
    // Before the last one was asked: the earlier answer since 500 is the newest then.
    let got = btw::read(&log, "what is 2+2", 3001);
    assert_eq!(got["found"], false, "older answers are not this question's");
    std::fs::remove_file(t.path().join("s/btw-history/entry-d.json")).unwrap();
    let got = btw::read(&log, "what is 2+2", 500);
    assert_eq!((got["answer"].as_str(), got["status"].as_str()), (Some("4"), Some("complete")), "{got}");
}

#[test]
fn a_failed_question_says_why() {
    let t = tempfile::tempdir().unwrap();
    entry(t.path(), "e", json!({"question": "q", "answer": "", "status": "error", "error": "no key", "createdAt": 10, "updatedAt": 11}));
    let got = btw::read(&t.path().join("s.jsonl"), "q", 0);
    assert_eq!((got["status"].as_str(), got["error"].as_str()), (Some("error"), Some("no key")));
}
