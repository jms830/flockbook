//! omp's `ask` (omp 19.8, live): the call holds one HTML form, which omp draws as a box in the terminal. A question is
//! a group of radio buttons or checkboxes that share a `name`. A form with any other control (a text field, a list, a
//! deck of cards) gives no question here: it is answered in the terminal.
//!
//! The box shows one group open at a time, with "❯" on the row the keys act on; the box scrolls, but that row is always
//! whole. So the answer walks the rows from the first to Submit, one key at a time, and before each key the row must be
//! the expected one: its text, its kind (◉ ○ or ☑ ☐) and its mark. Anything else stops it, with nothing submitted.

use super::*;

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

/// The form's radio and checkbox groups, one question each: `id` is the group's `name`, the text its legend, and
/// `header` what the form says before it. A preselected option is `recommended`.
pub fn omp(id: &str, input: &Map<String, Value>) -> Option<QuestionRequest> {
    let mut questions: Vec<Question> = vec![];
    let (mut legend, mut before, mut label) = (None::<String>, String::new(), None::<String>);
    let mut open: Option<(usize, bool)> = None; // the option whose label is being read: its question, its `checked`
    let mut in_legend = false;
    let end = |questions: &mut Vec<Question>, open: &mut Option<(usize, bool)>, label: &mut Option<String>| {
        if let (Some((q, checked)), Some(l)) = (open.take(), label.take()) {
            questions[q].options.push(option(&flat(&l), "", checked));
        }
    };
    for p in pieces(as_str(input.get("html"))?)? {
        match p {
            Piece::Text(t) => match (&mut label, in_legend) {
                (Some(l), _) => l.push_str(&t),
                (None, true) => legend.get_or_insert_with(String::new).push_str(&t),
                (None, false) => before.push_str(&t),
            },
            Piece::Tag(name, at) => match name.as_str() {
                "legend" => {
                    in_legend = true;
                    legend = None;
                }
                "/legend" => in_legend = false,
                "/fieldset" => legend = None,
                "label" => label = Some(String::new()),
                "/label" => end(&mut questions, &mut open, &mut label),
                "input" => {
                    let multi = match at.get("type").map(String::as_str) {
                        Some("radio") => false,
                        Some("checkbox") => true,
                        _ => return None,
                    };
                    let group = at.get("name").filter(|n| !n.is_empty())?;
                    // Only an input inside its label: its text is then known.
                    label.as_ref()?;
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
                    if open.replace((q, at.contains_key("checked"))).is_some() {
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
    // omp gives a group of one checkbox no "Other" row: a yes or no, answered in the terminal.
    if questions.is_empty() || questions.iter().any(|q| q.text.is_empty() || q.options.len() < 2 || q.options.iter().any(|o| o.label.is_empty())) {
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

pub fn omp_row(screen: &str) -> Option<OmpRow> {
    let lines: Vec<&str> = screen.split('\n').collect();
    let top = lines.iter().rposition(|l| trim_ws(l).starts_with("╭─ Ask"))?;
    let mut body = vec![];
    for l in &lines[top + 1..] {
        let l = trim_ws(l);
        if l.starts_with('╰') {
            let at = body.iter().position(|l: &&str| l.trim_start().starts_with('❯'))?;
            if body.iter().skip(at + 1).any(|l| l.trim_start().starts_with('❯')) {
                return None;
            }
            let first = body[at].trim_start().strip_prefix('❯')?.trim_start();
            let mark = match first.chars().next()? {
                '◉' => Some((false, true)),
                '○' => Some((false, false)),
                '☑' => Some((true, true)),
                '☐' => Some((true, false)),
                _ => None,
            };
            let mut text = if mark.is_some() { first.chars().skip(1).collect() } else { first.to_string() };
            // A wrapped row goes on below it, further in than any row starts ("  ○ …").
            for l in &body[at + 1..] {
                if mark.is_none() || l.len() - l.trim_start().len() < 5 || l.trim().is_empty() {
                    break;
                }
                text.push_str(l);
            }
            return Some(OmpRow { text: bare(&text), mark });
        }
        // Without the frame, and the scrollbar ("│", "█") at its right.
        body.push(l.strip_prefix('│')?.strip_suffix('│')?.trim_end().trim_end_matches(['│', '█']).trim_end());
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
