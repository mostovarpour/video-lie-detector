use crate::{
    contract::{Result, check},
    inference::{Comparison, Question, Suggestions, Target},
};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

static TOKEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\d+(?:[.:]\d+)?|[\p{L}]+(?:'[\p{L}]+)?").unwrap());
const UNITS: [&str; 20] = [
    "zero",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
];
const TENS: [&str; 8] = [
    "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];

pub fn tokens(text: &str) -> Vec<String> {
    let lower = text
        .to_lowercase()
        .replace('’', "'")
        .replace("a.m.", "am")
        .replace("p.m.", "pm")
        .replace("in the morning", "am")
        .replace("in the afternoon", "pm")
        .replace("in the evening", "pm");
    let mut words = TOKEN.find_iter(&lower).map(|m| m.as_str()).peekable();
    let mut out = Vec::new();
    while let Some(word) = words.next() {
        let unit = |s: &str| UNITS.iter().position(|val| *val == s);
        if let Some(n) = unit(word) {
            out.push(n.to_string());
        } else if let Some(n) = TENS.iter().position(|val| *val == word) {
            let mut number = 10 * (n + 2);
            if let Some(v @ 1..=9) = words.peek().and_then(|s| unit(s)) {
                number += v;
                words.next();
            }
            out.push(number.to_string());
        } else if word.as_bytes()[0].is_ascii_digit() {
            let val = word.strip_suffix(":00").unwrap_or(word);
            out.push(
                val.parse::<u64>()
                    .map(|n| n.to_string())
                    .unwrap_or_else(|_| val.to_owned()),
            );
        } else {
            out.push(word.to_owned());
        }
    }
    out
}

pub fn numeric(token: &str) -> bool {
    token.as_bytes().first().is_some_and(u8::is_ascii_digit)
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Proposal {
    #[serde(flatten)]
    comparison: Comparison,
    claim_quote: String,
    evidence_quote: String,
}

#[derive(Deserialize, Serialize)]
pub struct Proposals {
    comparisons: Vec<Proposal>,
    questions: Vec<Question>,
}

#[derive(Serialize, Clone)]
pub struct Text<'a> {
    pub index: usize,
    pub text: &'a str,
}

#[derive(Serialize)]
pub struct Sources<'a> {
    pub statements: Vec<Text<'a>>,
    pub observations: Vec<Text<'a>>,
    pub references: Vec<Text<'a>>,
}

fn locate(list: &[Text<'_>], hint: usize, excerpt: &str) -> Option<usize> {
    let quote = tokens(excerpt);
    if quote.len() < 2 {
        return None;
    }
    let mut result = None;
    let mut matches = 0;
    for source in list {
        if tokens(source.text).windows(quote.len()).any(|w| w == quote) {
            if hint == source.index {
                return Some(hint);
            }
            matches += 1;
            result = Some(source.index);
        }
    }
    if matches == 1 { result } else { None }
}

pub fn resolve(sources: &Sources<'_>, proposals: Proposals) -> Result<Suggestions> {
    check(
        "GroundingInput",
        &serde_json::json!({"sources":sources,"proposals":proposals}),
    )?;
    let mut anchored = Suggestions::default();
    for proposal in proposals.comparisons {
        let mut pair = proposal.comparison;
        let target = match pair.target {
            Target::Statement => &sources.statements,
            Target::Frame => &sources.observations,
            Target::Reference => &sources.references,
        };
        let Some(claim) = locate(&sources.statements, pair.claim, &proposal.claim_quote) else {
            continue;
        };
        let Some(index) = locate(target, pair.index, &proposal.evidence_quote) else {
            continue;
        };
        pair.claim = claim;
        pair.index = index;
        anchored.comparisons.push(pair);
    }
    anchored.questions = proposals
        .questions
        .into_iter()
        .filter(|q| sources.statements.iter().any(|s| s.index == q.claim))
        .collect();
    check("GroundingOutput", &anchored)?;
    Ok(anchored)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repairs_off_by_one_frame_and_requires_a_unique_source() {
        let frames = [
            Text {
                index: 0,
                text: "Delivery interview",
            },
            Text {
                index: 1,
                text: "11:00 AM. Quantity: 6 boxes",
            },
            Text {
                index: 2,
                text: "Delivery interview",
            },
        ];
        assert_eq!(locate(&frames, 0, "Quantity six boxes"), Some(1));
        assert_eq!(locate(&frames, 8, "eleven in the morning"), Some(1));
        assert_eq!(locate(&frames, 1, "Delivery interview"), None);
        assert_eq!(locate(&frames, 1, "seven boxes"), None);
        assert_eq!(locate(&frames, 1, "of"), None);
    }
}
