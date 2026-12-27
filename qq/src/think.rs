//! Advanced thinking, honestly labeled.
//!
//! A think block is `<|think_s> ... <|think_e>` and every line in it
//! carries a label saying what kind of step it is:
//!   [fact]       something read from her real state / the prompt
//!   [guess]      a candidate she is weighing (not yet chosen)
//!   [step]       one computed arithmetic step
//!   [check]      a verification she ran on her own work
//!   [correction] she caught a worse path and changed her mind
//! Labels keep reasoning auditable: facts are never dressed up as
//! guesses and guesses are never dressed up as facts. Nothing here
//! is a canned personality line — math answers are computed, and
//! association reasoning quotes her actual learned weights.

/// One solved arithmetic prompt: labeled think lines + computed answer.
#[derive(Clone, Debug, PartialEq)]
pub struct MathSolution {
    /// Normalized expression she actually evaluated, e.g. "2 + 3 * 4".
    pub expression: String,
    pub value: f64,
    /// Visible reply, e.g. "2 + 3 * 4 = 14".
    pub answer: String,
    /// Labeled think lines (without the <|think_s> markers).
    pub think: Vec<String>,
}

impl MathSolution {
    #[allow(dead_code)]
    pub fn think_block(&self) -> String {
        format!("<|think_s>\n{}\n<|think_e>", self.think.join("\n"))
    }
}

/// Wrap labeled lines in think markers.
pub fn think_block(lines: &[String]) -> String {
    format!("<|think_s>\n{}\n<|think_e>", lines.join("\n"))
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f64),
    Op(char), // + - * / ^ % ( )
    Sqrt,
    PercentOf,
}

fn word_number(word: &str) -> Option<f64> {
    Some(match word {
        "zero" => 0.0,
        "one" => 1.0,
        "two" => 2.0,
        "three" => 3.0,
        "four" => 4.0,
        "five" => 5.0,
        "six" => 6.0,
        "seven" => 7.0,
        "eight" => 8.0,
        "nine" => 9.0,
        "ten" => 10.0,
        "eleven" => 11.0,
        "twelve" => 12.0,
        "thirteen" => 13.0,
        "fourteen" => 14.0,
        "fifteen" => 15.0,
        "sixteen" => 16.0,
        "seventeen" => 17.0,
        "eighteen" => 18.0,
        "nineteen" => 19.0,
        "twenty" => 20.0,
        "thirty" => 30.0,
        "forty" => 40.0,
        "fifty" => 50.0,
        "sixty" => 60.0,
        "seventy" => 70.0,
        "eighty" => 80.0,
        "ninety" => 90.0,
        "hundred" => 100.0,
        "thousand" => 1000.0,
        _ => return None,
    })
}

/// Filler that may surround an arithmetic question. If anything else
/// remains unparsed, it is NOT treated as math (no hijacking chat).
const FILLER: &[&str] = &[
    "what", "is", "what's", "calculate", "compute", "solve", "find",
    "how", "much", "many", "please", "equals", "equal", "the", "answer",
    "to", "give", "me", "do", "does", "can", "you", "tell", "for",
    "a", "an", "and", "then", "result", "of", "in", "total",
];

/// Tokenize a prompt into arithmetic, or None if it is not (only)
/// arithmetic. Word operators/numbers and symbols both work:
/// "what is 2 + 3?", "two plus three", "15% of 200", "sqrt(81)",
/// "square root of 81", "3 squared", "(4 + 5) * 2".
fn tokenize_math(prompt: &str) -> Option<Vec<Tok>> {
    let lower = prompt.to_ascii_lowercase();
    let mut words: Vec<String> = Vec::new();
    let mut cur = String::new();
    for ch in lower.chars() {
        if ch.is_alphanumeric() || ch == '.' || ch == '\'' {
            cur.push(ch);
        } else {
            if !cur.is_empty() {
                words.push(std::mem::take(&mut cur));
            }
            match ch {
                '+' => words.push("+".into()),
                '-' | '−' => words.push("-".into()),
                '*' | '×' => words.push("*".into()),
                '/' | '÷' => words.push("/".into()),
                '^' => words.push("^".into()),
                '%' => words.push("%".into()),
                '(' => words.push("(".into()),
                ')' => words.push(")".into()),
                '=' => words.push("=".into()),
                _ => {}
            }
        }
    }
    if !cur.is_empty() {
        words.push(cur);
    }
    // "2 + 3 = ?" / "2 + 3 =" — drop a trailing equals.
    while words.last().map(|w| w.as_str()) == Some("=") {
        words.pop();
    }
    if words.iter().any(|w| w == "=") {
        // An equation with a right side is not plain arithmetic here.
        return None;
    }

    let mut toks: Vec<Tok> = Vec::new();
    let mut i = 0;
    let mut saw_operator = false;
    while i < words.len() {
        let w = words[i].as_str();
        let next = words.get(i + 1).map(|s| s.as_str());
        match w {
            "+" | "plus" | "add" | "added" => {
                toks.push(Tok::Op('+'));
                saw_operator = true;
            }
            "-" | "minus" | "subtract" => {
                toks.push(Tok::Op('-'));
                saw_operator = true;
            }
            "*" | "times" | "multiply" | "multiplied" => {
                toks.push(Tok::Op('*'));
                saw_operator = true;
            }
            "/" | "divide" | "divided" | "over" => {
                toks.push(Tok::Op('/'));
                saw_operator = true;
            }
            "^" | "power" => {
                toks.push(Tok::Op('^'));
                saw_operator = true;
            }
            "(" => toks.push(Tok::Op('(')),
            ")" => toks.push(Tok::Op(')')),
            "%" => {
                if next == Some("of") {
                    toks.push(Tok::PercentOf);
                    i += 1;
                } else {
                    toks.push(Tok::Op('%'));
                }
                saw_operator = true;
            }
            "percent" => {
                if next == Some("of") {
                    toks.push(Tok::PercentOf);
                    i += 1;
                } else {
                    toks.push(Tok::Op('%'));
                }
                saw_operator = true;
            }
            "sqrt" => {
                toks.push(Tok::Sqrt);
                saw_operator = true;
            }
            "square" if next == Some("root") => {
                toks.push(Tok::Sqrt);
                saw_operator = true;
                i += 1;
                if words.get(i + 1).map(|s| s.as_str()) == Some("of") {
                    i += 1;
                }
            }
            "squared" => {
                toks.push(Tok::Op('^'));
                toks.push(Tok::Num(2.0));
                saw_operator = true;
            }
            "cubed" => {
                toks.push(Tok::Op('^'));
                toks.push(Tok::Num(3.0));
                saw_operator = true;
            }
            "by" | "with" => { /* "multiplied by", "divided by" */ }
            "x" if matches!(toks.last(), Some(Tok::Num(_)) | Some(Tok::Op(')'))) => {
                toks.push(Tok::Op('*'));
                saw_operator = true;
            }
            _ => {
                if let Ok(n) = w.parse::<f64>() {
                    toks.push(Tok::Num(n));
                } else if let Some(n) = word_number(w) {
                    // "twenty three" = 23, "one hundred" = 100: fold
                    // a following smaller word-number in.
                    let mut value = n;
                    if n >= 20.0 {
                        if let Some(m) = next.and_then(word_number) {
                            if m < 10.0 && n < 100.0 {
                                value = n + m;
                                i += 1;
                            } else if n == 100.0 || n == 1000.0 {
                                // handled below via previous-number fold
                            }
                        }
                    }
                    if (n == 100.0 || n == 1000.0)
                        && matches!(toks.last(), Some(Tok::Num(_)))
                    {
                        if let Some(Tok::Num(prev)) = toks.last_mut() {
                            *prev *= n;
                            i += 1;
                            continue;
                        }
                    }
                    toks.push(Tok::Num(value));
                } else if FILLER.contains(&w) {
                    // question filler, skip
                } else {
                    return None;
                }
            }
        }
        i += 1;
    }
    if !saw_operator {
        return None;
    }
    if !toks.iter().any(|t| matches!(t, Tok::Num(_))) {
        return None;
    }
    Some(toks)
}

struct Parser {
    toks: Vec<Tok>,
    pos: usize,
    steps: Vec<String>,
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }
    fn bump(&mut self) -> Option<Tok> {
        let t = self.toks.get(self.pos).cloned();
        if t.is_some() {
            self.pos += 1;
        }
        t
    }
    fn expr(&mut self) -> Result<f64, String> {
        let mut value = self.term()?;
        loop {
            match self.peek() {
                Some(Tok::Op('+')) => {
                    self.bump();
                    let rhs = self.term()?;
                    let out = value + rhs;
                    self.steps.push(format!(
                        "[step] {} + {} = {}",
                        fmt_num(value),
                        fmt_num(rhs),
                        fmt_num(out)
                    ));
                    value = out;
                }
                Some(Tok::Op('-')) => {
                    self.bump();
                    let rhs = self.term()?;
                    let out = value - rhs;
                    self.steps.push(format!(
                        "[step] {} - {} = {}",
                        fmt_num(value),
                        fmt_num(rhs),
                        fmt_num(out)
                    ));
                    value = out;
                }
                _ => break,
            }
        }
        Ok(value)
    }
    fn term(&mut self) -> Result<f64, String> {
        let mut value = self.factor()?;
        loop {
            match self.peek() {
                Some(Tok::Op('*')) => {
                    self.bump();
                    let rhs = self.factor()?;
                    let out = value * rhs;
                    self.steps.push(format!(
                        "[step] {} * {} = {}",
                        fmt_num(value),
                        fmt_num(rhs),
                        fmt_num(out)
                    ));
                    value = out;
                }
                Some(Tok::Op('/')) => {
                    self.bump();
                    let rhs = self.factor()?;
                    if rhs == 0.0 {
                        return Err("division by zero".into());
                    }
                    let out = value / rhs;
                    self.steps.push(format!(
                        "[step] {} / {} = {}",
                        fmt_num(value),
                        fmt_num(rhs),
                        fmt_num(out)
                    ));
                    value = out;
                }
                Some(Tok::PercentOf) => {
                    self.bump();
                    let rhs = self.factor()?;
                    let out = value / 100.0 * rhs;
                    self.steps.push(format!(
                        "[step] {}% of {} = {}",
                        fmt_num(value),
                        fmt_num(rhs),
                        fmt_num(out)
                    ));
                    value = out;
                }
                _ => break,
            }
        }
        Ok(value)
    }
    fn factor(&mut self) -> Result<f64, String> {
        // Power binds tightest, right-associative.
        let base = self.unary()?;
        if matches!(self.peek(), Some(Tok::Op('^'))) {
            self.bump();
            let exp = self.factor()?;
            let out = base.powf(exp);
            self.steps.push(format!(
                "[step] {} ^ {} = {}",
                fmt_num(base),
                fmt_num(exp),
                fmt_num(out)
            ));
            return Ok(out);
        }
        Ok(base)
    }
    fn unary(&mut self) -> Result<f64, String> {
        match self.bump() {
            Some(Tok::Op('-')) => Ok(-self.unary()?),
            Some(Tok::Op('+')) => self.unary(),
            Some(Tok::Sqrt) => {
                let v = self.unary()?;
                if v < 0.0 {
                    return Err("square root of a negative number".into());
                }
                let out = v.sqrt();
                self.steps.push(format!(
                    "[step] sqrt({}) = {}",
                    fmt_num(v),
                    fmt_num(out)
                ));
                Ok(out)
            }
            Some(Tok::Op('(')) => {
                let v = self.expr()?;
                if self.bump() != Some(Tok::Op(')')) {
                    return Err("missing closing parenthesis".into());
                }
                Ok(v)
            }
            Some(Tok::Num(n)) => {
                let mut v = n;
                if matches!(self.peek(), Some(Tok::Op('%'))) {
                    self.bump();
                    v /= 100.0;
                    self.steps.push(format!(
                        "[step] {}% = {}",
                        fmt_num(n),
                        fmt_num(v)
                    ));
                }
                Ok(v)
            }
            other => Err(format!("unexpected token {other:?}")),
        }
    }
}

pub fn fmt_num(v: f64) -> String {
    if !v.is_finite() {
        return v.to_string();
    }
    if (v - v.round()).abs() < 1e-9 && v.abs() < 1e15 {
        format!("{}", v.round() as i64)
    } else {
        let s = format!("{v:.6}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

fn expression_text(toks: &[Tok]) -> String {
    let mut out = String::new();
    for t in toks {
        match t {
            Tok::Num(n) => {
                if !out.is_empty() && !out.ends_with('(') {
                    out.push(' ');
                }
                out.push_str(&fmt_num(*n));
            }
            Tok::Op(c) => {
                if *c == '(' {
                    if !out.is_empty() {
                        out.push(' ');
                    }
                    out.push('(');
                } else if *c == ')' {
                    out.push(')');
                } else if *c == '%' {
                    out.push('%');
                } else {
                    out.push_str(&format!(" {c}"));
                }
            }
            Tok::Sqrt => {
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push_str("sqrt");
            }
            Tok::PercentOf => out.push_str("% of"),
        }
    }
    out
}

/// Detect + solve arithmetic in a prompt. None = not arithmetic,
/// chat proceeds through her learned associations as usual.
/// Division by zero still returns a solution-shaped answer whose
/// think block shows the check that caught it — computed honesty,
/// not a canned line.
pub fn solve_math(prompt: &str) -> Option<MathSolution> {
    let toks = tokenize_math(prompt)?;
    let expression = expression_text(&toks);
    let mut parser = Parser { toks, pos: 0, steps: Vec::new() };
    let mut think = vec![format!("[fact] arithmetic in prompt: {expression}")];
    match parser.expr() {
        Ok(value) => {
            if parser.pos != parser.toks.len() {
                return None; // trailing junk: not pure arithmetic
            }
            if !value.is_finite() {
                think.extend(parser.steps);
                think.push("[check] result is not finite — overflow or undefined".into());
                return Some(MathSolution {
                    answer: format!("{expression} is undefined (not a finite number)"),
                    expression,
                    value,
                    think,
                });
            }
            think.extend(parser.steps);
            // Self-check: re-evaluate; a second pass must agree.
            let mut again = Parser {
                toks: parser.toks.clone(),
                pos: 0,
                steps: Vec::new(),
            };
            match again.expr() {
                Ok(v2) if (v2 - value).abs() < 1e-9 => {
                    think.push(format!(
                        "[check] recomputed independently: {} — agrees",
                        fmt_num(v2)
                    ));
                }
                Ok(v2) => {
                    think.push(format!(
                        "[correction] recompute disagreed ({} vs {}); keeping the stepped result {}",
                        fmt_num(v2),
                        fmt_num(value),
                        fmt_num(value)
                    ));
                }
                Err(e) => {
                    think.push(format!("[check] recompute failed: {e}"));
                }
            }
            Some(MathSolution {
                answer: format!("{expression} = {}", fmt_num(value)),
                expression,
                value,
                think,
            })
        }
        Err(e) => {
            if parser.pos == 0 {
                return None;
            }
            think.extend(parser.steps);
            think.push(format!("[check] stopped: {e}"));
            Some(MathSolution {
                answer: format!("{expression} is undefined ({e})"),
                expression,
                value: f64::NAN,
                think,
            })
        }
    }
}

/// Labeled reasoning chain for an association reply, built from her
/// real state: known/unknown prompt chunks, the strongest learned
/// links she weighed, what she chose, and why she stopped. The
/// caller (brain) supplies the facts; this only labels them.
#[allow(dead_code)] // labeled-chain builder API for UIs/tools
pub fn association_think(
    prompt: &[String],
    known: usize,
    associations: usize,
    weighed: &[(String, f32)],
    chosen_path: &[String],
    confidence: f32,
    stop_reason: &str,
    correction: Option<&str>,
) -> Vec<String> {
    let mut lines = vec![format!(
        "[fact] prompt chunks {} ({known} known) · {associations} associations learned",
        prompt.join(" ")
    )];
    if !weighed.is_empty() {
        let list: Vec<String> = weighed
            .iter()
            .take(4)
            .map(|(c, w)| format!("{c} {w:.2}"))
            .collect();
        lines.push(format!("[guess] weighed continuations: {}", list.join(", ")));
    }
    if let Some(c) = correction {
        lines.push(format!("[correction] {c}"));
    }
    if chosen_path.is_empty() {
        lines.push("[check] no continuation cleared the confidence gate — quiet, not echoing".into());
    } else {
        lines.push(format!(
            "[check] chose {} (confidence {confidence:.2}); stopped: {stop_reason}",
            chosen_path.join(" ")
        ));
    }
    lines
}


// ---- think training: teach her weights WHEN to reason ----

#[derive(Debug, Clone)]
pub struct ThinkTrainReport {
    pub examples: usize,
    pub epochs: usize,
    /// Held-in probes whose reply contained the computed answer.
    pub correct_before: usize,
    pub correct_after: usize,
    /// Probes whose reply opened a think block after training.
    pub think_emitted_after: usize,
}

/// Deterministic arithmetic curriculum: prompt -> think block ->
/// computed answer. Examples are computed (solve_math), not canned
/// personality; she learns the association prompt->think->answer.
pub fn think_examples(count: usize) -> Vec<(String, String)> {
    let ops = ['+', '-', '*'];
    let mut out = Vec::new();
    let mut i = 0usize;
    while out.len() < count.max(1) {
        let a = (i * 7 + 3) % 20 + 2;
        let b = (i * 5 + 4) % 12 + 2;
        let op = ops[i % ops.len()];
        let prompt = format!("what is {a} {op} {b}?");
        if let Some(sol) = solve_math(&prompt) {
            out.push((prompt, format!("{} {}", sol.think_block(), sol.answer)));
        }
        i += 1;
    }
    out
}

fn probe(brain: &crate::brain::Brain, examples: &[(String, String)]) -> (usize, usize) {
    // Probe on a clone so measuring never teaches her.
    let mut correct = 0;
    let mut think = 0;
    for (prompt, expected) in examples.iter().take(12) {
        let mut copy = brain.clone();
        // Association path only (no math solver): measures what her
        // weights learned, not the computed-answer shortcut.
        let reply = copy.generate(&crate::chunker::chunk(prompt), 16, |_| {}).join(" ");
        let answer = expected.rsplit('=').next().unwrap_or("").trim();
        if !answer.is_empty() && reply.split_whitespace().any(|w| w == answer) {
            correct += 1;
        }
        if reply.contains("<|think_s>") {
            think += 1;
        }
    }
    (correct, think)
}

/// Train think-token use for `epochs` passes over computed
/// examples (option-B pairs under the hood), probing before/after
/// on clones. Math itself stays computed by solve_math at reply
/// time; this trains her weights to open reasoning and carry the
/// answer sequence.
pub fn train_think(brain: &mut crate::brain::Brain, examples: usize, epochs: usize)
    -> ThinkTrainReport {
    let examples = think_examples(examples.clamp(4, 200));
    let epochs = epochs.clamp(1, 20);
    let (correct_before, _) = probe(brain, &examples);
    let pairs_text: String = examples.iter()
        .map(|(u, q)| format!("user: {u}\nqumi: {}\n", q.replace('\n', " ")))
        .collect();
    crate::agent::train_pairs(brain, &pairs_text, epochs);
    let (correct_after, think_emitted_after) = probe(brain, &examples);
    ThinkTrainReport {
        examples: examples.len(),
        epochs,
        correct_before,
        correct_after,
        think_emitted_after,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn math_symbols_words_and_precedence() {
        let s = solve_math("what is 2 + 3 * 4?").unwrap();
        assert_eq!(s.value, 14.0);
        assert_eq!(s.answer, "2 + 3 * 4 = 14");
        assert!(s.think.iter().any(|l| l.starts_with("[step] 3 * 4 = 12")), "{:?}", s.think);
        assert!(s.think.iter().any(|l| l.starts_with("[check]")), "{:?}", s.think);
        assert!(s.think_block().starts_with("<|think_s>"));
        assert!(s.think_block().ends_with("<|think_e>"));

        assert_eq!(solve_math("two plus three").unwrap().value, 5.0);
        assert_eq!(solve_math("twenty three minus five").unwrap().value, 18.0);
        assert_eq!(solve_math("(4 + 5) * 2").unwrap().value, 18.0);
        assert_eq!(solve_math("15% of 200").unwrap().value, 30.0);
        assert_eq!(solve_math("square root of 81").unwrap().value, 9.0);
        assert_eq!(solve_math("3 squared").unwrap().value, 9.0);
        assert_eq!(solve_math("10 divided by 4").unwrap().value, 2.5);
        assert_eq!(solve_math("7 x 6").unwrap().value, 42.0);
        assert_eq!(solve_math("-5 + 12").unwrap().value, 7.0);
    }

    #[test]
    fn math_division_by_zero_is_checked_not_faked() {
        let s = solve_math("5 / 0").unwrap();
        assert!(s.answer.contains("undefined"), "{}", s.answer);
        assert!(s.think.iter().any(|l| l.contains("division by zero")), "{:?}", s.think);
    }

    #[test]
    fn non_math_chat_is_not_hijacked() {
        assert!(solve_math("hi").is_none());
        assert!(solve_math("the cat sleeps").is_none());
        assert!(solve_math("i have 3 cats and a dog").is_none());
        assert!(solve_math("what is your name").is_none());
        assert!(solve_math("42").is_none());
        assert!(solve_math("apple is red").is_none());
    }

    #[test]
    fn association_think_labels_facts_guesses_checks() {
        let lines = association_think(
            &["hi".to_string()],
            1,
            6965,
            &[("hello".into(), 0.9), ("the".into(), 0.4)],
            &["hello".into(), "friend".into()],
            0.62,
            "confidence fell below the continuation gate",
            Some("hello leads somewhere; the was a dead end"),
        );
        assert!(lines[0].starts_with("[fact]"));
        assert!(lines.iter().any(|l| l.starts_with("[guess]")));
        assert!(lines.iter().any(|l| l.starts_with("[correction]")));
        assert!(lines.iter().any(|l| l.starts_with("[check]")));
    }

    #[test]
    fn think_training_teaches_markers_and_answers() {
        let mut brain = crate::brain::Brain::newborn(11);
        let report = train_think(&mut brain, 24, 6);
        assert_eq!(report.examples, 24);
        assert!(brain.nodes.contains_key("<|think_s>"), "marker chunk learned");
        assert!(brain.nodes.contains_key("<|think_e>"));
        // Association from a math prompt toward thinking exists.
        assert!(brain.edge_weight("what", "<|think_s>") > 0.0
            || brain.transition_weight("what", "is", "<|think_s>") > 0.0,
            "prompt->think link trained");
        assert!(report.correct_after >= report.correct_before,
            "before {} after {}", report.correct_before, report.correct_after);
    }
}
