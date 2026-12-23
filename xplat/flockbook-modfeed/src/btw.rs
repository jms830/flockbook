//! `btw`: the answer omp saved for a `/btw <question>`. omp keeps each side question in `btw-history/entry-<id>.json`
//! beside the session log (the log's path without `.jsonl`); the log itself only counts the tokens. Reads only.

use serde_json::{json, Value};
use std::path::Path;

/// The newest entry of this session that asked `question` (compared trimmed) at or after `since` (ms, the
/// sender's clock: an answer saved before the question was sent is an older one). A line `btw`: `found` false
/// while there is none; else `status` (omp's: running, complete, error, ...) and `answer`, or `error` text.
pub fn read(log: &Path, question: &str, since: u64) -> Value {
    let dir = log.with_extension("").join("btw-history");
    let question = question.trim();
    let newest = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("entry-") && e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| serde_json::from_slice::<Value>(&std::fs::read(e.path()).ok()?).ok())
        .filter(|v| v["question"].as_str().is_some_and(|q| q.trim() == question) && v["createdAt"].as_u64().is_some_and(|t| t >= since))
        .max_by_key(|v| v["updatedAt"].as_u64().unwrap_or(0));
    match newest {
        Some(v) => json!({"type": "btw", "found": true, "status": v["status"], "answer": v["answer"].as_str().unwrap_or(""), "error": v["error"]}),
        None => json!({"type": "btw", "found": false}),
    }
}
