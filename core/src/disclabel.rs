//! Guess search term, season, disc and year from a disc label or folder name
//! such as `DOCTOR_WHO_S1_D2` or `Babylon 5 - Staffel 2 - DVD 3`.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscGuess {
    pub query: String,
    pub season: Option<u32>,
    pub disc: Option<u32>,
    pub year: Option<i32>,
}

/// Tokens that carry no title information.
const NOISE: [&str; 14] = [
    "PAL", "NTSC", "DVD5", "DVD9", "WS", "FS", "REGION", "BOX", "SET", "R1", "R2", "R3", "R4", "R5",
];

/// "YR"/"YEAR": US box sets number seasons as years (e.g. `..._YR1_DISC1`).
const SEASON_WORDS: [&str; 6] = ["SEASON", "SERIES", "STAFFEL", "ST", "YEAR", "YR"];
const DISC_WORDS: [&str; 6] = ["DISC", "DISK", "DVD", "VOL", "VOLUME", "D"];

fn split_prefix_number<'a>(tok: &'a str, words: &[&str]) -> Option<(&'a str, Option<u32>)> {
    // Longest word first so `SEASON` is not taken as `S…`.
    let mut ws: Vec<&&str> = words.iter().collect();
    ws.sort_by_key(|w| std::cmp::Reverse(w.len()));
    for w in ws {
        if let Some(rest) = tok.strip_prefix(*w) {
            if rest.is_empty() {
                return Some((&tok[..w.len()], None));
            }
            if let Ok(n) = rest.parse::<u32>() {
                return Some((&tok[..w.len()], Some(n)));
            }
        }
    }
    None
}

fn title_case(word: &str) -> String {
    let lower = word.to_lowercase();
    let mut c = lower.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

fn year_of(tok: &str) -> Option<i32> {
    (tok.len() == 4)
        .then(|| tok.parse::<i32>().ok())
        .flatten()
        .filter(|y| (1900..=2099).contains(y))
}

pub fn parse_disc_label(label: &str) -> DiscGuess {
    let cleaned: String = label
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    let tokens: Vec<String> = cleaned
        .split_whitespace()
        .map(|t| t.to_uppercase())
        .collect();

    let mut guess = DiscGuess::default();
    let mut title: Vec<&str> = Vec::new();
    let mut title_done = false;
    let mut i = 0;
    while i < tokens.len() {
        let tok = tokens[i].as_str();
        let next_num = tokens.get(i + 1).and_then(|n| n.parse::<u32>().ok());

        // S1D2 / S01D01
        if let Some(rest) = tok.strip_prefix('S')
            && let Some((s, d)) = rest.split_once('D')
            && let (Ok(s), Ok(d)) = (s.parse::<u32>(), d.parse::<u32>())
        {
            guess.season = Some(s);
            guess.disc = Some(d);
            title_done = true;
            i += 1;
            continue;
        }
        // S1 / S01
        if let Some(rest) = tok.strip_prefix('S')
            && !rest.is_empty()
            && let Ok(s) = rest.parse::<u32>()
        {
            guess.season = Some(s);
            title_done = true;
            i += 1;
            continue;
        }
        if let Some((_, n)) = split_prefix_number(tok, &SEASON_WORDS) {
            match (n, next_num) {
                (Some(n), _) => {
                    guess.season = Some(n);
                    title_done = true;
                    i += 1;
                    continue;
                }
                (None, Some(n)) => {
                    guess.season = Some(n);
                    title_done = true;
                    i += 2;
                    continue;
                }
                _ => {}
            }
        }
        if NOISE.contains(&tok) {
            title_done |= !title.is_empty();
            i += 1;
            continue;
        }
        if let Some((word, n)) = split_prefix_number(tok, &DISC_WORDS) {
            match (n, next_num) {
                (Some(n), _) if !(word == "DVD" && (n == 5 || n == 9)) => {
                    guess.disc = Some(n);
                    title_done = true;
                    i += 1;
                    continue;
                }
                (None, Some(n)) => {
                    guess.disc = Some(n);
                    title_done = true;
                    i += 2;
                    continue;
                }
                (None, None) if word != "D" => {
                    title_done |= !title.is_empty();
                    i += 1;
                    continue;
                }
                _ => {}
            }
        }
        if !title.is_empty()
            && let Some(y) = year_of(tok)
        {
            guess.year = Some(y);
            title_done = true;
            i += 1;
            continue;
        }
        if !title_done {
            title.push(tok);
        }
        i += 1;
    }
    guess.query = title
        .iter()
        .map(|w| title_case(w))
        .collect::<Vec<_>>()
        .join(" ");
    guess
}
