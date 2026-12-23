//! The sidecar's cards on a fake herdr-core: read the card, then keys only for the
//! same request; every key gated.
#![cfg(unix)]

mod common;
use common::{claude, terminal, FakeHc};
use herdr_core::hc::{HcClient, HcSession};
use herdr_core::keygate::KeyGate;
use herdr_core::*;
use herdr_core::question;
use modfeedkit::{cards, locate};
use std::sync::{Arc, Mutex};

fn pane_of(hc: &HcClient, t: &str) -> Pane {
    locate::pane(&hc.snapshot().unwrap(), t).unwrap().clone()
}

const QUESTION: &str = "❯ Ask me.\n────────────────────\n ☐ Color\nPick a color?\n❯ 1. Red (Recommended)\n     warm\n  2. Blue\n     cool\n  3. Type something.\n────────────────────\n  4. Chat about this\nEnter to select · ↑/↓ to navigate · Esc to cancel";

fn picker(i: usize, other: bool) -> String {
    let tabs = if other { "←  ☐ Lunch  ☐ Drink  ✔ Submit  →" } else { "←  ☐ Color  ☐ Size  ✔ Submit  →" };
    let q = match (other, i) {
        (true, 0) => "Pick a lunch?\n❯ 1. Soup\n  2. Rice",
        (true, _) => "Pick a drink?\n❯ 1. Tea\n  2. Milk",
        (false, 0) => "Pick a color?\n❯ 1. Red\n  2. Blue",
        (false, _) => "Which size?\n❯ 1. S\n  2. M",
    };
    format!("{tabs}\n{q}\n  3. Type something.\n────────────────────\n  4. Chat about this\nEnter to select · Tab/Arrow keys to navigate · Esc to cancel")
}

#[test]
fn cards_on_a_fake_core() {
    let fake = FakeHc::start();
    fake.set_terminals(vec![claude("t1", "blocked", "permission")]);
    let hc = HcClient::new(HcSession::new(&fake.path), 10, 60);
    let pane = pane_of(&hc, "t1");

    // Approval with no log: the id is the prompt box's hash; a spinner above the box does not change it.
    fake.set_screen("t1", "✻ Working… 3s\n────────────────────\nBash command\n  rm -rf build\nDo you want to proceed?\n❯ 1. Yes\n  2. No");
    let c1 = cards::card(&pane, &hc, None, false, None);
    assert!(c1.kind.as_deref() == Some("approval") && c1.request.as_deref().unwrap().starts_with("screen-"), "approval card from the screen ({c1:?})");
    assert!(c1.command.as_deref().unwrap().contains("rm -rf build"), "the command from above the prompt");
    fake.set_screen("t1", "✻ Working… 9s\n────────────────────\nBash command\n  rm -rf build\nDo you want to proceed?\n❯ 1. Yes\n  2. No");
    let c2 = cards::card(&pane, &hc, None, false, None);
    assert_eq!(c2.request, c1.request, "same prompt, same id while the spinner moves");
    assert!(fake.keys().is_empty(), "reading sends no keys");

    let wrong = cards::approve(&pane, &hc, None, "screen-other", true, None);
    assert!(wrong.result == "changed" && fake.keys().is_empty(), "another request, nothing sent");
    let ok = cards::approve(&pane, &hc, None, c1.request.as_deref().unwrap(), true, None);
    assert!(ok.result == "sent" && fake.keys().last() == Some(&vec!["1".to_string()]), "allow sends '1' ({ok:?})");
    fake.set_screen("t1", "> done");
    let gone = cards::approve(&pane, &hc, None, c1.request.as_deref().unwrap(), false, None);
    assert!(gone.result == "changed" && fake.keys().len() == 1, "prompt gone, nothing sent");
    assert!(cards::card(&pane, &hc, None, false, None).kind.is_none(), "no prompt, no card");

    // Question: Claude's picker read from the screen.
    fake.set_terminals(vec![claude("t1", "blocked", "question")]);
    let qpane = pane_of(&hc, "t1");
    fake.set_screen("t1", QUESTION);
    let qc = cards::card(&qpane, &hc, None, false, None);
    let q0 = &qc.question.as_ref().unwrap().questions[0];
    assert!(
        qc.kind.as_deref() == Some("question") && q0.options.iter().map(|o| o.label.as_str()).collect::<Vec<_>>() == ["Red", "Blue"] && q0.options[0].recommended,
        "question card ({qc:?})"
    );
    let k0 = fake.keys().len();
    let qa = cards::card(&qpane, &hc, None, true, None);
    assert!(qa == qc && fake.keys().len() == k0, "card --all: one question, same card, no keys");

    // card --all walks the picker with a gate: another program took the pane after the read, not one key goes out.
    fake.set_terminals(vec![claude("t1", "blocked", "question")]);
    let mpane = pane_of(&hc, "t1");
    fake.set_screen("t1", "←  ☐ Color  ☐ Size  ✔ Submit  →\nPick a color?\n❯ 1. Red\n  2. Blue\n  3. Type something.\n────────────────────\n  4. Chat about this\nEnter to select · Tab/Arrow keys to navigate · Esc to cancel");
    fake.set_terminals(vec![terminal("t1", &["codex"], Some(5151), Some("blocked"), Some("question"))]);
    let k1 = fake.keys().len();
    let _ = cards::card(&mpane, &hc, None, true, None);
    assert_eq!(fake.keys().len(), k1, "card --all: gated, another agent in the pane, no keys");
    // The Mac's rule goes through the same gate.
    let r = question::load_all_questions(&hc, &mpane.id, Some(&KeyGate::on_mac(mpane.agent.clone(), Some(Arc::new(|| true)))), None);
    assert!(matches!(r, Err(HerdrError::KeyGateStop)) && fake.keys().len() == k1, "mac load all: gated, another agent, stopped ({r:?})");

    // The Mac: an agent with no identity is not refused; each key checks the screen instead.
    let sim = Arc::new(Mutex::new((0usize, false)));
    let mut bare = mpane.clone();
    bare.agent.as_mut().unwrap().process = None;
    bare.agent.as_mut().unwrap().session_id = None;
    fake.set_terminals(vec![claude("t1", "blocked", "question")]);
    fake.set_screen("t1", &picker(0, false));
    let s2 = sim.clone();
    fake.on_keys(Some(Arc::new(move |a, k, st| {
        if a != "t1" {
            return;
        }
        let mut s = s2.lock().unwrap();
        if k == ["left"] {
            s.0 = s.0.saturating_sub(1);
        } else if k == ["right"] {
            s.0 = (s.0 + 1).min(1);
        }
        st.screens.insert("t1".into(), picker(s.0, s.1));
    })));
    let one = question::pending_question(&hc, &mpane.id).ok().flatten();
    let mac_all = question::load_all_questions(&hc, &mpane.id, Some(&KeyGate::on_mac(bare.agent.clone(), Some(Arc::new(|| true)))), one.as_ref());
    let mac_all = mac_all.ok().flatten();
    assert_eq!(mac_all.as_ref().map(|q| q.questions.len()), Some(2), "mac load all: no agent identity, still reads every question");
    // Another request comes up after the first key: the next key's screen check stops the walk.
    *sim.lock().unwrap() = (0, false);
    fake.set_screen("t1", &picker(0, false));
    fake.on_keys(Some(Arc::new(|a, _k, st| {
        if a == "t1" {
            st.screens.insert("t1".into(), picker(0, true));
        }
    })));
    let ka = fake.keys().len();
    let switched = question::load_all_questions(&hc, &mpane.id, Some(&KeyGate::on_mac(bare.agent.clone(), Some(Arc::new(|| true)))), one.as_ref());
    assert!(switched.is_err() && fake.keys().len() - ka <= 1, "mac load all: another question on screen, stopped ({switched:?})");
    // The Mac's answer keys: another agent (with an identity) in the pane, not one key.
    fake.on_keys(None);
    fake.set_screen("t1", &picker(0, false));
    fake.set_terminals(vec![terminal("t1", &["codex"], Some(5151), Some("blocked"), Some("question"))]);
    let kb = fake.keys().len();
    let full = mac_all.unwrap();
    let ans = [QuestionAnswer { picks: vec![0], other: None }, QuestionAnswer { picks: vec![0], other: None }];
    let r = question::answer_question(&hc, &mpane.id, &full, &ans, Some(&KeyGate::on_mac(mpane.agent.clone(), Some(Arc::new(|| true)))));
    assert!(matches!(r, Err(HerdrError::KeyGateStop)) && fake.keys().len() == kb, "mac answer: gated, another agent, no keys");
    // The same agent: the gate lets the walk start.
    fake.set_terminals(vec![claude("t1", "blocked", "question")]);
    fake.set_screen("t1", &picker(0, false));
    let _ = cards::card(&mpane, &hc, None, true, None);
    assert_eq!(fake.keys().get(k1), Some(&vec!["left".to_string()]), "card --all: gated, same agent, the walk starts ({:?})", fake.keys());

    fake.set_screen("t1", QUESTION);
    let bad = cards::answer(&qpane, &hc, None, "screen-nope", &[QuestionAnswer { picks: vec![1], other: None }]);
    assert_eq!(bad.result, "changed", "answer: another request, nothing sent");

    // Every key is gated: another program in the pane after the read, nothing goes out, and the reply says why.
    let sends = || fake.calls("terminal.send").len();
    let (g0, s0) = (fake.keys().len(), sends());
    fake.set_terminals(vec![terminal("t1", &["codex"], Some(5151), Some("blocked"), Some("question"))]);
    let ga = cards::answer(&qpane, &hc, None, qc.request.as_deref().unwrap(), &[QuestionAnswer { picks: vec![1], other: None }]);
    assert!(ga.result == "changed" && ga.message.as_deref().unwrap().contains("agent") && fake.keys().len() == g0, "answer: gated ({ga:?})");
    let gs = cards::send(&qpane, &hc, "hello", &[], None, None, None, None);
    assert!(gs.result == "changed" && gs.message.as_deref().unwrap().contains("agent") && sends() == s0, "send: gated ({gs:?})");
    fake.set_terminals(vec![claude("t1", "blocked", "permission")]);
    let apane = pane_of(&hc, "t1");
    fake.set_screen("t1", "Bash command\n  rm -rf build\nDo you want to proceed?\n❯ 1. Yes\n  2. No");
    let ac = cards::card(&apane, &hc, None, false, None);
    fake.set_terminals(vec![terminal("t1", &["codex"], Some(5151), Some("blocked"), Some("permission"))]);
    let gp = cards::approve(&apane, &hc, None, ac.request.as_deref().unwrap_or(""), true, None);
    assert!(gp.result == "changed" && gp.message.as_deref().unwrap().contains("agent") && fake.keys().len() == g0, "approve: gated ({gp:?})");

    fake.set_terminals(vec![claude("t1", "blocked", "question")]);
    fake.set_screen("t1", QUESTION);
    let before = fake.keys().len();
    fake.on_keys(Some(Arc::new(|a, k, st| {
        if a == "t1" && k == ["2"] {
            st.screens.insert("t1".into(), "⏺ User answered: Blue\n> ".into());
        }
    })));
    let answered = cards::answer(&qpane, &hc, None, qc.request.as_deref().unwrap(), &cards::parse_answers(r#"[{"picks":[1]}]"#).unwrap());
    fake.on_keys(None);
    assert!(answered.result == "sent" && fake.keys()[before..] == [vec!["2".to_string()]], "answer: the picker keys ({answered:?})");
    assert_eq!(cards::parse_answers(r#"[{"picks":[],"other":"teal"}]"#), Some(vec![QuestionAnswer { picks: vec![], other: Some("teal".into()) }]));
    assert!(cards::parse_answers("{}").is_none() && cards::parse_answers(r#"[{"picks":"x"}]"#).is_none(), "bad JSON refused");

    let sent = cards::send(&qpane, &hc, "hello", &[], None, None, None, None);
    let call = fake.calls("terminal.send").last().cloned().unwrap();
    assert!(sent.result == "sent" && call["text"] == "hello" && call["terminal"] == "t1", "send: terminal.send to the terminal ({sent:?})");
}

#[test]
fn wrapper_child_restart_drops_stale_log_cache() {
    use herdr_core::hc::TreeCheck;
    use herdr_core::resolver::{Proc, ProcessSource, SessionResolver};
    use serde_json::json;
    use std::time::{SystemTime, UNIX_EPOCH};

    let base_ms: i64 = 1_794_500_000_000;
    let proc_at = |pid: i32, ppid: i32, ms: i64, line: &str| Proc {
        pid,
        ppid,
        start: chrono::DateTime::from_timestamp_millis(ms).unwrap(),
        line: line.into(),
        argv: vec![],
    };
    let procs = Arc::new(Mutex::new(vec![
        proc_at(500, 400, base_ms, "secretspec run -- codex"),
        proc_at(501, 500, base_ms + 1000, "codex"),
    ]));
    struct DynProcs(Arc<Mutex<Vec<Proc>>>);
    impl ProcessSource for DynProcs {
        fn processes(&self) -> Vec<Proc> {
            self.0.lock().unwrap().clone()
        }
        fn open_files(&self, _: &[i32]) -> Vec<String> {
            vec![]
        }
    }
    let alive_procs = procs.clone();
    let check = Arc::new(TreeCheck::with_hooks(
        Arc::new(DynProcs(procs.clone())),
        Arc::new(std::time::Instant::now),
        Arc::new(move |pid| alive_procs.lock().unwrap().iter().any(|p| p.pid == pid).then_some(1)),
    ));

    let fake = FakeHc::start();
    let term_json = |state: &str, status_ms: i64| {
        json!({
            "address": "t1",
            "labels": {},
            "argv": ["zsh"],
            "cwd": "/tmp/proj",
            "state": "live",
            "created_ms": 1,
            "screen": "exact",
            "cols": 80,
            "rows": 24,
            "turn": 0,
            "title": "",
            "reported": true,
            "records": {},
            "pid": 400,
            "parent": null,
            "foreground": {"name": "secretspec", "argv": ["secretspec", "run", "--", "codex"], "pid": 500},
            "status": {"state": state, "app": "codex"},
            "status_ms": status_ms
        })
    };
    fake.set_terminals(vec![term_json("blocked", base_ms + 2000)]);
    let hc = HcClient::new(HcSession::new(&fake.path), 10, 60).with_wrapper(check);

    let ws1 = hc.snapshot().unwrap();
    let p1 = locate::pane(&ws1, "t1").unwrap().clone();
    assert_eq!(p1.process_ids, vec![500, 400]);
    assert_eq!(p1.agent.as_ref().and_then(|a| a.process.as_deref()), Some("500/501@1"));

    let dir = tempfile::tempdir().unwrap();
    let old_log = dir.path().join("rollout-old.jsonl");
    let lines = [
        r#"{"timestamp":"2026-10-10T04:00:00.000Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Ask me."}]}}"#,
        r#"{"timestamp":"2026-10-10T04:00:12.000Z","type":"response_item","payload":{"type":"function_call","name":"request_user_input_async","arguments":"{\"questions\":[{\"title\":\"Which plan?\",\"options\":[\"Fast\",\"Safe\"]}]}","call_id":"call_c4"}}"#,
        r#"{"timestamp":"2026-10-10T04:00:12.100Z","type":"response_item","payload":{"type":"function_call_output","call_id":"call_c4","output":"{\"accepted\":true}"}}"#,
    ];
    std::fs::write(&old_log, lines.join("\n") + "\n").unwrap();

    let now_s = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs_f64();
    let cache_file = dir.path().join("cache.json");
    let cache_json = json!({
        "entries": {
            "t1": {
                "kind": "codex",
                "cwd": p1.cwd,
                "pids": p1.process_ids,
                "process": p1.agent.as_ref().unwrap().process,
                "path": old_log.to_string_lossy(),
                "checked": now_s
            }
        },
        "feeds": {}
    });
    std::fs::write(&cache_file, cache_json.to_string()).unwrap();

    let hit = locate::find("t1", &ws1, &mut SessionResolver::new("/nonexistent.sock"), Some(&cache_file), now_s + 1.0).unwrap();
    assert!(hit.cached && hit.path.as_deref() == Some(old_log.to_string_lossy().as_ref()), "same child uses fresh cache");

    // Wrapper 500 stays, child 501 exits and replacement child 502 starts -> process_ids stays [500, 400].
    *procs.lock().unwrap() = vec![
        proc_at(500, 400, base_ms, "secretspec run -- codex"),
        proc_at(502, 500, base_ms + 3000, "codex"),
    ];
    fake.set_terminals(vec![term_json("idle", base_ms + 4000)]);
    let ws2 = hc.snapshot().unwrap();
    let p2 = locate::pane(&ws2, "t1").unwrap().clone();
    assert_eq!(p2.process_ids, vec![500, 400]);
    assert_eq!(p2.agent.as_ref().and_then(|a| a.process.as_deref()), Some("500/502@1"));

    let cached_after = locate::read_cache(Some(&cache_file));
    assert!(!locate::fresh(cached_after.entries.get("t1"), &p2, "codex", now_s + 2.0), "restarted child invalidates cached entry");

    let sends_before = fake.calls("terminal.send").len();
    let keys_before = fake.keys().len();
    let found = locate::find("t1", &ws2, &mut SessionResolver::new("/nonexistent.sock"), Some(&cache_file), now_s + 2.0).unwrap();
    assert!(!found.cached && found.path.is_none(), "old log must not be accepted after child restart ({:?})", found.path);

    let log_path = found.path.as_deref().map(std::path::Path::new);
    let d = cards::answer(&found.pane, &hc, log_path, "call_c4", &[QuestionAnswer { picks: vec![0], other: None }]);
    assert_eq!(d.result, "changed", "cards::answer must refuse after child restart ({d:?})");
    assert_eq!(fake.calls("terminal.send").len(), sends_before);
    assert_eq!(fake.keys().len(), keys_before);
}

/// omp under a shell (`sh -c omp`: hc reports the shell as the foreground): the card's buttons work for the run the
/// card was read from, and for no other program that comes into the terminal.
#[test]
fn omp_under_a_shell_answers_only_the_run_it_read() {
    use herdr_core::hc::TreeCheck;
    use herdr_core::resolver::{Proc, ProcessSource};
    use serde_json::json;
    use std::sync::atomic::{AtomicU64, Ordering};

    let base_ms: i64 = 1_794_500_000_000;
    let proc_at = |pid: i32, ppid: i32, ms: i64, line: &str| Proc {
        pid,
        ppid,
        start: chrono::DateTime::from_timestamp_millis(ms).unwrap(),
        line: line.into(),
        argv: vec![],
    };
    let shell = proc_at(500, 400, base_ms, "sh -c omp");
    let procs = Arc::new(Mutex::new(vec![shell.clone(), proc_at(501, 500, base_ms + 1000, "omp")]));
    struct DynProcs(Arc<Mutex<Vec<Proc>>>);
    impl ProcessSource for DynProcs {
        fn processes(&self) -> Vec<Proc> {
            self.0.lock().unwrap().clone()
        }
        fn open_files(&self, _: &[i32]) -> Vec<String> {
            vec![]
        }
    }
    let epoch = Arc::new(AtomicU64::new(0));
    let (alive, born) = (procs.clone(), epoch.clone());
    let check = Arc::new(
        TreeCheck::with_hooks(
            Arc::new(DynProcs(procs.clone())),
            Arc::new(std::time::Instant::now),
            Arc::new(move |pid| alive.lock().unwrap().iter().any(|p| p.pid == pid).then(|| born.load(Ordering::SeqCst) + pid as u64)),
        )
        .with_group(Arc::new(|_| Some(500))),
    );

    let fake = FakeHc::start();
    let mut term = terminal("t1", &["sh", "-c", "omp"], Some(500), Some("blocked"), Some("permission"));
    term["foreground"] = json!({"name": "sh", "argv": ["sh", "-c", "omp"], "pid": 500});
    term["status"]["app"] = json!("omp");
    term["status_ms"] = json!(base_ms + 2000);
    fake.set_terminals(vec![term]);
    let panel = "╭─ Allow tool: bash ───────────────────────────────╮\n│ Command: echo one │\n│ ❯ Approve │\n│   Approve bash for this session │\n│   Deny │\n├───────────────────────────────────────────────────┤\n│ ↑/↓ choose · ⏎ select · Ctrl+⏎/Ctrl+Q approve · ⎋ deny · Ctrl+O details · type to deny and steer │\n╰───────────────────────────────────────────────────╯\n ⠸ 0s > Fixture";
    fake.set_screen("t1", panel);
    let hc = HcClient::new(HcSession::new(&fake.path), 10, 60).with_wrapper(check);

    let read = pane_of(&hc, "t1");
    assert!(read.agent.as_ref().and_then(|a| a.process.as_deref()).is_some(), "omp under the shell has an identity");
    let card = cards::card(&read, &hc, None, false, None);
    let request = card.request.clone().expect("the card is read from the screen");
    assert_eq!(card.process, read.agent.as_ref().and_then(|a| a.process.clone()), "the card names the program it was read from");
    assert!(cards::not_the_card_agent(&read, card.process.as_deref()).is_none() && cards::not_the_card_agent(&read, None).is_none());

    // The run the card was read from, still there: the key goes.
    let sent = cards::approve(&read, &hc, None, &request, true, None);
    assert_eq!(sent.result, "sent", "{sent:?}");
    assert_eq!(fake.keys().last(), Some(&vec!["ctrl+q".to_string()]));
    let went = fake.keys().len();

    // Gone and back: another omp run in the same shell, with the same prompt on screen. Nothing goes out for the old card.
    *procs.lock().unwrap() = vec![shell.clone(), proc_at(509, 500, base_ms + 3000, "omp")];
    let again = cards::approve(&read, &hc, None, &request, true, None);
    assert_eq!(again.result, "changed", "{again:?}");
    // `approve --expect-process` in a helper of its own: the new run is read fresh and is not the card's.
    let now = pane_of(&hc, "t1");
    assert_eq!(cards::not_the_card_agent(&now, card.process.as_deref()).map(|d| d.result), Some("changed".into()));
    // The new run's pid is the old one's again, but it started later.
    epoch.store(10_000, Ordering::SeqCst);
    *procs.lock().unwrap() = vec![shell.clone(), proc_at(501, 500, base_ms + 3000, "omp")];
    let reused = cards::approve(&read, &hc, None, &request, true, None);
    assert_eq!(reused.result, "changed", "{reused:?}");

    // omp exited: the shell prompt is in front, the status still says omp. Even if the old prompt text lingered on
    // screen, no identity is left to send to.
    *procs.lock().unwrap() = vec![shell.clone()];
    let exited = cards::approve(&read, &hc, None, &request, true, None);
    assert_eq!(exited.result, "changed", "{exited:?}");
    let bare = pane_of(&hc, "t1");
    assert_eq!(cards::not_the_card_agent(&bare, card.process.as_deref()).map(|d| d.result), Some("no-identity".into()));
    assert_eq!(fake.keys().len(), went, "no key reached the terminal after the first");
}
