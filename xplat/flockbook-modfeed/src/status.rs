//! Swift: `Status.swift`. `status`: the tags over the composer (model, effort, ctx, cost, and the owner's own status
//! line parts). Claude Code's facts come from Flockbook's status line wrapper, when the owner turned it on; otherwise
//! the model named in the log is the only tag.

use crate::protocol::JsonLines;
use crate::tail;
use herdr_core::statusline::StatusLineFolder;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Tag {
    /// "model", "effort", "context", "cost", "own".
    pub kind: String,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub percent: Option<i64>,
    pub warn: bool,
}

/// The folder Flockbook's wrapper writes to: the `--dir` of a `flockbook-statusline` status line command in Claude
/// Code's settings. None when the wrapper is not on.
pub fn folder(settings: &Path) -> Option<PathBuf> {
    let d = std::fs::read(settings).ok()?;
    let o: Value = serde_json::from_slice(&d).ok()?;
    let cmd = o.get("statusLine")?.get("command")?.as_str()?;
    if !cmd.contains("flockbook-statusline") {
        return None;
    }
    let words = shell_words(cmd);
    let i = words.iter().position(|w| w == "--dir")?;
    words.get(i + 1).map(PathBuf::from)
}

/// Splits a command line into words: single quotes, double quotes and backslashes as a POSIX shell reads them.
pub fn shell_words(s: &str) -> Vec<String> {
    let (mut out, mut cur, mut has, mut quote, mut esc): (Vec<String>, String, bool, Option<char>, bool) = (vec![], String::new(), false, None, false);
    for ch in s.chars() {
        if esc {
            cur.push(ch);
            esc = false;
            continue;
        }
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            } else if ch == '\\' && q == '"' {
                esc = true;
            } else {
                cur.push(ch);
            }
            continue;
        }
        match ch {
            '\'' | '"' => {
                quote = Some(ch);
                has = true;
            }
            '\\' => {
                esc = true;
                has = true;
            }
            ' ' | '\t' | '\n' => {
                if has || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
                has = false;
            }
            _ => cur.push(ch),
        }
    }
    if has || !cur.is_empty() {
        out.push(cur);
    }
    out
}

pub fn default_settings(env: &HashMap<String, String>) -> PathBuf {
    let dir = env
        .get("CLAUDE_CONFIG_DIR")
        .filter(|d| !d.is_empty())
        .cloned()
        .unwrap_or_else(|| herdr_core::hc::session::home_dir(env) + "/.claude");
    PathBuf::from(dir + "/settings.json")
}

#[derive(Serialize)]
struct Line<'a> {
    #[serde(rename = "type")]
    t: &'a str,
    agent: &'a str,
    source: &'a str,
    tags: Vec<Tag>,
}

/// omp's context use as its status bar draws it, `<icon> 30.4%/200K` (percent used, then the window), in the last row of
/// the screen: the bar's segments are joined with " · ", and the icon follows the symbol preset. The rounded percent.
pub fn omp_context(screen: &str) -> Option<i64> {
    let bar = screen.lines().rev().find(|l| !l.trim().is_empty())?;
    bar.split(" · ").flat_map(str::split_whitespace).find_map(|word| {
        let (head, window) = word.split_once("%/")?;
        let used: String = head.chars().rev().take_while(|c| c.is_ascii_digit() || *c == '.').collect::<Vec<_>>().into_iter().rev().collect();
        let digits = window.trim_end_matches(['K', 'k', 'M', 'm']);
        let p = used.parse::<f64>().ok().filter(|p| (0.0..=100.0).contains(p))?;
        (!digits.is_empty() && digits.parse::<f64>().is_ok()).then_some(p.round() as i64)
    })
}

/// Prints one `status` line. `log`: the session log (its file name is Claude Code's session id).
pub fn run(agent: &str, log: Option<&Path>, settings: &Path, out: &mut JsonLines, now: SystemTime) {
    run_with(agent, log, settings, None, out, now)
}

/// `run`, with `screen`: the agent's visible text, read for what only the screen shows (omp's context percent).
pub fn run_with(agent: &str, log: Option<&Path>, settings: &Path, screen: Option<&str>, out: &mut JsonLines, now: SystemTime) {
    let (mut tags, mut source): (Vec<Tag>, &str) = (vec![], "none");
    if agent == "claude" {
        if let (Some(log), Some(dir)) = (log, folder(settings)) {
            let sid = log.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            if let Some(rec) = StatusLineFolder::new(&dir).record(&sid, now) {
                if !rec.is_empty() {
                    tags = rec.tags().into_iter().map(|t| Tag { kind: t.kind.raw().into(), text: t.text, percent: t.percent, warn: t.warn }).collect();
                    source = "statusline";
                }
            }
        }
    }
    if tags.is_empty() {
        if let Some(log) = log {
            if let Ok(r) = tail::read(log, None, 256 * 1024) {
                if let Some(m) = tail::model(&r.lines) {
                    tags = vec![Tag { kind: "model".into(), text: m, percent: None, warn: false }];
                    source = "log";
                }
            }
        }
    }
    if let Some(p) = screen.filter(|_| agent == "omp").and_then(omp_context) {
        tags.push(Tag { kind: "context".into(), text: format!("ctx {p}%"), percent: Some(p), warn: p >= herdr_core::statusline::StatusTag::WARN_PERCENT });
        if source == "none" {
            source = "screen";
        }
    }
    out.emit(&Line { t: "status", agent, source, tags });
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURES: &str = "../herdr-core/tests/fixtures/omp";
    fn fixture(name: &str) -> String {
        std::fs::read_to_string(format!("{FIXTURES}/{name}")).unwrap()
    }

    /// Captured from omp 19.8.11 (Nerd Font preset): the bar's last row reads `<icon> 30.4%/200K <icon>`.
    #[test]
    fn omp_context_is_read_from_the_live_status_bar() {
        assert_eq!(omp_context(&fixture("omp-approval-19.8.11-nerd-live.txt")), Some(30));
        assert_eq!(omp_context(&fixture("omp-form-19.8.11-nerd-live-radio.txt")), Some(31));
        // another preset's icon, or none, and a window of 1M
        assert_eq!(omp_context(" ⠋ 46s · ◒ model · 📁 ~/w · ◫ 48.1%/1M ⟲ · $1.05"), Some(48));
        assert_eq!(omp_context(" 7.5%/1M\n\n"), Some(8));
        // not the bar: not in its last row, no window, or more than all of it
        assert_eq!(omp_context("a 50%/200K reply\n\n ⠋ 46s · model · ~/w"), None);
        assert_eq!(omp_context(" ⠋ 46s · model · 50% · ~/w"), None);
        assert_eq!(omp_context(" model · 130%/200K"), None);
        assert_eq!(omp_context(""), None);
    }

    #[test]
    fn an_omp_status_line_carries_the_context_tag_beside_the_model() {
        let screen = fixture("omp-approval-19.8.11-nerd-live.txt");
        let mut out = JsonLines::new();
        run_with("omp", None, Path::new("/nonexistent"), Some(&screen), &mut out, SystemTime::now());
        let line = &out.lines[0];
        assert!(line.contains(r#"{"kind":"context","percent":30,"text":"ctx 30%","warn":false}"#) && line.contains(r#""source":"screen""#), "{line}");
        let mut other = JsonLines::new();
        run_with("claude", None, Path::new("/nonexistent"), Some(&screen), &mut other, SystemTime::now());
        assert!(!other.lines[0].contains("context"), "only omp's screen is read");
    }
}
