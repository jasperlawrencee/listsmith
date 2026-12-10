//! Magic: The Gathering: MTG Arena decklists and deck rules.
//!
//! Card data (legality, copy-limit exceptions) comes from `mtgdb`.

use std::collections::BTreeMap;

use crate::card::{Card, CardCategory};
use crate::carddb::normalize_name;
use crate::deck::Deck;
use crate::game::{Game, GameId};
use crate::mtgdb::{MtgCard, MtgCardDb, MtgFormat};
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

/// Deck rules for one 60-card ("Constructed") format, checked against the
/// Scryfall card data: Standard or Pioneer.
pub struct MagicRules<'a> {
    db: &'a MtgCardDb,
    format: MtgFormat,
}

impl<'a> MagicRules<'a> {
    pub fn new(db: &'a MtgCardDb, format: MtgFormat) -> Self {
        Self { db, format }
    }
}

impl TcgRules for MagicRules<'_> {
    fn game_name(&self) -> &str {
        "Magic: The Gathering"
    }

    fn format_name(&self) -> &str {
        self.format.name()
    }

    fn validate_deck(&self, deck: &Deck) -> Vec<RuleIssue> {
        let mut errors = Vec::new();
        let mut warnings = Vec::new();

        let total = deck.total_cards();
        if total < 60 {
            errors.push(RuleIssue::error(format!("Deck must contain at least 60 cards (currently has {}).", total)));
        }
        let side: u32 = deck.sideboard.values().sum();
        if side > 15 {
            errors.push(RuleIssue::error(format!("Sideboard can have at most 15 cards (currently has {}).", side)));
        }

        // Copy limits count the main deck and sideboard together.
        let mut by_name: BTreeMap<String, (String, u32, bool)> = BTreeMap::new();
        for (card, &qty) in deck.cards.iter().chain(&deck.sideboard) {
            by_name.entry(normalize_name(&card.name)).or_insert_with(|| (card.name.clone(), 0, card.unlimited)).1 += qty;
        }

        let format = self.format.name();
        for (name, count, basic_land) in by_name.values() {
            let info = self.db.card(name);
            let limit = if *basic_land { None } else { info.map_or(Some(4), MtgCard::copy_limit) };
            if let Some(max) = limit.filter(|&max| *count > max) {
                errors.push(RuleIssue::error(format!("Too many copies of '{}' ({} found, max {} allowed).", name, count, max)));
            }
            match info.map(|c| c.legality.get(self.format.key()).map(String::as_str)) {
                None => warnings.push(RuleIssue::warning(format!("'{}' isn't in the card data, so it can't be checked.", name))),
                Some(Some("legal" | "restricted")) => {}
                Some(Some("banned")) => errors.push(RuleIssue::error(format!("'{}' is banned in {}.", name, format))),
                Some(_) => errors.push(RuleIssue::error(format!("'{}' isn't legal in {}.", name, format))),
            }
        }

        errors.extend(warnings);
        errors
    }
}

impl Game for MagicRules<'_> {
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

    /// Cards from SAMPLE (all legal in Standard here), plus a few test cases.
    fn db() -> MtgCardDb {
        let card = |name: &str, standard: Option<&str>, any_number: bool| MtgCard {
            name: name.into(),
            category: "Creature".into(),
            legality: standard.map(|s| ("standard".to_string(), s.to_string())).into_iter().collect(),
            any_number,
            max_copies: None,
        };
        let legal = Some("legal");
        MtgCardDb::from_cards("test".into(), "test".into(), vec![
            card("Lightning Bolt", legal, false),
            card("Fable of the Mirror-Breaker // Reflection of Kiki-Jiki", legal, false),
            card("Fire // Ice", legal, false),
            card("A-Ox of Agonas", legal, false),
            card("Mountain", legal, false),
            card("Snow-Covered Mountain", legal, false),
            card("Monastery Swiftspear", legal, false),
            card("Negate", legal, false),
            card("Relentless Rats", legal, true),
            card("Oko, Thief of Crowns", Some("banned"), false),
            card("Black Lotus", None, false),
        ])
    }

    fn check(text: &str) -> Vec<(Severity, String)> {
        MagicRules::new(&db(), MtgFormat::Standard)
            .validate_deck(&parse(text))
            .into_iter()
            .map(|i| (i.severity, i.message))
            .collect()
    }

    #[test]
    fn legal_deck_has_no_issues() {
        assert_eq!(check(SAMPLE), []);
    }

    #[test]
    fn deck_size_and_copy_limits() {
        // 5 Bolts counting the sideboard, a 16-card sideboard, 59 main.
        let issues = check("Deck\n3 Lightning Bolt\n56 Mountain\n\nSideboard\n2 Lightning Bolt\n4 Negate\n10 Relentless Rats\n");
        let messages: Vec<_> = issues.iter().map(|(_, m)| m.as_str()).collect();
        assert_eq!(messages, [
            "Deck must contain at least 60 cards (currently has 59).",
            "Sideboard can have at most 15 cards (currently has 16).",
            "Too many copies of 'Lightning Bolt' (5 found, max 4 allowed).",
        ]);
    }

    #[test]
    fn format_legality() {
        let issues = check("Deck\n56 Mountain\n1 Oko, Thief of Crowns\n1 Black Lotus\n2 Mystery Card\n");
        assert_eq!(issues, [
            (Severity::Error, "'Black Lotus' isn't legal in Standard.".to_string()),
            (Severity::Error, "'Oko, Thief of Crowns' is banned in Standard.".to_string()),
            (Severity::Warning, "'Mystery Card' isn't in the card data, so it can't be checked.".to_string()),
        ]);
        assert!(!is_legal(&MagicRules::new(&db(), MtgFormat::Standard).validate_deck(&parse("Deck\n59 Mountain\n1 Black Lotus\n"))));
    }

    #[test]
    fn unknown_cards_still_get_the_four_copy_limit() {
        let issues = check("Deck\n55 Mountain\n5 Mystery Card\n");
        assert!(issues.contains(&(Severity::Error, "Too many copies of 'Mystery Card' (5 found, max 4 allowed).".to_string())));
    }
}
