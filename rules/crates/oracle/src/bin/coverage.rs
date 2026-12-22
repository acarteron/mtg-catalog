//! How much of the card pool the parser understands in full.
//!
//!   coverage CARDS.jsonl [--deck LIST.txt] [--top N] [--sample N]
//!
//! CARDS.jsonl is Scryfall's `oracle-cards` bulk file, one card per line, decompressed.

use mtg_oracle::{Face, Lexicon, parse_face};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::io::{BufRead, BufReader};

const FORMATS: &[&str] = &[
    "standard",
    "pioneer",
    "modern",
    "pauper",
    "legacy",
    "commander",
    "vintage",
];

struct Card {
    name: String,
    formats: Vec<&'static str>,
    /// name, type line, text
    faces: Vec<[String; 3]>,
}

fn text(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or("").to_string()
}

fn card(v: &Value) -> Option<Card> {
    let paper = v["games"].as_array()?.iter().any(|g| g == "paper");
    let formats: Vec<_> = FORMATS
        .iter()
        .copied()
        .filter(|f| matches!(v["legalities"][f].as_str(), Some("legal" | "restricted")))
        .collect();
    if !paper || formats.is_empty() {
        return None;
    }
    let face = |f: &Value| {
        [
            text(f, "name"),
            text(f, "type_line"),
            text(f, "oracle_text"),
        ]
    };
    let faces = match v["card_faces"].as_array() {
        Some(fs) => fs.iter().map(face).collect(),
        None => vec![face(v)],
    };
    Some(Card {
        name: text(v, "name"),
        formats,
        faces,
    })
}

#[derive(Default)]
struct Tally {
    cards: usize,
    with_text: usize,
    parsed: usize,
}

impl Tally {
    fn add(&mut self, has_text: bool, understood: bool) {
        self.cards += 1;
        self.with_text += has_text as usize;
        self.parsed += (has_text && understood) as usize;
    }

    fn print(&self, name: &str) {
        let pct = 100.0 * self.parsed as f64 / self.with_text.max(1) as f64;
        println!(
            "{name:<12}{:>8}{:>11}{:>9}{pct:>8.1} %",
            self.cards, self.with_text, self.parsed
        );
    }
}

/// Numbers and symbols removed, so that one phrasing is counted once.
fn phrasing(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' => {
                while chars.next().is_some_and(|c| c != '}') {}
                if !out.ends_with("{M}") {
                    out.push_str("{M}");
                }
            }
            c if c.is_ascii_digit() => {
                while chars.next_if(char::is_ascii_digit).is_some() {}
                out.push('N');
            }
            c => out.push(c),
        }
    }
    out
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let path = args
        .next()
        .ok_or("usage: coverage CARDS.jsonl [--deck LIST.txt] [--top N] [--sample N]")?;
    let (mut top, mut sample, mut deck) = (25, 0, None);
    while let Some(a) = args.next() {
        let v = args.next().ok_or("missing value")?;
        match a.as_str() {
            "--top" => top = v.parse()?,
            "--sample" => sample = v.parse()?,
            "--deck" => deck = Some(std::fs::read_to_string(v)?),
            _ => return Err(format!("unknown option {a}").into()),
        }
    }

    let mut cards = Vec::new();
    let mut lexicon = Lexicon::default();
    for line in BufReader::new(std::fs::File::open(path)?).lines() {
        let v: Value = serde_json::from_str(&line?)?;
        if let Some(c) = card(&v) {
            c.faces.iter().for_each(|f| lexicon.add_type_line(&f[1]));
            cards.push(c);
        }
    }

    let mut formats: BTreeMap<&str, Tally> = BTreeMap::new();
    let mut all = Tally::default();
    let mut blockers: BTreeMap<String, usize> = BTreeMap::new();
    let mut by_name: BTreeMap<String, Result<(), Vec<String>>> = BTreeMap::new();
    let mut understood = Vec::new();
    for c in &cards {
        let mut errors = Vec::new();
        let mut abilities = Vec::new();
        for [name, type_line, text] in &c.faces {
            match parse_face(
                &Face {
                    name,
                    type_line,
                    text,
                },
                &lexicon,
            ) {
                Ok(a) => abilities.extend(a),
                Err(e) => errors.extend(e),
            }
        }
        let has_text = c.faces.iter().any(|f| !f[2].is_empty());
        all.add(has_text, errors.is_empty());
        for f in &c.formats {
            formats
                .entry(f)
                .or_default()
                .add(has_text, errors.is_empty());
        }
        // A phrasing is worth its cards that nothing else blocks.
        if let [only] = errors.as_slice() {
            let words: Vec<_> = only.at.split_whitespace().take(5).collect();
            *blockers.entry(phrasing(&words.join(" "))).or_default() += 1;
        }
        if has_text && errors.is_empty() {
            understood.push((c, abilities));
        }
        let result = if errors.is_empty() {
            Ok(())
        } else {
            Err(errors.into_iter().map(|e| e.line).collect())
        };
        // Some cards reuse another card's name on one face: the full name wins, in any order.
        for f in &c.faces {
            by_name
                .entry(f[0].to_lowercase())
                .or_insert_with(|| result.clone());
        }
        by_name.insert(c.name.to_lowercase(), result);
    }

    println!(
        "{:<12}{:>8}{:>11}{:>9}{:>10}",
        "format", "cards", "with text", "parsed", "share"
    );
    for f in FORMATS {
        if let Some(t) = formats.get(f) {
            t.print(f);
        }
    }
    all.print("all");

    println!("\nWhere the parser stopped, on cards with a single refused line:");
    let mut blockers: Vec<_> = blockers.into_iter().collect();
    blockers.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    for (p, n) in blockers.iter().take(top) {
        println!("{n:>6}  {p}");
    }

    if let Some(step) = understood.len().checked_div(sample) {
        println!("\nUnderstood cards, evenly spaced, to audit by hand:");
        for (c, abilities) in understood.iter().step_by(step.max(1)).take(sample) {
            println!("\n## {}", c.name);
            c.faces.iter().for_each(|f| println!("{}", f[2]));
            abilities.iter().for_each(|a| println!("  => {a:?}"));
        }
    }

    if let Some(deck) = deck {
        println!("\nDeck:");
        let mut seen = HashSet::new();
        for line in deck.lines() {
            let Some((count, rest)) = line.trim().split_once(' ') else {
                continue;
            };
            if count.trim_end_matches('x').parse::<u32>().is_err() {
                continue;
            }
            // Arena export: "4 Name (SET) 123"
            let name = rest.split(" (").next().unwrap_or(rest).trim();
            if !seen.insert(name.to_lowercase()) {
                continue;
            }
            match by_name.get(&name.to_lowercase()) {
                Some(Ok(())) => println!("  ok       {name}"),
                Some(Err(lines)) => println!("  refused  {name}: {}", lines.join(" / ")),
                None => println!("  unknown  {name}"),
            }
        }
    }
    Ok(())
}
