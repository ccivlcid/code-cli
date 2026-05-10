#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PendingDecision {
    pub(crate) question: String,
    pub(crate) options: Vec<DecisionOption>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DecisionOption {
    pub(crate) key: String,
    pub(crate) label: String,
}

pub(crate) fn update_pending_decision(app: &mut crate::App, assistant_text: &str) {
    app.pending_decision = extract_pending_decision(assistant_text);
}

pub(crate) fn resolve_pending_decision_input(app: &mut crate::App, input: &str) -> String {
    let Some(decision) = app.pending_decision.as_ref() else {
        return input.to_string();
    };
    let Some(option) = match_decision_reply(decision, input) else {
        return input.to_string();
    };
    let expanded = format!(
        "Pinned context update:\n\
         The user is answering the previous selection question. Persist this \
         decision for subsequent turns unless the user explicitly changes it.\n\n\
         Previous question:\n{}\n\n\
         Selected option:\n[{}] {}\n\n\
         User reply:\n{}\n\n\
         Continue with the selected option as the intended direction.",
        decision.question,
        option.key,
        option.label,
        input.trim()
    );
    app.pending_decision = None;
    expanded
}

fn extract_pending_decision(text: &str) -> Option<PendingDecision> {
    let recent = recent_lines(text, 80);
    let mut options = Vec::new();
    for line in &recent {
        if let Some(option) = parse_option_line(line)
            && !options.iter().any(|o: &DecisionOption| o.key == option.key)
        {
            options.push(option);
        }
    }
    if options.len() < 2 {
        return None;
    }
    Some(PendingDecision {
        question: decision_question(&recent),
        options,
    })
}

fn recent_lines(text: &str, max_lines: usize) -> Vec<String> {
    let mut lines = text
        .lines()
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty())
        .rev()
        .take(max_lines)
        .collect::<Vec<_>>();
    lines.reverse();
    lines
}

fn parse_option_line(line: &str) -> Option<DecisionOption> {
    let cleaned = line
        .trim_start_matches(['-', '*', '\u{2022}', '\u{25CF}', '\u{25CB}', '\u{00B7}'])
        .trim();
    parse_bracket_option(cleaned)
        .or_else(|| parse_numbered_option(cleaned))
        .or_else(|| parse_letter_option(cleaned))
        .or_else(|| parse_track_option(cleaned))
}

fn parse_bracket_option(line: &str) -> Option<DecisionOption> {
    let rest = line.strip_prefix('[')?;
    let (key, label) = rest.split_once(']')?;
    option(key, label)
}

fn parse_numbered_option(line: &str) -> Option<DecisionOption> {
    let mut chars = line.char_indices();
    let mut end = 0;
    for (idx, ch) in &mut chars {
        if ch.is_ascii_digit() {
            end = idx + ch.len_utf8();
        } else {
            break;
        }
    }
    if end == 0 {
        return None;
    }
    let key = &line[..end];
    let rest = line[end..].trim_start();
    let label = rest
        .strip_prefix('.')
        .or_else(|| rest.strip_prefix(')'))?
        .trim();
    option(key, label)
}

fn parse_letter_option(line: &str) -> Option<DecisionOption> {
    let mut chars = line.chars();
    let key = chars.next()?;
    if !key.is_ascii_alphabetic() {
        return None;
    }
    let rest = chars.as_str().trim_start();
    let label = rest
        .strip_prefix('.')
        .or_else(|| rest.strip_prefix(')'))
        .or_else(|| rest.strip_prefix(':'))?
        .trim();
    option(&key.to_string(), label)
}

fn parse_track_option(line: &str) -> Option<DecisionOption> {
    let lower = line.to_ascii_lowercase();
    let idx = lower.find("track ")?;
    let after = line[idx + "track ".len()..].trim_start();
    let key = after.chars().next()?;
    if !key.is_ascii_alphabetic() {
        return None;
    }
    option(&key.to_string(), line)
}

fn option(key: &str, label: &str) -> Option<DecisionOption> {
    let key = key.trim();
    let label = label.trim();
    if key.is_empty() || label.is_empty() {
        return None;
    }
    Some(DecisionOption {
        key: key.to_ascii_uppercase(),
        label: label.to_string(),
    })
}

fn decision_question(lines: &[String]) -> String {
    let question = lines
        .iter()
        .rev()
        .find(|line| parse_option_line(line).is_none())
        .cloned()
        .unwrap_or_else(|| "Previous selection request".to_string());
    collapse_spaces(&question)
}

fn match_decision_reply<'a>(
    decision: &'a PendingDecision,
    input: &str,
) -> Option<&'a DecisionOption> {
    let normalized = normalize_reply(input);
    if normalized.is_empty() || normalized.chars().count() > 80 {
        return None;
    }
    for option in &decision.options {
        let key = option.key.to_ascii_lowercase();
        if normalized == key
            || normalized.starts_with(&format!("{key} "))
            || normalized.starts_with(&format!("option {key}"))
            || normalized.starts_with(&format!("옵션 {key}"))
        {
            return Some(option);
        }
        if let Some(korean) = korean_ordinal_for_key(&option.key)
            && normalized.contains(korean)
        {
            return Some(option);
        }
    }
    None
}

fn normalize_reply(input: &str) -> String {
    collapse_spaces(
        &input
            .trim()
            .trim_matches(|c: char| c.is_ascii_punctuation())
            .to_ascii_lowercase(),
    )
}

fn korean_ordinal_for_key(key: &str) -> Option<&'static str> {
    match key {
        "1" | "A" => Some("첫"),
        "2" | "B" => Some("두"),
        "3" | "C" => Some("세"),
        "4" | "D" => Some("네"),
        _ => None,
    }
}

fn collapse_spaces(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_numbered_decision_options() {
        let decision = extract_pending_decision(
            "진행하려면 두 가지만 알려주시면 됩니다.\n\
             1. 단일 exe 배포가 강제인지\n\
             2. Track A vs B 중 어느 쪽으로 갈지",
        )
        .expect("decision");

        assert_eq!(decision.options.len(), 2);
        assert_eq!(decision.options[1].key, "2");
        assert!(decision.options[1].label.contains("Track A vs B"));
    }

    #[test]
    fn extracts_track_letter_options() {
        let decision = extract_pending_decision(
            "선택지\n\
             - Track A (--onedir 전환): _MEI 추출 자체 차단\n\
             - Track B (onefile 유지 보강): runtime_tmpdir 고정",
        )
        .expect("decision");

        assert_eq!(decision.options[0].key, "A");
        assert_eq!(decision.options[1].key, "B");
    }

    #[test]
    fn resolves_short_letter_answer_with_context() {
        let decision = extract_pending_decision(
            "선택지\n\
             A: onedir 전환\n\
             B: onefile 유지 보강",
        )
        .expect("decision");

        let option = match_decision_reply(&decision, "B 오프라인 유지 보강").expect("option");

        assert_eq!(option.key, "B");
        assert_eq!(option.label, "onefile 유지 보강");
    }

    #[test]
    fn leaves_unrelated_input_unchanged() {
        let decision = extract_pending_decision("A: alpha\nB: beta").expect("decision");

        assert!(match_decision_reply(&decision, "다른 질문").is_none());
    }
}
