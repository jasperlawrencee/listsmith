//! Magic: The Gathering: MTG Arena decklists and the basic deck rules.
//!
//! Only the rules that need no card data are checked here. Format legality
//! (which sets are in Standard or Pioneer, banned cards) needs Scryfall data
//! and comes later.

use std::collections::BTreeMap;

use crate::card::{Card, CardCategory};
use crate::carddb::normalize_name;
use crate::deck::Deck;
use crate::game::{Game, GameId};
use crate::parser::{DeckParser, LineError, ParseError};
use crate::rules::{RuleIssue, TcgRules};

/// Parser for MTG Arena exports:
///
/// ```text
/// Deck
/// 4 Lightning Bolt (STA) 42
/// 20 Mountain (FDN) 279
///
/// Sideboard
/// 2 Negate (M20) 69
/// ```
///
/// Card lines are `<qty> <name> (<SET>) <number>`; the set and number are
/// optional (`4 Lightning Bolt` also works, as in Arena's own import).
/// Lists without any headers (MTGO style) put the sideboard after the first
/// blank line.
pub struct ArenaParser;

impl DeckParser for ArenaParser {
    fn parse_str(&self, input: &str, deck_name: &str) -> Result<Deck, ParseError> {
        let mut deck = Deck::new(deck_name);
        deck.game = GameId::Magic;
        let mut errors = Vec::new();
        let mut zone = Zone::Main;
        let mut seen_header = false;

        let input = input.strip_prefix('\u{feff}').unwrap_or(input);
        for (index, raw_line) in input.lines().enumerate() {
            let line = raw_line.trim();
            if line.is_empty() {
                if !seen_header && !deck.cards.is_empty() {
                    zone = Zone::Side;
                }
                continue;
            }
            if let Some(header) = parse_header(line) {
                zone = header;
                seen_header = true;
                continue;
            }
            if zone == Zone::Skip {
                continue;
            }
            match parse_card_line(line) {
                Ok((card, qty)) if zone == Zone::Side => deck.add_sideboard_card(card, qty),
                Ok((card, qty)) => deck.add_card(card, qty),
                Err(reason) => errors.push(LineError { line: index + 1, content: line.to_string(), reason }),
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Zone {
    Main,
    Side,
    /// The `About` block (deck name and so on): not cards.
    Skip,
}

fn parse_header(line: &str) -> Option<Zone> {
    match line.to_lowercase().as_str() {
        // The commander is part of the 100-card deck in Commander.
        "deck" | "main" | "maindeck" | "commander" => Some(Zone::Main),
        // A companion starts in the sideboard.
        "sideboard" | "companion" => Some(Zone::Side),
        "about" => Some(Zone::Skip),
        _ => None,
    }
}

/// Parses `<qty> <name...> [(<SET>) <number>]`.
fn parse_card_line(line: &str) -> Result<(Card, u32), String> {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    if tokens.len() < 2 {
        return Err("expected '<quantity> <name> (<SET>) <number>'".to_string());
    }
    // MTGO and some sites write "4x Lightning Bolt".
    let qty: u32 = tokens[0]
        .trim_end_matches(['x', 'X'])
        .parse()
        .map_err(|_| format!("'{}' is not a valid quantity", tokens[0]))?;
    if qty == 0 {
        return Err("quantity must be at least 1".to_string());
    }

    let rest = &tokens[1..];
    let (name_tokens, set, number) = match rest {
        [name @ .., set, number] if !name.is_empty() && set.starts_with('(') && set.ends_with(')') => {
            (name, &set[1..set.len() - 1], *number)
        }
        _ => (rest, "", ""),
    };
    let name = name_tokens.join(" ");
    let category = if is_basic_land(&name) { CardCategory::Other("Land".into()) } else { CardCategory::Other("Unknown".into()) };
    let unlimited = is_basic_land(&name);
    Ok((Card::new(&name, set, number, category, unlimited), qty))
}

/// Basic lands are exempt from the 4-copy rule.
fn is_basic_land(name: &str) -> bool {
    const BASICS: [&str; 6] = ["Plains", "Island", "Swamp", "Mountain", "Forest", "Wastes"];
    let name = name.strip_prefix("Snow-Covered ").unwrap_or(name);
    BASICS.contains(&name)
}

/// Formats the deck as an MTG Arena export, ready for Arena's Import button.
pub fn export_arena(deck: &Deck) -> String {
    let line = |card: &Card, qty: u32| {
        if card.set_code.is_empty() {
            format!("{} {}\n", qty, card.name)
        } else {
            format!("{} {} ({}) {}\n", qty, card.name, card.set_code, card.collector_number)
        }
    };
    let mut out = String::from("Deck\n");
    for (card, &qty) in &deck.cards {
        out.push_str(&line(card, qty));
    }
    if !deck.sideboard.is_empty() {
        out.push_str("\nSideboard\n");
        for (card, &qty) in &deck.sideboard {
            out.push_str(&line(card, qty));
        }
    }
    out
}

/// The rules every 60-card ("Constructed") format shares: Standard, Pioneer, Modern…
pub struct MagicRules;

impl TcgRules for MagicRules {
    fn game_name(&self) -> &str {
        "Magic: The Gathering"
    }

    fn format_name(&self) -> &str {
        "Constructed"
    }

    fn validate_deck(&self, deck: &Deck) -> Vec<RuleIssue> {
        let mut issues = Vec::new();

        let total = deck.total_cards();
        if total < 60 {
            issues.push(RuleIssue::error(format!("Deck must contain at least 60 cards (currently has {}).", total)));
        }
        let side: u32 = deck.sideboard.values().sum();
        if side > 15 {
            issues.push(RuleIssue::error(format!("Sideboard can have at most 15 cards (currently has {}).", side)));
        }

        // The 4-copy limit counts the main deck and sideboard together.
        // shortcut: cards that allow any number of copies (e.g. Relentless Rats) are flagged too; fix with Scryfall card data.
        let mut name_counts: BTreeMap<String, (String, u32)> = BTreeMap::new();
        for (card, &qty) in deck.cards.iter().chain(&deck.sideboard) {
            if !card.unlimited {
                name_counts.entry(normalize_name(&card.name)).or_insert_with(|| (card.name.clone(), 0)).1 += qty;
            }
        }
        for (name, count) in name_counts.values() {
            if *count > 4 {
                issues.push(RuleIssue::error(format!("Too many copies of '{}' ({} found, max 4 allowed).", name, count)));
            }
        }

        issues.push(RuleIssue::warning("Format legality and banned cards aren't checked yet for Magic."));
        issues
    }
}

impl Game for MagicRules {
    fn id(&self) -> GameId {
        GameId::Magic
    }

    fn parse(&self, text: &str, deck_name: &str) -> Result<Deck, ParseError> {
        ArenaParser.parse_str(text, deck_name)
    }

    fn export(&self, deck: &Deck) -> String {
        export_arena(deck)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::{Severity, is_legal};

    const SAMPLE: &str = "\
About
Name Mono-Red

Deck
4 Lightning Bolt (STA) 42
4 Fable of the Mirror-Breaker (NEO) 141
2 Fire // Ice (MH2) 290
1 A-Ox of Agonas (THB) 147
41 Mountain (FDN) 279
4x Snow-Covered Mountain (KHM) 284
4 Monastery Swiftspear

Sideboard
2 Negate (M20) 69
";

    fn parse(text: &str) -> Deck {
        ArenaParser.parse_str(text, "T").unwrap()
    }

    #[test]
    fn parses_arena_export() {
        let deck = parse(SAMPLE);
        assert_eq!(deck.game, GameId::Magic);
        assert_eq!(deck.total_cards(), 60);
        let bolt = deck.cards.keys().next().unwrap();
        assert_eq!((bolt.name.as_str(), bolt.set_code.as_str(), bolt.collector_number.as_str()), ("Lightning Bolt", "STA", "42"));
        let names: Vec<_> = deck.cards.keys().map(|c| c.name.as_str()).collect();
        assert!(names.contains(&"Fire // Ice") && names.contains(&"A-Ox of Agonas"));
        let swiftspear = deck.cards.keys().last().unwrap();
        assert_eq!((swiftspear.set_code.as_str(), swiftspear.collector_number.as_str()), ("", ""));
        assert_eq!(deck.sideboard.values().sum::<u32>(), 2);
    }

    #[test]
    fn basic_lands_are_unlimited() {
        let deck = parse(SAMPLE);
        let unlimited: Vec<_> = deck.cards.keys().filter(|c| c.unlimited).map(|c| c.name.as_str()).collect();
        assert_eq!(unlimited, ["Mountain", "Snow-Covered Mountain"]);
    }

    #[test]
    fn headerless_list_puts_sideboard_after_blank_line() {
        let deck = parse("4 Lightning Bolt\n56 Mountain\n\n3 Negate\n");
        assert_eq!(deck.total_cards(), 60);
        assert_eq!(deck.sideboard.values().sum::<u32>(), 3);
    }

    #[test]
    fn reports_bad_lines() {
        let Err(ParseError::InvalidLines(errors)) = ArenaParser.parse_str("Deck\n4 Lightning Bolt\nBolt\nfour Bolt\n", "T") else {
            panic!("expected line errors");
        };
        assert_eq!(errors.iter().map(|e| e.line).collect::<Vec<_>>(), [3, 4]);
    }

    #[test]
    fn export_round_trips() {
        let deck = parse(SAMPLE);
        let again = parse(&export_arena(&deck));
        assert_eq!(again.cards, deck.cards);
        assert_eq!(again.sideboard, deck.sideboard);
    }

    #[test]
    fn legal_deck_only_gets_the_not_checked_note() {
        let issues = MagicRules.validate_deck(&parse(SAMPLE));
        assert!(is_legal(&issues));
        assert!(issues.iter().all(|i| i.severity == Severity::Warning));
    }

    #[test]
    fn rule_errors() {
        // 5 Bolts counting the sideboard, a 16-card sideboard, 59 main.
        let deck = parse("Deck\n3 Lightning Bolt\n56 Mountain\n\nSideboard\n2 Lightning Bolt\n4 Negate\n4 Duress\n4 Abrade\n2 Shock\n");
        let errors: Vec<_> = MagicRules
            .validate_deck(&deck)
            .into_iter()
            .filter(|i| i.severity == Severity::Error)
            .map(|i| i.message)
            .collect();
        assert_eq!(errors, [
            "Deck must contain at least 60 cards (currently has 59).",
            "Sideboard can have at most 15 cards (currently has 16).",
            "Too many copies of 'Lightning Bolt' (5 found, max 4 allowed).",
        ]);
    }
}
