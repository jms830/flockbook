//! omp's `ask` (omp 19.8, live): the call holds one HTML form, which omp draws as a box in the terminal. A question is
//! a group of radio buttons or checkboxes that share a `name`. A form with any other control (a text field, a list, a
//! deck of cards) gives no question here: it is answered in the terminal.
//!
//! The box shows one group open at a time, with "❯" on the row the keys act on; the box scrolls, but that row is always
//! whole. So the answer walks the rows from the first to Submit, one key at a time, and before each key the row must be
//! the expected one: its text, its kind (◉ ○ or ☑ ☐) and its mark. Anything else stops it, with nothing submitted.
//!
//! omp's form rules (which controls it draws, how it labels an option, when it adds its own "Other" row, the older
//! `questions` list it rebuilds as a form) and its symbol presets follow Ovis (https://github.com/ovis-sh/ovis, MIT,
//! Copyright (c) 2026 devswha: `apps/host/dialogs/omp-form.ts`, `omp-form-html.ts`), checked against omp 19.8.11's own
//! source. See THIRD_PARTY_NOTICES.md.

use super::*;
use std::collections::HashSet;

/// A piece of the form: a tag in lower case with its attributes ("/label" for an end), or text.
enum Piece {
    Tag(String, HashMap<String, String>),
    Text(String),
}

fn unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.into();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest.char_indices().take(12).find(|(_, c)| *c == ';').map(|(j, _)| j);
        let ch = end.and_then(|j| match &rest[1..j] {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            n => {
                let n = n.strip_prefix('#')?;
                let code = match n.strip_prefix(['x', 'X']) {
                    Some(h) => u32::from_str_radix(h, 16).ok()?,
                    None => n.parse().ok()?,
                };
                char::from_u32(code)
            }
        });
        match (ch, end) {
            (Some(c), Some(j)) => {
                out.push(c);
                rest = &rest[j + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// None when a tag never ends.
fn pieces(html: &str) -> Option<Vec<Piece>> {
    let mut out = vec![];
    let mut rest = html;
    while let Some(i) = rest.find('<') {
        if i > 0 {
            out.push(Piece::Text(unescape(&rest[..i])));
        }
        rest = &rest[i..];
        if rest.starts_with("<!--") {
            rest = &rest[rest.find("-->")? + 3..];
            continue;
        }
        // The ">" that ends the tag is outside its quotes.
        let mut quote = None;
        let end = rest.char_indices().find_map(|(j, c)| {
            match (quote, c) {
                (Some(q), c) if q == c => quote = None,
                (None, '"' | '\'') => quote = Some(c),
                (None, '>') => return Some(j),
                _ => {}
            }
            None
        })?;
        let tag = rest[1..end].trim_end_matches('/');
        let (name, attrs) = tag.split_once(char::is_whitespace).unwrap_or((tag, ""));
        out.push(Piece::Tag(name.to_ascii_lowercase(), attributes(attrs)));
        rest = &rest[end + 1..];
    }
    if !rest.is_empty() {
        out.push(Piece::Text(unescape(rest)));
    }
    Some(out)
}

re!(attr_re, r#"([A-Za-z_:][-A-Za-z0-9_:.]*)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'>]+)))?"#);

fn attributes(s: &str) -> HashMap<String, String> {
    attr_re()
        .captures_iter(s)
        .map(|m| (m[1].to_ascii_lowercase(), unescape(m.get(2).or(m.get(3)).or(m.get(4)).map_or("", |v| v.as_str()))))
        .collect()
}

/// The question list omp took before it asked for a form, rebuilt as the form omp rebuilds from it (`legacyQuestionsHtml`,
/// tools/ask.ts): a fieldset per question, a radio or checkbox per option labelled "label — description", the
/// `recommended` one checked. A question without options is a textarea, which no key answers here.
fn legacy_html(questions: &Value) -> Option<String> {
    fn esc(s: &str) -> String {
        s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#x27;")
    }
    let list = questions.as_array().filter(|l| !l.is_empty())?;
    let mut out = String::from("<form>");
    for (n, item) in list.iter().enumerate() {
        let item = item.as_object()?;
        let question = as_str(item.get("question"))?;
        let name = esc(&as_str(item.get("id")).filter(|i| !i.is_empty()).map_or_else(|| format!("q{}", n + 1), String::from));
        let kind = if item.get("multi") == Some(&Value::Bool(true)) { "checkbox" } else { "radio" };
        let options = item.get("options").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
        out.push_str(&format!("<fieldset><legend>{}</legend>", esc(question)));
        if options.is_empty() {
            out.push_str(&format!("<textarea name=\"{name}\"></textarea>"));
        }
        for (i, option) in options.iter().enumerate() {
            let (label, description) = match option.as_object() {
                Some(o) => (as_str(o.get("label"))?, as_str(o.get("description"))),
                None => (option.as_str()?, None),
            };
            let checked = if item.get("recommended").and_then(Value::as_u64) == Some(i as u64) { " checked" } else { "" };
            let more = description.map(|d| format!(" — {}", esc(d))).unwrap_or_default();
            out.push_str(&format!("<label><input type=\"{kind}\" name=\"{name}\" value=\"{}\"{checked}> {}{more}</label>", esc(label), esc(label)));
        }
        out.push_str("</fieldset>");
    }
    out.push_str("</form>");
    Some(out)
}

/// The labels `<label for="id">` gives the controls outside them (omp reads the first label of an id), as the position
/// of the label's tag and the text: omp draws such a label's text nowhere else.
fn detached_labels(ps: &[Piece]) -> (HashSet<usize>, HashMap<String, String>) {
    let ids: HashSet<&str> = ps
        .iter()
        .filter_map(|p| match p {
            Piece::Tag(n, at) if matches!(n.as_str(), "input" | "select" | "textarea") => at.get("id").map(String::as_str),
            _ => None,
        })
        .collect();
    let (mut at_tags, mut texts) = (HashSet::new(), HashMap::<String, String>::new());
    // the label being read: its tag, its `for`, its text, whether it holds a control
    let mut open: Option<(usize, Option<&String>, String, bool)> = None;
    for (i, p) in ps.iter().enumerate() {
        match p {
            Piece::Tag(n, a) if n == "label" => open = Some((i, a.get("for"), String::new(), false)),
            Piece::Tag(n, _) if matches!(n.as_str(), "input" | "select" | "textarea") => {
                if let Some(o) = &mut open {
                    o.3 = true;
                }
            }
            Piece::Tag(n, _) if n == "/label" => {
                if let Some((tag, Some(f), text, false)) = open.take() {
                    if ids.contains(f.as_str()) && !texts.contains_key(f) {
                        texts.insert(f.clone(), flat(&text));
                        at_tags.insert(tag);
                    }
                }
            }
            Piece::Text(t) => {
                if let Some(o) = &mut open {
                    o.2.push_str(t);
                }
            }
            _ => {}
        }
    }
    (at_tags, texts)
}

/// Elements omp's parser skips with what is in them (pi-tui html-form/parse.ts).
const SKIPPED: [&str; 8] = ["button", "head", "iframe", "noscript", "script", "style", "template", "title"];

/// omp adds its own "Other" row to a group unless one of its labels starts with the word itself (parse.ts).
fn says_other(label: &str) -> bool {
    let l = label.trim_start().to_lowercase();
    l.strip_prefix("other").is_some_and(|rest| !rest.chars().next().is_some_and(|c| c.is_alphanumeric() || c == '_'))
}

/// The form's radio and checkbox groups, one question each: `id` is the group's `name`, the text its legend, and
/// `header` what the form says before it. A preselected option is `recommended`. An option is labelled as omp labels
/// it: the text of the `<label>` around it, else the `<label for>` that names it, else its `aria-label` or `title`,
/// else its value or name. A call that carries the older `questions` list is read as the form omp makes of it.
pub fn omp(id: &str, input: &Map<String, Value>) -> Option<QuestionRequest> {
    let html = match as_str(input.get("html")) {
        Some(h) => h.to_string(),
        None => legacy_html(input.get("questions")?)?,
    };
    let mut questions: Vec<Question> = vec![];
    let (mut legend, mut before, mut label) = (None::<String>, String::new(), None::<String>);
    // the option whose label is being read: its question, its `checked`, the label it has without the text around it
    let mut open: Option<(usize, bool, String)> = None;
    let mut in_legend = false;
    let (mut skip, mut swallow) = (0usize, false);
    let end = |questions: &mut Vec<Question>, open: &mut Option<(usize, bool, String)>, label: &mut Option<String>| {
        if let (Some((q, checked, fallback)), Some(l)) = (open.take(), label.take()) {
            let text = flat(&l);
            questions[q].options.push(option(if text.is_empty() { &fallback } else { &text }, "", checked));
        }
    };
    let ps = pieces(&html)?;
    let (detached, for_labels) = detached_labels(&ps);
    for (at_piece, p) in ps.into_iter().enumerate() {
        match p {
            Piece::Text(_) if skip > 0 || swallow => {}
            Piece::Text(t) => match (&mut label, in_legend) {
                (Some(l), _) => l.push_str(&t),
                (None, true) => legend.get_or_insert_with(String::new).push_str(&t),
                (None, false) => before.push_str(&t),
            },
            Piece::Tag(name, at) => match name.as_str() {
                n if SKIPPED.contains(&n) => skip += 1,
                n if n.strip_prefix('/').is_some_and(|n| SKIPPED.contains(&n)) => skip = skip.saturating_sub(1),
                _ if skip > 0 => {}
                "legend" => {
                    in_legend = true;
                    legend = None;
                }
                "/legend" => in_legend = false,
                "/fieldset" => legend = None,
                "label" if detached.contains(&at_piece) => swallow = true,
                "/label" if swallow => swallow = false,
                "label" => label = Some(String::new()),
                "/label" => end(&mut questions, &mut open, &mut label),
                "input" => {
                    let multi = match at.get("type").map(|t| t.to_ascii_lowercase()).as_deref() {
                        // omp draws none of these as a field
                        Some("submit" | "button" | "reset" | "image" | "file" | "hidden") => continue,
                        Some("radio") => false,
                        Some("checkbox") => true,
                        _ => return None,
                    };
                    // How omp draws a disabled option is not known here.
                    if at.contains_key("disabled") {
                        return None;
                    }
                    let group = at.get("name").filter(|n| !n.is_empty())?;
                    let named = at
                        .get("id")
                        .and_then(|i| for_labels.get(i))
                        .filter(|t| !t.is_empty())
                        .cloned()
                        .or_else(|| at.get("aria-label").or(at.get("title")).map(|t| flat(t)).filter(|t| !t.is_empty()))
                        .unwrap_or_else(|| flat(at.get("value").unwrap_or(group)));
                    let q = match questions.iter().position(|q| q.id == *group) {
                        Some(q) if q + 1 == questions.len() && questions[q].multi_select == multi => q,
                        Some(_) => return None, // the group goes on after another one
                        None => {
                            let said = flat(&std::mem::take(&mut before));
                            let text = legend.as_deref().map(flat).filter(|l| !l.is_empty());
                            let (header, text) = match text {
                                Some(t) => (said, t),
                                None => (String::new(), said),
                            };
                            questions.push(new_question(Some(group), &header, &text, vec![], multi));
                            questions.len() - 1
                        }
                    };
                    let checked = at.contains_key("checked");
                    if label.is_none() {
                        questions[q].options.push(option(&named, "", checked));
                    } else if open.replace((q, checked, named)).is_some() {
                        return None;
                    }
                }
                "select" | "textarea" | "booldeck" | "card" => return None,
                // A block ends a line of the text before the questions.
                "br" | "/p" | "/li" | "/tr" | "/pre" | "/h1" | "/h2" | "/h3" | "/h4" | "/td" | "/th" => match &mut label {
                    Some(l) => l.push(' '),
                    None => before.push(' '),
                },
                _ => {}
            },
        }
    }
    // omp gives a group of one checkbox no "Other" row: a yes or no, answered in the terminal. It gives none either to a
    // group with an option that says "Other" itself, and the keys below walk to an "Other: type your own" row.
    if questions.is_empty()
        || questions.iter().any(|q| q.text.is_empty() || q.options.len() < 2 || q.options.iter().any(|o| o.label.is_empty() || says_other(&o.label)))
    {
        return None;
    }
    Some(new_request(id, "omp", Delivery::Picker, questions))
}

/// The result's `details.answers`: `[{name, question, answer}]`. None there: closed without an answer.
pub fn omp_state(q: &QuestionRequest, is_error: bool, details: Option<&Value>) -> QuestionState {
    let list = details.and_then(Value::as_object).and_then(|d| as_objects(d.get("answers")));
    let Some(list) = list.filter(|l| !is_error && !l.is_empty()) else { return QuestionState::Declined };
    let answer = |name: &str| {
        let a = list.iter().find(|a| as_str(a.get("name")) == Some(name))?.get("answer")?;
        Some(match a {
            Value::String(s) => s.strip_prefix("Other: ").unwrap_or(s).to_string(),
            Value::Array(v) => v.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", "),
            other => other.to_string(),
        })
    };
    answered(q.questions.iter().map(|x| answer(&x.id)).collect())
}

/// The row with the "❯": its text with all whitespace dropped, and its mark (None: a row without one, "Submit").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OmpRow {
    pub text: String,
    /// (a checkbox, on)
    pub mark: Option<(bool, bool)>,
}

/// omp draws its marks in the user's symbol preset: unicode, Nerd Font, or ascii (`(o)`, `[x]`).
const MARKS: [(&str, (bool, bool)); 12] = [
    ("◉", (false, true)),
    ("○", (false, false)),
    ("☑", (true, true)),
    ("☐", (true, false)),
    ("\u{f192}", (false, true)),
    ("\u{f10c}", (false, false)),
    ("\u{f14a}", (true, true)),
    ("\u{f096}", (true, false)),
    ("(o)", (false, true)),
    ("( )", (false, false)),
    ("[x]", (true, true)),
    ("[ ]", (true, false)),
];

/// The cursor omp draws in front of the row the keys act on, in the same presets.
const CURSORS: [&str; 3] = ["❯", "\u{f054}", ">"];

/// The inside of a box row: omp's frame is `│` or, in the ascii preset, `|`; a scrollbar may follow the text.
fn frame(l: &str) -> Option<&str> {
    let l = l.strip_prefix(['│', '|'])?.strip_suffix(['│', '|'])?;
    Some(l.trim_end().trim_end_matches(['│', '█', '|']).trim_end())
}

/// The cursor at the start of a row (a cursor is followed by a space), and what comes after it.
fn cursor_row(l: &str) -> Option<&str> {
    let l = l.trim_start();
    CURSORS.iter().find_map(|c| l.strip_prefix(c)?.strip_prefix(' ')).map(str::trim_start)
}

pub fn omp_row(screen: &str) -> Option<OmpRow> {
    let lines: Vec<&str> = screen.split('\n').collect();
    let top = lines.iter().rposition(|l| {
        let l = trim_ws(l);
        l.starts_with("╭─ Ask") || l.starts_with("+- Ask")
    })?;
    let mut body = vec![];
    for l in &lines[top + 1..] {
        let l = trim_ws(l);
        if l.starts_with('╰') || (l.starts_with("+-") && l.ends_with('+')) {
            let at = body.iter().position(|l: &&str| cursor_row(l).is_some())?;
            if body.iter().skip(at + 1).any(|l| cursor_row(l).is_some()) {
                return None;
            }
            let first = cursor_row(body[at])?;
            let mark = MARKS.iter().find(|(m, _)| first.starts_with(m));
            let mut text: String = match mark {
                Some((m, _)) => first[m.len()..].to_string(),
                None => first.to_string(),
            };
            // A wrapped row goes on below it, further in than any row starts ("  ○ …").
            for l in &body[at + 1..] {
                if mark.is_none() || l.len() - l.trim_start().len() < 5 || l.trim().is_empty() {
                    break;
                }
                text.push_str(l);
            }
            return Some(OmpRow { text: bare(&text), mark: mark.map(|(_, m)| *m) });
        }
        // Without the frame, and the scrollbar at its right.
        body.push(frame(l)?);
    }
    None
}

/// What cannot be answered with keys, said before any key goes out.
fn omp_check(q: &QuestionRequest, answers: &[QuestionAnswer]) -> Result<(), HerdrError> {
    if answers.len() != q.questions.len() {
        return Err(unsupported(format!("{} answers for {} questions", answers.len(), q.questions.len())));
    }
    for (k, (x, a)) in q.questions.iter().zip(answers).enumerate() {
        let n = k + 1;
        if a.picks.iter().any(|&p| p >= x.options.len()) {
            return Err(unsupported(format!("question {n}: option out of range")));
        }
        if a.picks.is_empty() && other_text(a).is_none() {
            return Err(unsupported(format!("question {n}: no answer")));
        }
        if !x.multi_select && a.picks.len() > 1 {
            return Err(unsupported(format!("question {n}: one choice only")));
        }
        if other_text(a).is_some_and(|t| t.chars().any(|c| is_newline(c) || is_control(c))) {
            return Err(unsupported(format!("question {n}: a line break or control character in the text")));
        }
        // Two alike next to each other: a key that did nothing could not be told from one that moved.
        if x.options.windows(2).any(|w| bare(&w[0].label) == bare(&w[1].label)) {
            return Err(unsupported(format!("question {n}: two options look the same")));
        }
    }
    Ok(())
}

pub(super) fn omp_answer<S: PaneScreen + ?Sized>(
    screen: &S,
    pane_id: &str,
    q: &QuestionRequest,
    answers: &[QuestionAnswer],
    gate: Option<&KeyGate>,
) -> Result<(), HerdrError> {
    omp_check(q, answers)?;
    if let Some(bad) = answers.iter().filter_map(other_text).find(|t| !screen.can_type(t)) {
        return Err(unsupported(format!("the typed answer has characters Herdr cannot type yet ({bad}): answer in the terminal")));
    }
    let row_is = |s: &str, text: &str, mark: Option<(bool, bool)>| omp_row(s).is_some_and(|r| r.text == text && r.mark == mark);
    // The row of option `text` of a question, whatever its mark.
    let on_row = |s: &str, text: &str, multi: bool| omp_row(s).is_some_and(|r| r.text == text && r.mark.is_some_and(|m| m.0 == multi));
    let first = (bare(&q.questions[0].options[0].label), q.questions[0].multi_select);
    let known: BTreeSet<String> = q.questions.iter().flat_map(|x| x.options.iter().map(|o| bare(&o.label))).collect();
    let ours = |s: &str| omp_row(s).is_some_and(|r| known.contains(&r.text) || r.text.starts_with("Other:") || r.text == "Submit");
    if !ours(&screen.visible_text(pane_id)?) {
        return Err(not_on_screen());
    }
    let mut sent = false;
    let up = |n: usize| vec!["Up".to_string(); n];
    // To the first row: "Up" there does nothing, and changes no answer anywhere. The keys that are left prove it:
    // the row is the first one, and one more "Up" leaves it so.
    let rows: usize = q.questions.iter().map(|x| x.options.len() + 1).sum::<usize>() + 1;
    answer_keys(screen, &up(rows), gate, pane_id, &ours, &mut sent)?;
    let at_first = |s: &str| on_row(s, &first.0, first.1);
    if !wait_screen(screen, pane_id, 1500, at_first)? {
        return Err(stuck("the first question"));
    }
    for (x, a) in q.questions.iter().zip(answers) {
        let other = other_text(a);
        for (i, o) in x.options.iter().enumerate() {
            let text = bare(&o.label);
            if !wait_screen(screen, pane_id, 2000, |s| on_row(s, &text, x.multi_select))? {
                return Err(stuck(o.label.clone()));
            }
            let is_on = omp_row(&screen.visible_text(pane_id)?).and_then(|r| r.mark).is_some_and(|m| m.1);
            let want = a.picks.contains(&i) && (x.multi_select || other.is_none());
            // One choice: picking another option, or typing in "Other", clears this one.
            if want != is_on && (want || x.multi_select) {
                let now = (x.multi_select, is_on);
                answer_keys(screen, &["Space".to_string()], gate, pane_id, &|s| row_is(s, &text, Some(now)), &mut sent)?;
                if !wait_screen(screen, pane_id, 2000, |s| row_is(s, &text, Some((x.multi_select, want))))? {
                    return Err(stuck(o.label.clone()));
                }
            }
            answer_keys(screen, &["Down".to_string()], gate, pane_id, &|s| on_row(s, &text, x.multi_select), &mut sent)?;
        }
        // "Other: type your own" is empty; the person's own text there would become part of the answer.
        let empty = bare("Other: type your own");
        if !wait_screen(screen, pane_id, 2000, |s| row_is(s, &empty, Some((x.multi_select, false))))? {
            return Err(stuck("Other"));
        }
        let mut now = (empty, (x.multi_select, false));
        if let Some(t) = other {
            answer_gated(screen, gate, pane_id, &|s| row_is(s, &now.0, Some(now.1)), sent)?;
            screen.send_keys(t.as_bytes(), pane_id)?; // typed as is: no Enter
            now = (bare(&format!("Other: {t}")), (x.multi_select, true));
            if !wait_screen(screen, pane_id, 3000, |s| row_is(s, &now.0, Some(now.1)))? {
                return Err(stuck("your own answer"));
            }
        }
        answer_keys(screen, &["Down".to_string()], gate, pane_id, &|s| row_is(s, &now.0, Some(now.1)), &mut sent)?;
    }
    if !wait_screen(screen, pane_id, 2000, |s| row_is(s, "Submit", None))? {
        return Err(stuck("Submit"));
    }
    answer_keys(screen, &["Enter".to_string()], gate, pane_id, &|s| row_is(s, "Submit", None), &mut sent)?;
    if !wait_screen(screen, pane_id, 5000, |s| omp_row(s).is_none())? {
        return Err(HerdrError::Question(QuestionFailure::StillOnScreen));
    }
    Ok(())
}
