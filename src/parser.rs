//! Decklist parsers.
//!
//! `DeckParser` is the extension point: each supported format (Pokémon TCG Live
//! today, other games later) gets its own implementation.

use std::fmt;
use std::fs;
use std::io;
use std::path::Path;

use crate::card::{Card, CardCategory};
use crate::deck::Deck;
use serde::Serialize;

/// One line of a decklist that could not be understood.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LineError {
    /// 1-based line number, so a GUI can point straight at it.
    pub line: usize,
    pub content: String,
    pub reason: String,
}

impl fmt::Display for LineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {} (\"{}\")", self.line, self.reason, self.content)
    }
}

/// Everything that can go wrong while parsing a decklist.
#[derive(Debug)]
pub enum ParseError {
    /// The file could not be read.
    Io(io::Error),
    /// One or more lines were malformed. All bad lines are reported at once
    /// so the user can fix them in a single pass.
    InvalidLines(Vec<LineError>),
    /// The input parsed fine but contained no cards at all.
    NoCards,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::Io(err) => write!(f, "could not read decklist: {}", err),
            ParseError::InvalidLines(errors) => {
                write!(f, "{} invalid line(s) in decklist:", errors.len())?;
                for err in errors {
                    write!(f, "\n  {}", err)?;
                }
                Ok(())
            }
            ParseError::NoCards => write!(f, "decklist contains no cards"),
        }
    }
}

impl std::error::Error for ParseError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ParseError::Io(err) => Some(err),
            _ => None,
        }
    }
}

impl From<io::Error> for ParseError {
    fn from(err: io::Error) -> Self {
        ParseError::Io(err)
    }
}

/// Interface for turning decklist text into a `Deck`.
pub trait DeckParser {
    /// Parses decklist text. `deck_name` becomes the resulting `Deck`'s name.
    fn parse_str(&self, input: &str, deck_name: &str) -> Result<Deck, ParseError>;

    /// Reads and parses a decklist file. The deck is named after the file
    /// (e.g. `charizard_pidgeot.txt` -> "charizard_pidgeot").
    fn parse_file(&self, path: &Path) -> Result<Deck, ParseError> {
        let input = fs::read_to_string(path)?;
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Untitled Deck".to_string());
        self.parse_str(&input, &name)
    }
}

/// Parser for Pokémon TCG Live clipboard exports:
///
/// ```text
/// Pokémon: 12
/// 3 Charizard ex OBF 125
/// Trainer: 36
/// 4 Rare Candy SVI 191
/// Energy: 12
/// 8 Basic {R} Energy SVE 2
///
/// Total Cards: 60
/// ```
///
/// Card lines are `<qty> <name> <set> <number>`. Names may contain spaces, so
/// the line is read from both ends: first word = quantity, last word = number,
/// second-to-last = set code, everything in between = name.
pub struct PtcglParser;

impl DeckParser for PtcglParser {
    fn parse_str(&self, input: &str, deck_name: &str) -> Result<Deck, ParseError> {
        let mut deck = Deck::new(deck_name);
        let mut errors = Vec::new();
        // Cards before any section header are kept, just uncategorised.
        let mut category = CardCategory::Other("Unknown".to_string());

        // Strip a UTF-8 BOM (common in files saved by Windows editors).
        let input = input.strip_prefix('\u{feff}').unwrap_or(input);

        // `.lines()` handles both `\n` and `\r\n`.
        for (index, raw_line) in input.lines().enumerate() {
            let line = raw_line.trim();
            if line.is_empty() {
                continue;
            }

            if let Some(header) = parse_header(line) {
                match header {
                    Header::Section(cat) => category = cat,
                    Header::Total => {}
                }
                continue;
            }

            match parse_card_line(line, &category) {
                Ok((card, qty)) => deck.add_card(card, qty),
                Err(reason) => errors.push(LineError {
                    line: index + 1,
                    content: line.to_string(),
                    reason,
                }),
            }
        }

        if !errors.is_empty() {
            Err(ParseError::InvalidLines(errors))
        } else if deck.cards.is_empty() {
            Err(ParseError::NoCards)
        } else {
            Ok(deck)
        }
    }
}

enum Header {
    Section(CardCategory),
    Total,
}

/// Recognises `Pokémon: 12`, `Trainer: 36`, `Energy: 12` and `Total Cards: 60`.
/// The count after the colon is ignored: the real total is computed from the cards.
fn parse_header(line: &str) -> Option<Header> {
    let (label, _count) = line.split_once(':')?;
    match label.trim().to_lowercase().as_str() {
        "pokémon" | "pokemon" => Some(Header::Section(CardCategory::Pokemon)),
        "trainer" | "trainers" => Some(Header::Section(CardCategory::Trainer)),
        "energy" | "energies" => Some(Header::Section(CardCategory::Energy)),
        "total cards" | "total" => Some(Header::Total),
        _ => None,
    }
}

/// Parses `<qty> <name...> <set> <number>`. Returns a human-readable reason on failure.
fn parse_card_line(line: &str, category: &CardCategory) -> Result<(Card, u32), String> {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    if tokens.len() < 4 {
        return Err("expected '<quantity> <name> <set> <number>'".to_string());
    }

    let qty: u32 = tokens[0]
        .parse()
        .map_err(|_| format!("'{}' is not a valid quantity", tokens[0]))?;
    if qty == 0 {
        return Err("quantity must be at least 1".to_string());
    }

    let number = tokens[tokens.len() - 1];
    let set_code = tokens[tokens.len() - 2];
    // Re-joining with single spaces also normalises accidental double spaces.
    let name = tokens[1..tokens.len() - 2].join(" ");

    let is_basic_energy = *category == CardCategory::Energy && is_basic_energy_name(&name);
    let card = Card::new(&name, set_code, number, category.clone(), is_basic_energy);
    Ok((card, qty))
}

/// Basic Energy is exempt from the 4-copy rule, so it has to be told apart
/// from Special Energy ("Double Turbo Energy", "Jet Energy", ...).
///
/// PTCGL writes basics as `Basic {R} Energy`; other sources use
/// `Basic Fire Energy` or just `Fire Energy`.
pub(crate) fn is_basic_energy_name(name: &str) -> bool {
    const TYPES: [&str; 9] = [
        "Grass", "Fire", "Water", "Lightning", "Psychic", "Fighting", "Darkness", "Metal", "Fairy",
    ];
    if name.starts_with("Basic ") && name.ends_with(" Energy") {
        return true;
    }
    name.strip_suffix(" Energy")
        .is_some_and(|kind| TYPES.contains(&kind))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
Pokémon: 3
3 Charizard ex OBF 125

Trainer: 6
4 Rare Candy SVI 191
2 Professor's Research PR-SV 122

Energy: 10
8 Basic {R} Energy SVE 2
2 Double Turbo Energy BRS 151

Total Cards: 19
";

    fn find<'a>(deck: &'a Deck, name: &str) -> (&'a Card, u32) {
        deck.cards
            .iter()
            .find(|(c, _)| c.name == name)
            .map(|(c, q)| (c, *q))
            .unwrap_or_else(|| panic!("card '{}' not found", name))
    }

    #[test]
    fn parses_full_export() {
        let deck = PtcglParser.parse_str(SAMPLE, "Test").unwrap();
        assert_eq!(deck.name, "Test");
        assert_eq!(deck.total_cards(), 19);
        assert_eq!(deck.cards.len(), 5);

        let (zard, qty) = find(&deck, "Charizard ex");
        assert_eq!(qty, 3);
        assert_eq!(zard.set_code, "OBF");
        assert_eq!(zard.collector_number, "125");
        assert_eq!(zard.category, CardCategory::Pokemon);
    }

    #[test]
    fn names_with_spaces_and_promo_sets() {
        let deck = PtcglParser.parse_str(SAMPLE, "Test").unwrap();
        let (research, qty) = find(&deck, "Professor's Research");
        assert_eq!(qty, 2);
        assert_eq!(research.set_code, "PR-SV");
        assert_eq!(research.category, CardCategory::Trainer);
    }

    #[test]
    fn detects_basic_vs_special_energy() {
        let deck = PtcglParser.parse_str(SAMPLE, "Test").unwrap();
        assert!(find(&deck, "Basic {R} Energy").0.is_basic_energy);
        assert!(!find(&deck, "Double Turbo Energy").0.is_basic_energy);
        assert!(is_basic_energy_name("Fire Energy"));
        assert!(is_basic_energy_name("Basic Fire Energy"));
        assert!(!is_basic_energy_name("Jet Energy"));
    }

    #[test]
    fn energy_names_outside_energy_section_are_not_basic() {
        let deck = PtcglParser.parse_str("Trainer: 1\n1 Fire Energy XYZ 1", "T").unwrap();
        assert!(!find(&deck, "Fire Energy").0.is_basic_energy);
    }

    #[test]
    fn handles_bom_crlf_and_extra_whitespace() {
        let input = "\u{feff}Pokémon: 1\r\n  4   Charmander   MEW  004  \r\n";
        let deck = PtcglParser.parse_str(input, "T").unwrap();
        let (card, qty) = find(&deck, "Charmander");
        assert_eq!(qty, 4);
        assert_eq!(card.collector_number, "004");
    }

    #[test]
    fn accepts_unaccented_header() {
        let deck = PtcglParser.parse_str("Pokemon: 1\n1 Pidgey OBF 162", "T").unwrap();
        assert_eq!(find(&deck, "Pidgey").0.category, CardCategory::Pokemon);
    }

    #[test]
    fn duplicate_lines_are_merged() {
        let input = "Trainer: 4\n2 Iono PAL 185\n2 Iono PAL 185";
        let deck = PtcglParser.parse_str(input, "T").unwrap();
        assert_eq!(deck.cards.len(), 1);
        assert_eq!(find(&deck, "Iono").1, 4);
    }

    #[test]
    fn cards_before_any_header_are_uncategorised() {
        let deck = PtcglParser.parse_str("1 Iono PAL 185", "T").unwrap();
        assert_eq!(find(&deck, "Iono").0.category, CardCategory::Other("Unknown".into()));
    }

    #[test]
    fn reports_every_bad_line_with_line_numbers() {
        let input = "Pokémon: 2\nx Charizard ex OBF 125\n3 Charmander MEW 004\n0 Pidgey OBF 162\nIono";
        match PtcglParser.parse_str(input, "T") {
            Err(ParseError::InvalidLines(errors)) => {
                let lines: Vec<usize> = errors.iter().map(|e| e.line).collect();
                assert_eq!(lines, vec![2, 4, 5]);
            }
            other => panic!("expected InvalidLines, got {:?}", other),
        }
    }

    #[test]
    fn empty_input_is_an_error() {
        assert!(matches!(
            PtcglParser.parse_str("Pokémon: 0\n\nTotal Cards: 0", "T"),
            Err(ParseError::NoCards)
        ));
    }

    #[test]
    fn parse_file_names_deck_after_file() {
        let path = std::env::temp_dir().join("deck_reveal_parse_file_test.txt");
        fs::write(&path, SAMPLE).unwrap();
        let deck = PtcglParser.parse_file(&path).unwrap();
        fs::remove_file(&path).ok();
        assert_eq!(deck.name, "deck_reveal_parse_file_test");
        assert_eq!(deck.total_cards(), 19);
    }

    #[test]
    fn missing_file_is_io_error() {
        let path = Path::new("definitely/not/a/real/deck.txt");
        assert!(matches!(PtcglParser.parse_file(path), Err(ParseError::Io(_))));
    }
}
