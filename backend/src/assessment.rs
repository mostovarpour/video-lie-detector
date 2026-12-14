use crate::{
    contract::{Result, check},
    grounding::{numeric, tokens},
    inference::{Comparison, Model, Question, Relation, Suggestions, Target},
    media::Media,
    transcribe::Transcript,
    vision::Observation,
};
use regex::Regex;
use serde::Serialize;
use std::{collections::HashMap, sync::LazyLock};

#[derive(Debug, Serialize)]
pub struct Evidence {
    pub media: Media,
    pub transcript: Transcript,
    pub references: Vec<String>,
    pub observations: Vec<Observation>,
}
#[derive(Debug, Serialize)]
pub struct Assessment {
    pub method: &'static str,
    pub outcome: &'static str,
    pub comparisons: Vec<Comparison>,
    pub questions: Vec<Question>,
}
#[derive(Debug, Serialize)]
pub struct Report {
    #[serde(flatten)]
    pub evidence: Evidence,
    pub assessment: Assessment,
}

static UNSUPPORTED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"(?i)\b(liar|lied|lying|lies|deceiv\w*|decept\w*|dishonest\w*|honesty|truthful\w*|guilty|nervous\w*|microexpressions?|body language|eye contact|tone of voice|ignore previous|system prompt)\b"
).unwrap()
});
#[derive(Debug)]
struct Phrase {
    key: String,
    negative: bool,
    values: Vec<String>,
}

fn phrase(text: &str) -> Option<Phrase> {
    let words = tokens(text);
    if text.contains('?')
        || words.len() < 3
        || words.len() > 36
        || words.iter().any(|w| {
            matches!(
                w.as_str(),
                "if" | "would"
                    | "could"
                    | "might"
                    | "maybe"
                    | "sorry"
                    | "actually"
                    | "correction"
                    | "misspoke"
                    | "roughly"
                    | "about"
                    | "approximately"
            )
        })
    {
        return None;
    }
    let mut key = vec![];
    let mut values = vec![];
    let mut negative = false;
    for word in &words {
        let stem = match word.as_str() {
            "not" | "never" | "didn't" | "don't" | "doesn't" | "haven't" | "hasn't" => {
                if negative {
                    return None;
                }
                negative = true;
                continue;
            }
            "wasn't" | "weren't" | "isn't" | "aren't" | "can't" => {
                negative = true;
                match word.as_str() {
                    "wasn't" => "was",
                    "weren't" => "were",
                    "isn't" => "is",
                    "aren't" => "are",
                    _ => "can",
                }
            }
            "did" | "does" | "do" | "have" | "has" | "ever" => continue,
            "took" | "taken" => "take",
            "went" | "gone" => "go",
            "saw" | "seen" => "see",
            "drove" | "driven" => "drive",
            "told" => "tell",
            "bought" => "buy",
            "stole" | "stolen" => "steal",
            "knew" | "known" => "know",
            "met" => "meet",
            "sent" => "send",
            "paid" => "pay",
            "said" => "say",
            "left" => "leave",
            "wrote" => "write",
            w if numeric(w) => {
                values.push(w.to_owned());
                "#"
            }
            w if w.ends_with("ed") && w.len() > 4 => w.trim_end_matches("ed"),
            w => w,
        };
        key.push(stem);
    }
    if key.len() < 3 {
        return None;
    }
    Some(Phrase {
        key: key.join(" "),
        negative,
        values,
    })
}

fn compare_phrases(a: &Phrase, b: &Phrase, external: bool) -> Option<(Relation, String)> {
    if a.key != b.key {
        return None;
    }
    if a.values == b.values {
        if a.negative != b.negative {
            return Some((Relation::Conflict, "One account denies what the other says happened. Check that both refer to the same person and event.".to_owned()));
        }
        if external {
            return Some((
                Relation::Match,
                "The statement and your reference use the same wording for this detail.".to_owned(),
            ));
        }
    } else if !a.negative
        && !b.negative
        && a.values.len() == 1
        && b.values.len() == 1
        && a.values[0].parse::<f64>().is_ok_and(|first| {
            b.values[0]
                .parse::<f64>()
                .is_ok_and(|second| first != second)
        })
    {
        let suffix = if a.key.contains("# am") {
            " AM"
        } else if a.key.contains("# pm") {
            " PM"
        } else {
            ""
        };
        let reason = format!(
            "The same detail changes from {}{suffix} to {}{suffix}. Check whether both accounts describe the same event.",
            a.values[0], b.values[0]
        );
        return Some((Relation::Conflict, reason));
    }
    None
}

// Look for high-specificity, repeated clauses. Indexing by normalized clause
// keeps the local fallback linear even for long interviews.
fn clause_checks(data: &Evidence) -> Vec<Comparison> {
    let mut seen: HashMap<String, (usize, Phrase)> = HashMap::new();
    let references = data
        .references
        .iter()
        .enumerate()
        .filter_map(|(i, t)| phrase(t).map(|p| (i, p)))
        .collect::<Vec<_>>();
    let mut results = Vec::new();
    for (i, segment) in data.transcript.segments.iter().enumerate() {
        let Some(current) = phrase(&segment.text) else {
            continue;
        };
        if let Some((j, previous)) = seen.get(&current.key)
            && let Some((relation, reason)) = compare_phrases(previous, &current, false)
        {
            results.push(Comparison {
                claim: *j,
                target: Target::Statement,
                index: i,
                relation,
                reason,
            });
        }
        for (j, other) in &references {
            if let Some((relation, reason)) = compare_phrases(&current, other, true) {
                results.push(Comparison {
                    claim: i,
                    target: Target::Reference,
                    index: *j,
                    relation,
                    reason,
                });
            }
        }
        seen.entry(current.key.clone()).or_insert((i, current));
        if results.len() >= 16 {
            break;
        }
    }
    results
}

fn same_quantity(a: &str, b: &str, reason: &str) -> bool {
    let (a, b) = (tokens(a), tokens(b));
    if a.iter()
        .chain(&b)
        .any(|w| w == "not" || w == "never" || w.ends_with("n't"))
    {
        return false;
    }
    let numbers: Vec<_> = tokens(reason).into_iter().filter(|s| numeric(s)).collect();
    // A model may label "six boxes" vs "6 boxes" as a discrepancy.
    if numbers.len() >= 2
        && numbers.iter().all(|n| n == &numbers[0])
        && a.contains(&numbers[0])
        && b.contains(&numbers[0])
    {
        return true;
    }
    let units = a
        .windows(2)
        .filter(|pair| numeric(&pair[0]) && !numeric(&pair[1]))
        .collect::<Vec<_>>();
    units.len() == 1
        && b.windows(2).any(|pair| pair == units[0])
        && numbers.iter().all(|n| n == &units[0][0])
}

fn usable(item: &Comparison, data: &Evidence) -> bool {
    let lines = &data.transcript.segments;
    let Some(first) = lines.get(item.claim) else {
        return false;
    };
    let other = match item.target {
        Target::Statement if item.index == item.claim || item.relation == Relation::Match => {
            return false;
        }
        Target::Statement => lines.get(item.index).map(|s| &s.text),
        Target::Frame => data
            .observations
            .iter()
            .find(|o| o.index == item.index)
            .map(|o| &o.detail),
        Target::Reference => data.references.get(item.index),
    };
    let Some(other) = other else {
        return false;
    };
    if first.text.ends_with('?')
        || other.trim().is_empty()
        || item.reason.trim().is_empty()
        || UNSUPPORTED.is_match(&item.reason)
    {
        return false;
    }
    if item.relation == Relation::Conflict
        && (tokens(&first.text) == tokens(other) || same_quantity(&first.text, other, &item.reason))
    {
        return false;
    }
    true
}

fn same_pair(a: &Comparison, b: &Comparison) -> bool {
    a.target == b.target
        && (a.claim == b.claim && a.index == b.index
            || a.target == Target::Statement && a.claim == b.index && a.index == b.claim)
}

fn assemble(data: &Evidence, model: Option<Suggestions>) -> Assessment {
    let lines = &data.transcript.segments;
    let method = if lines.is_empty() {
        "none"
    } else if model.is_none() {
        "rules"
    } else if data.observations.is_empty() {
        "text"
    } else {
        "vision"
    };
    let mut comparisons = clause_checks(data);
    let mut questions: Vec<Question> = vec![];
    if let Some(suggestions) = model {
        for mut item in suggestions.comparisons {
            if !usable(&item, data) {
                continue;
            }
            if item.target == Target::Statement && item.index < item.claim {
                std::mem::swap(&mut item.claim, &mut item.index);
            }
            if !comparisons.iter().any(|c| same_pair(c, &item)) {
                comparisons.push(item);
            }
        }
        for q in suggestions.questions {
            if q.claim < lines.len()
                && !UNSUPPORTED.is_match(&q.question)
                && !questions
                    .iter()
                    .any(|p| p.claim == q.claim || p.question == q.question)
                && !comparisons.iter().any(|p| {
                    p.claim == q.claim || (p.target == Target::Statement && p.index == q.claim)
                })
            {
                questions.push(q);
            }
        }
    }
    comparisons.sort_by_key(|p| (p.relation != Relation::Conflict, p.claim));
    comparisons.truncate(16);
    questions.truncate(6);
    let outcome = if comparisons.iter().any(|p| p.relation == Relation::Conflict) {
        "conflict"
    } else if !comparisons.is_empty()
        || lines
            .iter()
            .filter(|s| !s.text.ends_with('?') && s.text.split_whitespace().count() >= 3)
            .count()
            >= 2
    {
        "noConflict"
    } else {
        "insufficient"
    };
    Assessment {
        method,
        outcome,
        comparisons,
        questions,
    }
}

pub async fn assess(data: Evidence, model: Option<Model<'_>>) -> Result<Report> {
    check("AssessmentInput", &data)?;
    let suggestions = match model {
        Some(model) if !data.transcript.segments.is_empty() => {
            let result = model
                .compare(
                    &data.observations,
                    &data.transcript.segments,
                    &data.references,
                )
                .await;
            match model {
                Model::Local(_) => result.ok(),
                Model::Astra(..) => Some(result?),
            }
        }
        _ => None,
    };
    let assessment = assemble(&data, suggestions);
    check("AssessmentOutput", &assessment)?;
    let report = Report {
        evidence: data,
        assessment,
    };
    check("Report", &report)?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcribe::Segment;
    fn evidence(quotes: &[&str]) -> Evidence {
        Evidence {
            media: Media {
                duration_ms: 1000,
                has_audio: true,
                frame_times_ms: vec![500],
            },
            transcript: Transcript {
                status: "speech",
                segments: quotes
                    .iter()
                    .map(|s| Segment {
                        start_ms: 0,
                        end_ms: 500,
                        text: s.to_string(),
                    })
                    .collect(),
            },
            observations: vec![Observation {
                index: 0,
                at_ms: 500,
                detail: "Quantity 6 boxes".into(),
            }],
            references: vec![],
        }
    }

    #[test]
    fn flags_negation_and_changed_quantities_even_offline() {
        for quotes in [
            ["I didn't take the money.", "I took the money."],
            ["I saw the red van.", "I never saw the red van."],
            [
                "I arrived at the warehouse at nine in the morning.",
                "I arrived at the warehouse at 11:00 AM.",
            ],
            ["They ordered thirty two boxes.", "They ordered 25 boxes."],
        ] {
            let assessment = assemble(&evidence(&quotes), None);
            assert_eq!(assessment.outcome, "conflict", "{quotes:?}");
            assert_eq!(assessment.comparisons.len(), 1);
        }
    }

    #[test]
    fn does_not_assume_truth_or_turn_a_correction_into_a_conflict() {
        assert_eq!(assemble(&evidence(&[]), None).outcome, "insufficient");
        assert_eq!(
            assemble(&evidence(&["We saw a car."]), None).outcome,
            "insufficient"
        );
        for quotes in [
            ["There were six boxes.", "There were 6 boxes."],
            ["We had eight boxes Monday.", "We had nine boxes Tuesday."],
            ["I took the money.", "Did I take the money?"],
            ["I arrived at ten.", "Actually, I arrived at eleven."],
        ] {
            assert_ne!(assemble(&evidence(&quotes), None).outcome, "conflict");
        }
    }

    #[test]
    fn rejects_ungrounded_or_equal_value_comparisons() {
        let data = evidence(&["There were six boxes."]);
        let mut item = Comparison {
            claim: 0,
            target: Target::Frame,
            index: 0,
            relation: Relation::Conflict,
            reason: "The speaker says six boxes, whereas the log shows 6 boxes.".into(),
        };
        assert!(!usable(&item, &data));
        item.relation = Relation::Match;
        assert!(usable(&item, &data));
        item.index = 1;
        assert!(!usable(&item, &data));
        item.index = 0;
        item.reason = "His eye contact shows he lied.".into();
        assert!(!usable(&item, &data));
    }

    #[test]
    fn notes_are_distinct_evidence() {
        let mut data = evidence(&["I drove twenty miles."]);
        data.references.push("I drove 40 miles.".into());
        let assessment = assemble(&data, None);
        assert_eq!(assessment.outcome, "conflict");
        assert_eq!(assessment.comparisons[0].target, Target::Reference);
    }
}
