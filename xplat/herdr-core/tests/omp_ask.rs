//! omp's `ask`: the form in the log, and its box on screen (omp 19.8, live).
use herdr_core::question::*;
use herdr_core::*;
use serde_json::json;
use std::cell::RefCell;

const TWO: &str = r#"<form><p>Sessions are lost on restart.</p><fieldset><legend>Which <b>store</b>?</legend>
<label><input type="radio" name="store" value="a" checked> SQLite: one file, no new service</label>
<label><input type='radio' name=store value="b"> Redis &amp; friends</label></fieldset>
<p>Which checks?</p><label><input type="checkbox" name="checks" value="lint" checked> Lint</label>
<label><input type="checkbox" name="checks" value="types"/> Types &lt;strict&gt;</label></form>"#;

fn ask(html: &str) -> Option<QuestionRequest> {
    omp("toolu_1", json!({ "html": html }).as_object().unwrap())
}

#[test]
fn the_form_gives_its_groups() {
    let q = ask(TWO).unwrap();
    assert_eq!((q.agent.as_str(), q.tool_use_id.as_str(), q.unread()), ("omp", "toolu_1", 0));
    let (a, b) = (&q.questions[0], &q.questions[1]);
    assert_eq!((a.id.as_str(), a.header.as_str(), a.text.as_str(), a.multi_select), ("store", "Sessions are lost on restart.", "Which store?", false));
    assert_eq!(a.options, [option("SQLite: one file, no new service", "", true), option("Redis & friends", "", false)]);
    assert_eq!((b.id.as_str(), b.header.as_str(), b.text.as_str(), b.multi_select), ("checks", "", "Which checks?", true));
    assert_eq!(b.options, [option("Lint", "", true), option("Types <strict>", "", false)]);
}

#[test]
fn other_controls_are_answered_in_the_terminal() {
    let with = |x: &str| ask(&TWO.replace("</form>", &format!("{x}</form>")));
    assert!(with("").is_some());
    for x in [
        r#"<label>Days <input type="number" name="d"></label>"#,
        r#"<label>Name <input name="n"></label>"#,
        "<label>Why <textarea name=\"w\"></textarea></label>",
        "<select name=\"r\"><option>US</option></select>",
        r#"<label><input type="checkbox" name="agree"> Also delete old copies</label>"#,
    ] {
        assert!(with(x).is_none(), "{x}");
    }
    assert!(ask("<form><booldeck><card name=\"a\"><p>Fix?</p></card></booldeck></form>").is_none());
}

#[test]
fn the_result_answers_or_declines() {
    let q = ask(TWO).unwrap();
    let d = json!({"answers":[{"name":"checks","question":"Which checks?","answer":"Lint, Types <strict>"},{"name":"store","question":"Which store?","answer":"Other: a file"}]});
    assert_eq!(omp_state(&q, false, Some(&d)), QuestionState::Answered(Some(vec!["a file".into(), "Lint, Types <strict>".into()])));
    assert_eq!(omp_state(&q, true, Some(&json!({}))), QuestionState::Declined);
    assert_eq!(omp_state(&q, false, None), QuestionState::Declined);
}

#[test]
fn the_row_with_the_cursor() {
    let small = "text\n╭─ Ask ────────────────────────────────╮\n│     new service to run               │ │\n│ ❯ ○ Redis: shared, needs             █ │\n│     someone to look after it         │ │\n│   ○ Other: type your own             │ │\n╰──────────────────────────────────────╯\n❯ \n";
    assert_eq!(omp_row(small), Some(OmpRow { text: "Redis:shared,needssomeonetolookafterit".into(), mark: Some((false, false)) }));
    let submit = "╭─ Ask · 2 of 2 answered ──╮\n│ ✓ Which checks?          │\n│    ✓ Lint   Types        │\n│                          │\n│ ❯ Submit                 │\n╰──────────────────────────╯";
    assert_eq!(omp_row(submit), Some(OmpRow { text: "Submit".into(), mark: None }));
    assert_eq!(omp_row("❯ hello\n────"), None, "the reply box is no form");
}

/// The box as omp draws it: one group open, "❯" on the row the keys act on.
struct Form {
    q: QuestionRequest,
    at: RefCell<usize>,
    on: RefCell<Vec<Vec<bool>>>,
    own: RefCell<Vec<String>>,
    done: RefCell<bool>,
    /// Drops this key press (counted from 1), as a lost key would be.
    lose: usize,
    count: RefCell<usize>,
}

impl Form {
    fn new(lose: usize) -> Form {
        let q = ask(TWO).unwrap();
        let on = q.questions.iter().map(|x| x.options.iter().map(|o| o.recommended).collect()).collect();
        let own = vec![String::new(); q.questions.len()];
        Form { q, at: RefCell::new(1), on: RefCell::new(on), own: RefCell::new(own), done: RefCell::new(false), lose, count: RefCell::new(0) }
    }
    /// (question, row in it); None: Submit.
    fn place(&self) -> Option<(usize, usize)> {
        let mut at = *self.at.borrow();
        for (k, x) in self.q.questions.iter().enumerate() {
            if at <= x.options.len() {
                return Some((k, at));
            }
            at -= x.options.len() + 1;
        }
        None
    }
    fn draw(&self) -> String {
        if *self.done.borrow() {
            return "❯ \n".into();
        }
        let mut out = vec!["╭─ Ask ──────────────────────────────────────────╮".to_string()];
        let place = self.place();
        for (k, x) in self.q.questions.iter().enumerate() {
            out.push(format!("│ {} │", x.text));
            let Some((_, row)) = place.filter(|p| p.0 == k) else { continue };
            let mark = |on: bool| match (x.multi_select, on) {
                (false, true) => '◉',
                (false, false) => '○',
                (true, true) => '☑',
                (true, false) => '☐',
            };
            let own = &self.own.borrow()[k];
            for i in 0..=x.options.len() {
                let (label, on) = match x.options.get(i) {
                    Some(o) => (o.label.clone(), self.on.borrow()[k][i]),
                    None => (format!("Other: {}", if own.is_empty() { "type your own" } else { own }), !own.is_empty()),
                };
                out.push(format!("│ {} {} {label} │", if i == row { '❯' } else { ' ' }, mark(on)));
            }
        }
        out.push(format!("│ {} Submit │", if place.is_none() { '❯' } else { ' ' }));
        out.push("╰────────────────────────────────────────────────╯\n❯ ".into());
        out.join("\n")
    }
    fn key(&self, k: &str) {
        *self.count.borrow_mut() += 1;
        if *self.count.borrow() == self.lose {
            return;
        }
        let last = self.q.questions.iter().map(|x| x.options.len() + 1).sum::<usize>();
        let at = *self.at.borrow();
        match (k, self.place()) {
            ("Up", _) => *self.at.borrow_mut() = at.saturating_sub(1),
            ("Down", _) => *self.at.borrow_mut() = (at + 1).min(last),
            ("Space", Some((q, r))) if r < self.q.questions[q].options.len() => {
                let mut on = self.on.borrow_mut();
                if self.q.questions[q].multi_select {
                    on[q][r] = !on[q][r];
                } else {
                    on[q] = (0..on[q].len()).map(|i| i == r).collect();
                }
            }
            ("Enter", None) => *self.done.borrow_mut() = true,
            other => panic!("a key that should not go out: {other:?}"),
        }
    }
}

impl PaneScreen for Form {
    fn backend(&self) -> BackendKind {
        BackendKind::Hc
    }
    fn snapshot(&self) -> Result<Vec<Workspace>, HerdrError> {
        Ok(vec![])
    }
    fn visible_text(&self, _: &str) -> Result<String, HerdrError> {
        Ok(self.draw())
    }
    fn respond(&self, _: &str, _: bool) -> Result<(), HerdrError> {
        unreachable!()
    }
    fn send_named_keys(&self, keys: &[String], _: &str) -> Result<(), HerdrError> {
        keys.iter().for_each(|k| self.key(k));
        Ok(())
    }
    fn send_keys(&self, bytes: &[u8], _: &str) -> Result<(), HerdrError> {
        let (q, _) = self.place().unwrap();
        self.own.borrow_mut()[q] = String::from_utf8(bytes.to_vec()).unwrap();
        if !self.q.questions[q].multi_select {
            self.on.borrow_mut()[q].fill(false);
        }
        Ok(())
    }
    fn send_text(&self, _: &str, _: &str) -> Result<(), HerdrError> {
        unreachable!()
    }
    fn pause(&self, _: u64) {}
}

fn a(picks: &[usize], other: &str) -> QuestionAnswer {
    QuestionAnswer { picks: picks.to_vec(), other: (!other.is_empty()).then(|| other.to_string()) }
}

#[test]
fn the_answer_walks_the_rows() {
    let f = Form::new(0);
    answer_question(&f, "p", &f.q, &[a(&[1], ""), a(&[1], "and tests")], None).unwrap();
    assert!(*f.done.borrow());
    assert_eq!(*f.on.borrow(), [vec![false, true], vec![false, true]], "the preselected ones not picked are off");
    assert_eq!(*f.own.borrow(), ["", "and tests"]);
    let f = Form::new(0);
    answer_question(&f, "p", &f.q, &[a(&[0], "a file"), a(&[0], "")], None).unwrap();
    assert_eq!((f.on.borrow()[0].clone(), f.own.borrow()[0].clone()), (vec![false, false], "a file".into()), "one choice: the own answer wins");
}

/// A lost key anywhere: the answer is right or nothing is submitted, never a wrong one.
#[test]
fn a_lost_key_never_submits_a_wrong_answer() {
    for lose in 1..=20 {
        let f = Form::new(lose);
        let r = answer_question(&f, "p", &f.q, &[a(&[1], ""), a(&[0, 1], "")], None);
        if *f.done.borrow() {
            assert_eq!(*f.on.borrow(), [vec![false, true], vec![true, true]], "key {lose}");
        } else {
            assert!(r.is_err(), "key {lose}: {r:?}");
        }
    }
}

#[test]
fn refused_before_any_key() {
    let f = Form::new(0);
    for bad in [vec![a(&[0], "")], vec![a(&[2], ""), a(&[0], "")], vec![a(&[], ""), a(&[0], "")], vec![a(&[0, 1], ""), a(&[0], "")], vec![a(&[], "a\nb"), a(&[0], "")]] {
        assert!(matches!(answer_question(&f, "p", &f.q, &bad, None), Err(HerdrError::Question(QuestionFailure::Unsupported(_)))), "{bad:?}");
    }
    *f.done.borrow_mut() = true;
    assert!(matches!(answer_question(&f, "p", &f.q, &[a(&[0], ""), a(&[0], "")], None), Err(HerdrError::Question(QuestionFailure::NotOnScreen))));
    assert_eq!(*f.count.borrow(), 0);
}

fn legacy(questions: serde_json::Value) -> Option<QuestionRequest> {
    omp("toolu_2", json!({ "questions": questions }).as_object().unwrap())
}

/// omp 19.8 still takes the older `questions` list and draws it as a form: a label is "label — description".
#[test]
fn the_older_questions_list_is_the_form_omp_makes_of_it() {
    let q = legacy(json!([
        {"id": "route", "question": "Which route?", "options": [{"label": "Local", "description": "Keeps the session here."}, {"label": "Remote"}], "recommended": 1},
        {"question": "Which targets?", "multi": true, "options": ["Desktop", "Phone"]},
    ]))
    .unwrap();
    let (a, b) = (&q.questions[0], &q.questions[1]);
    assert_eq!((a.id.as_str(), a.text.as_str(), a.multi_select), ("route", "Which route?", false));
    assert_eq!(a.options, [option("Local — Keeps the session here.", "", false), option("Remote", "", true)]);
    assert_eq!((b.id.as_str(), b.text.as_str(), b.multi_select), ("q2", "Which targets?", true), "no id: omp names it q<place>");
    assert_eq!(b.options, [option("Desktop", "", false), option("Phone", "", false)]);
    // a question that takes typed text is a textarea in the form: answered in the terminal, with its neighbours
    assert!(legacy(json!([{"question": "Why?"}, {"question": "Which?", "options": ["a", "b"]}])).is_none());
    assert!(legacy(json!([])).is_none() && legacy(json!([{"id": "x"}])).is_none());
    // omp's own escaping: a label with markup stays text
    let q = legacy(json!([{"id": "r", "question": "Use <b>?", "options": [{"label": "Q&A", "description": "a \"b\""}, "x"]}])).unwrap();
    assert_eq!((q.questions[0].text.as_str(), q.questions[0].options[0].label.as_str()), ("Use <b>?", "Q&A — a \"b\""));
}

#[test]
fn the_older_list_is_answered_by_name() {
    let q = legacy(json!([{"id": "route", "question": "Which route?", "options": ["Local", "Remote"]}])).unwrap();
    let d = json!({"answers": [{"name": "route", "question": "Which route?", "answer": "Remote"}]});
    assert_eq!(omp_state(&q, false, Some(&d)), QuestionState::Answered(Some(vec!["Remote".into()])));
}

/// What omp does not draw as a field is no reason to refuse the form; what it draws as its own row is.
#[test]
fn controls_omp_ignores_and_labels_it_finds_elsewhere() {
    let with = |x: &str| ask(&TWO.replace("</form>", &format!("{x}</form>")));
    for x in [
        r#"<input type="hidden" name="h" value="1">"#,
        r#"<input type="submit" value="Send"><button>Go</button>"#,
        "<script>var a = 1;</script><style>p { color: red }</style>",
    ] {
        assert_eq!(with(x), ask(TWO), "{x}");
    }
    let detached = ask(
        r#"<form><p>Which one?</p><input type="radio" id="a" name="n"> <label for="a">First <i>pick</i></label>
        <input type="radio" id="b" name="n" aria-label="Second pick"> <input type="radio" name="n" value="third"></form>"#,
    )
    .unwrap();
    assert_eq!(detached.questions[0].text, "Which one?");
    let labels: Vec<&str> = detached.questions[0].options.iter().map(|o| o.label.as_str()).collect();
    assert_eq!(labels, ["First pick", "Second pick", "third"]);
    // omp adds no "Other: type your own" row to a group that has an option saying "Other": the keys would wait for it
    let other = |label: &str| ask(&format!(r#"<form><fieldset><legend>Route?</legend><label><input type="radio" name="r"> {label}</label><label><input type="radio" name="r"> Local</label></fieldset></form>"#));
    assert!(other("Other: manual setup").is_none() && other("  other").is_none() && other("Other…").is_none());
    assert!(other("Otherwise").is_some() && other("Another way").is_some());
    // omp does not say how it draws a disabled option
    assert!(with("").is_some() && ask(&TWO.replace("name=\"checks\" value=\"lint\"", "name=\"checks\" value=\"lint\" disabled")).is_none());
}

/// The box in omp's other symbol presets (Ovis fixtures, omp 19.1.0 and 19.4.5).
#[test]
fn the_row_with_the_cursor_in_every_symbol_preset() {
    let row = |s: &str| omp_row(s).unwrap();
    let r = row(include_str!("fixtures/omp/omp-form-19.1.0-ascii-radio-80.txt"));
    assert_eq!((r.text.as_str(), r.mark), ("SQLite:onefile,nonewservice", Some((false, true))), "ascii: `> (o)`");
    let r = row(include_str!("fixtures/omp/omp-form-19.1.0-nerd-checkbox-80.txt"));
    assert_eq!((r.text.as_str(), r.mark), ("Desktop", Some((true, true))), "Nerd Font: a cursor and a ticked box");
    let r = row(include_str!("fixtures/omp/omp-form-19.4.5-legacy-one-checkbox-80.txt"));
    assert_eq!((r.text.as_str(), r.mark), ("Desktop", Some((true, false))));
    let r = row(include_str!("fixtures/omp/omp-form-19.4.5-legacy-wrap-other-46.txt"));
    assert_eq!((r.text.as_str(), r.mark), ("Local", Some((false, false))));
    // the option that says "Other" itself: no "Other: type your own" row is drawn after it
    let r = row(include_str!("fixtures/omp/omp-form-19.4.5-legacy-other-radio-focused-80.txt"));
    assert_eq!((r.text.as_str(), r.mark), ("Other:manualsetup—Configurebyhand.", Some((false, true))));
    assert_eq!(omp_row(include_str!("fixtures/omp/omp-approval-18.13.2-unicode-wide.txt")), None, "an approval is no form");
}

/// Captured from a live omp 19.8.11 (Nerd Font preset, `hc read`), with the call omp logged for each.
#[test]
fn live_omp_19_8_11_forms() {
    let radio = include_str!("fixtures/omp/omp-form-19.8.11-nerd-live-radio.txt");
    let r = omp_row(radio).unwrap();
    assert_eq!((r.text.as_str(), r.mark), ("Red", Some((false, false))));
    let q = ask(r#"<form><fieldset><legend>Which color?</legend><label><input type="radio" name="color" value="r"> Red</label><label><input type="radio" name="color" value="g"> Green</label><label><input type="radio" name="color" value="b"> Blue</label></fieldset></form>"#).unwrap();
    assert_eq!(q.questions[0].options.len(), 3);
    let boxes = include_str!("fixtures/omp/omp-form-19.8.11-nerd-live-checkbox.txt");
    let r = omp_row(boxes).unwrap();
    assert_eq!((r.text.as_str(), r.mark), ("Cheese", Some((true, false))));
}
