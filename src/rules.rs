//! Deck legality rules.
//!
//! Pokémon TCG rules follow the Play! Pokémon TCG Tournament Handbook
//! (revision of September 1, 2026) and the 2026 Standard rotation announcement:
//! <https://www.pokemon.com/us/pokemon-news/2026-pokemon-tcg-standard-format-rotation-announcement>

use std::collections::{BTreeMap, HashMap};

use serde::Serialize;

use crate::card::{Card, CardCategory};
use crate::carddb::{normalize_name, CardDatabase, CardRecord};
use crate::date::Date;
use crate::deck::Deck;
use crate::parser::is_basic_energy_name;

/// How serious a rule problem is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Severity {
    /// The deck isn't legal.
    Error,
    /// Worth knowing, but doesn't make the deck illegal (or couldn't be checked).
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RuleIssue {
    pub severity: Severity,
    pub message: String,
}

impl RuleIssue {
    fn error(message: impl Into<String>) -> Self {
        Self { severity: Severity::Error, message: message.into() }
    }
    fn warning(message: impl Into<String>) -> Self {
        Self { severity: Severity::Warning, message: message.into() }
    }
}

/// True when there are no errors (warnings are allowed).
pub fn is_legal(issues: &[RuleIssue]) -> bool {
    issues.iter().all(|i| i.severity != Severity::Error)
}

/// A Trait (Interface) to make `Deck_Reveals XD` scalable for future TCGs!
/// Any game we add later (Magic, Yu-Gi-Oh, Lorcana) just needs to implement this trait.
pub trait TcgRules {
    fn game_name(&self) -> &str;
    /// The format being checked, e.g. "Standard 2026–27".
    fn format_name(&self) -> &str;
    /// Every problem found, errors first. An empty list means the deck is legal.
    fn validate_deck(&self, deck: &Deck) -> Vec<RuleIssue>;
}

/// The definition of a Standard format season.
#[derive(Debug, Clone)]
pub struct StandardFormat {
    pub name: &'static str,
    /// Cards with this regulation mark or any later one are legal.
    /// ("...as will any future regulation marks that may be released.")
    pub first_legal_mark: char,
    /// Card names banned in this format.
    pub banned: &'static [&'static str],
    /// The date this season started.
    pub effective: &'static str,
}

/// Standard format from April 10, 2026 (March 26, 2026 on Pokémon TCG Live):
/// regulation marks H, I, J and later. No cards are banned in Standard.
pub const STANDARD_2026: StandardFormat = StandardFormat {
    name: "Standard 2026–27",
    first_legal_mark: 'H',
    banned: &[],
    effective: "2026-04-10",
};

/// Pokémon TCG rules engine for the Standard format.
pub struct PokemonTcg<'a> {
    db: &'a CardDatabase,
    format: &'a StandardFormat,
    today: Date,
}

impl PokemonTcg<'static> {
    /// The current Standard format, checked against the bundled card data and today's date.
    pub fn standard() -> Self {
        PokemonTcg::new(CardDatabase::bundled(), &STANDARD_2026, Date::today())
    }
}

/// How a single printing fares against the format's card pool.
enum Legality<'a> {
    Legal,
    /// Not legal itself, but a functionally identical reprint is (Handbook 4.1.3).
    LegalViaReprint(&'a CardRecord),
    /// From an expansion that isn't tournament-legal yet.
    NotYetLegal { set_name: String, from: Date },
    Illegal(String),
    /// Not in the card data, so it can't be checked.
    Unknown(String),
}

impl<'a> PokemonTcg<'a> {
    pub fn new(db: &'a CardDatabase, format: &'a StandardFormat, today: Date) -> Self {
        Self { db, format, today }
    }

    pub fn card_data(&self) -> &CardDatabase {
        self.db
    }

    fn mark_is_legal(&self, record: &CardRecord) -> bool {
        record.mark_letter().is_some_and(|m| m >= self.format.first_legal_mark)
    }

    fn is_basic_energy(&self, card: &Card) -> bool {
        card.is_basic_energy
            || ((card.category == CardCategory::Energy || card.category == CardCategory::Other("Unknown".into()))
                && is_basic_energy_name(&card.name))
    }

    /// The printing's record, if the card data has it.
    fn record(&self, card: &Card) -> Option<&'a CardRecord> {
        self.db.printing(&card.set_code, &card.collector_number)
    }

    /// Is this card a Pokémon? Uses the card data when available, else the decklist section.
    fn is_pokemon(&self, card: &Card, record: Option<&CardRecord>) -> bool {
        match record {
            Some(r) => r.is_pokemon(),
            None => card.category == CardCategory::Pokemon,
        }
    }

    /// Some(true/false) when known, None when the card data can't tell.
    fn is_basic_pokemon(&self, card: &Card, record: Option<&CardRecord>) -> Option<bool> {
        if let Some(r) = record {
            return Some(r.is_basic_pokemon());
        }
        let mut stages = self.db.named(&card.name).filter(|r| r.is_pokemon()).peekable();
        stages.peek()?;
        Some(stages.any(|r| r.is_basic_pokemon()))
    }

    fn is_ace_spec(&self, card: &Card, record: Option<&CardRecord>) -> bool {
        record.is_some_and(CardRecord::is_ace_spec) || self.db.named(&card.name).any(CardRecord::is_ace_spec)
    }

    fn legality(&self, card: &Card, record: Option<&'a CardRecord>) -> Legality<'a> {
        if self.is_basic_energy(card) {
            return Legality::Legal; // Basic Energy has no regulation mark and is always legal.
        }

        let Some(record) = record else {
            // Unknown printing: a Trainer or Energy is still fine if any printing
            // with the same name is legal. Pokémon can't be matched without their text.
            if card.category != CardCategory::Pokemon
                && let Some(reprint) = self.db.named(&card.name).find(|r| !r.is_pokemon() && self.mark_is_legal(r))
            {
                return Legality::LegalViaReprint(reprint);
            }
            let reason = if self.db.set(&card.set_code).is_none() {
                format!("set {} isn't in the card data", card.set_code)
            } else {
                format!("{} {} isn't in the card data", card.set_code, card.collector_number)
            };
            return Legality::Unknown(reason);
        };

        if self.mark_is_legal(record) {
            if let Some(set) = self.db.set(&record.set).filter(|s| s.is_expansion())
                && let Some(from) = set.release_date().map(Date::second_friday_after)
                && self.today < from
            {
                return Legality::NotYetLegal { set_name: set.name.clone(), from };
            }
            return Legality::Legal;
        }

        // Handbook 4.1.3: an older printing is legal if a legal reprint has the
        // same name and functionally identical text.
        let reprint = self.db.named(&record.name).find(|r| {
            self.mark_is_legal(r)
                && r.category == record.category
                && (!record.is_pokemon() || r.fingerprint == record.fingerprint)
        });
        if let Some(reprint) = reprint {
            return Legality::LegalViaReprint(reprint);
        }

        // No mark on a card from an expansion released this season: the card
        // data is most likely just incomplete for a brand-new set, so don't
        // call it illegal. (Sets released this season can only carry legal marks.)
        if record.mark.is_none()
            && let Some(set) = self.db.set(&record.set).filter(|s| s.is_expansion())
            && let (Some(released), Some(season)) = (set.release_date(), Date::parse(self.format.effective))
            && released >= season
        {
            return Legality::Unknown(format!(
                "{} {} has no regulation mark in the card data yet",
                record.set, record.number
            ));
        }

        Legality::Illegal(match record.mark.as_deref() {
            Some(mark) => format!("regulation mark {}", mark),
            None => "no regulation mark".to_string(),
        })
    }
}

impl TcgRules for PokemonTcg<'_> {
    fn game_name(&self) -> &str {
        "Pokémon TCG"
    }

    fn format_name(&self) -> &str {
        self.format.name
    }

    fn validate_deck(&self, deck: &Deck) -> Vec<RuleIssue> {
        let mut errors = Vec::new();
        let mut warnings = Vec::new();

        // Rule 1: exactly 60 cards.
        let total = deck.total_cards();
        if total != 60 {
            errors.push(RuleIssue::error(format!("Deck must contain exactly 60 cards (currently has {}).", total)));
        }

        // Rule 2: at most 4 copies of a card name, except Basic Energy.
        // Different printings share the limit. BTreeMap keeps messages in name order.
        let mut name_counts: BTreeMap<String, (String, u32)> = BTreeMap::new();
        for (card, &qty) in &deck.cards {
            if !self.is_basic_energy(card) {
                name_counts.entry(normalize_name(&card.name)).or_insert_with(|| (card.name.clone(), 0)).1 += qty;
            }
        }
        for (name, count) in name_counts.values() {
            if *count > 4 {
                errors.push(RuleIssue::error(format!("Too many copies of '{}' ({} found, max 4 allowed).", name, count)));
            }
        }

        let resolved: Vec<_> = deck.cards.iter().map(|(card, &qty)| (card, qty, self.record(card))).collect();

        // Rule 3: at most 1 ACE SPEC card in the whole deck.
        let ace_specs: Vec<_> = resolved.iter().filter(|(c, _, r)| self.is_ace_spec(c, *r)).collect();
        let ace_total: u32 = ace_specs.iter().map(|(_, q, _)| q).sum();
        if ace_total > 1 {
            let names: Vec<_> = ace_specs.iter().map(|(c, q, _)| format!("{}× {}", q, c.name)).collect();
            errors.push(RuleIssue::error(format!(
                "Only 1 ACE SPEC card is allowed per deck ({} found: {}).",
                ace_total,
                names.join(", ")
            )));
        }

        // Rule 4: at most 1 Radiant Pokémon.
        let radiants: Vec<_> = resolved
            .iter()
            .filter(|(c, _, r)| c.name.starts_with("Radiant ") && self.is_pokemon(c, *r))
            .collect();
        let radiant_total: u32 = radiants.iter().map(|(_, q, _)| q).sum();
        if radiant_total > 1 {
            let names: Vec<_> = radiants.iter().map(|(c, q, _)| format!("{}× {}", q, c.name)).collect();
            errors.push(RuleIssue::error(format!(
                "Only 1 Radiant Pokémon is allowed per deck ({} found: {}).",
                radiant_total,
                names.join(", ")
            )));
        }

        // Rule 5: at least 1 Basic Pokémon.
        if !deck.cards.is_empty() {
            let basics: Vec<_> = resolved
                .iter()
                .filter(|(c, _, r)| self.is_pokemon(c, *r))
                .map(|(c, _, r)| self.is_basic_pokemon(c, *r))
                .collect();
            if !basics.contains(&Some(true)) {
                if basics.contains(&None) {
                    warnings.push(RuleIssue::warning(
                        "Couldn't confirm the deck has a Basic Pokémon (some Pokémon aren't in the card data).",
                    ));
                } else {
                    errors.push(RuleIssue::error("Deck must contain at least 1 Basic Pokémon."));
                }
            }
        }

        // Rule 6: banned cards.
        for (card, _, _) in &resolved {
            if self.format.banned.iter().any(|b| normalize_name(b) == normalize_name(&card.name)) {
                errors.push(RuleIssue::error(format!("{} is banned in {}.", card.name, self.format.name)));
            }
        }

        // Rule 7: every card must be legal in the format (regulation marks).
        let mut not_yet_legal: BTreeMap<String, Date> = BTreeMap::new();
        let mut unknown = Vec::new();
        for (card, _, record) in &resolved {
            match self.legality(card, *record) {
                Legality::Legal | Legality::LegalViaReprint(_) => {}
                Legality::NotYetLegal { set_name, from } => {
                    not_yet_legal.insert(set_name, from);
                }
                Legality::Illegal(reason) => errors.push(RuleIssue::error(format!(
                    "{} ({} {}) isn't legal in {}: {}.",
                    card.name, card.set_code, card.collector_number, self.format.name, reason
                ))),
                Legality::Unknown(reason) => unknown.push(format!("{} ({})", card.name, reason)),
            }
        }
        for (set_name, from) in not_yet_legal {
            warnings.push(RuleIssue::warning(format!(
                "{} cards become tournament-legal on {} (they may already be playable in Pokémon TCG Live).",
                set_name, from
            )));
        }
        if !unknown.is_empty() {
            warnings.push(RuleIssue::warning(format!(
                "Couldn't check {} (card data from {}): {}.",
                if unknown.len() == 1 { "1 card".to_string() } else { format!("{} cards", unknown.len()) },
                self.db.generated,
                unknown.join("; ")
            )));
        }

        errors.extend(warnings);
        errors
    }
}

/// Which printings in a deck are only legal thanks to a reprint, for display.
/// Maps "Ultra Ball (SVI 196)" -> "MEG 131".
pub fn legal_reprints(rules: &PokemonTcg<'_>, deck: &Deck) -> HashMap<String, String> {
    deck.cards
        .keys()
        .filter_map(|card| match rules.legality(card, rules.record(card)) {
            Legality::LegalViaReprint(r) => Some((
                format!("{} ({} {})", card.name, card.set_code, card.collector_number),
                format!("{} {}", r.set, r.number),
            )),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small hand-made card pool, so these tests don't depend on the bundled data.
    const TEST_DB: &str = r#"{
      "source": "test", "generated": "2026-11-01",
      "sets": {
        "OLD": { "name": "Old Set", "release": "2023-03-31" },
        "CUR": { "name": "Current Set", "release": "2025-09-26" },
        "NEW": { "name": "Brand New Set", "release": "2026-11-27" },
        "PRM": { "name": "Black Star Promos", "release": "2025-09-26" },
        "NRG": { "name": "Basic Energy", "release": "2023-03-31" }
      },
      "cards": [
        { "set": "CUR", "number": "1", "name": "Pikachu", "category": "Pokemon", "mark": "I", "rarity": "Common", "stage": "Basic", "fingerprint": "70|Basic|Zap:20|" },
        { "set": "CUR", "number": "2", "name": "Raichu", "category": "Pokemon", "mark": "I", "rarity": "Rare", "stage": "Stage1", "fingerprint": "120|Stage1|Bolt:120|" },
        { "set": "OLD", "number": "3", "name": "Pidgey", "category": "Pokemon", "mark": "G", "rarity": "Common", "stage": "Basic", "fingerprint": "60|Basic|Gust:10|" },
        { "set": "CUR", "number": "3", "name": "Pidgey", "category": "Pokemon", "mark": "I", "rarity": "Common", "stage": "Basic", "fingerprint": "60|Basic|Gust:10|" },
        { "set": "OLD", "number": "4", "name": "Charmander", "category": "Pokemon", "mark": "G", "rarity": "Common", "stage": "Basic", "fingerprint": "70|Basic|Ember:30|" },
        { "set": "CUR", "number": "4", "name": "Charmander", "category": "Pokemon", "mark": "I", "rarity": "Common", "stage": "Basic", "fingerprint": "80|Basic|Flare:40|" },
        { "set": "OLD", "number": "10", "name": "Iono", "category": "Trainer", "mark": "G", "rarity": "Uncommon", "trainer_type": "Supporter" },
        { "set": "OLD", "number": "11", "name": "Ultra Ball", "category": "Trainer", "mark": "G", "rarity": "Uncommon", "trainer_type": "Item" },
        { "set": "CUR", "number": "11", "name": "Ultra Ball", "category": "Trainer", "mark": "I", "rarity": "Uncommon", "trainer_type": "Item" },
        { "set": "CUR", "number": "12", "name": "Prime Catcher", "category": "Trainer", "mark": "H", "rarity": "ACE SPEC Rare", "trainer_type": "Item" },
        { "set": "CUR", "number": "13", "name": "Master Ball", "category": "Trainer", "mark": "H", "rarity": "ACE SPEC Rare", "trainer_type": "Item" },
        { "set": "CUR", "number": "14", "name": "Boss's Orders", "category": "Trainer", "mark": "I", "rarity": "Rare", "trainer_type": "Supporter" },
        { "set": "NEW", "number": "1", "name": "Shiny Thing", "category": "Trainer", "mark": "J", "rarity": "Rare", "trainer_type": "Item" },
        { "set": "PRM", "number": "1", "name": "Promo Pal", "category": "Pokemon", "mark": "J", "rarity": "Promo", "stage": "Basic", "fingerprint": "60|Basic||" },
        { "set": "NEW", "number": "2", "name": "Unmarked Newcomer", "category": "Pokemon", "mark": null, "rarity": "Common", "stage": "Basic", "fingerprint": "60|Basic||" },
        { "set": "OLD", "number": "20", "name": "Radiant Charizard", "category": "Pokemon", "mark": "F", "rarity": "Radiant Rare", "stage": "Basic", "fingerprint": "160|Basic|Combustion Blast:250|" },
        { "set": "OLD", "number": "21", "name": "Radiant Greninja", "category": "Pokemon", "mark": "F", "rarity": "Radiant Rare", "stage": "Basic", "fingerprint": "130|Basic|Moonlight Shuriken:90|Concealed Cards" },
        { "set": "OLD", "number": "30", "name": "Starter Bulbasaur", "category": "Pokemon", "mark": null, "rarity": "Common", "stage": "Basic", "fingerprint": "70|Basic||" },
        { "set": "NRG", "number": "2", "name": "Fire Energy", "category": "Energy", "mark": null, "rarity": "Common" }
      ]
    }"#;

    fn db() -> CardDatabase {
        CardDatabase::from_json(TEST_DB).unwrap()
    }

    fn rules(db: &CardDatabase) -> PokemonTcg<'_> {
        PokemonTcg::new(db, &STANDARD_2026, Date::parse("2026-11-28").unwrap())
    }

    fn card(name: &str, set: &str, num: &str, category: CardCategory) -> Card {
        let basic = category == CardCategory::Energy && is_basic_energy_name(name);
        Card::new(name, set, num, category, basic)
    }
    fn pokemon(name: &str, set: &str, num: &str) -> Card {
        card(name, set, num, CardCategory::Pokemon)
    }
    fn trainer(name: &str, set: &str, num: &str) -> Card {
        card(name, set, num, CardCategory::Trainer)
    }
    fn fire() -> Card {
        card("Basic {R} Energy", "SVE", "2", CardCategory::Energy)
    }

    /// Builds a deck from `cards`, then tops it up to `total` with Basic Energy.
    fn deck_of(total: u32, cards: Vec<(Card, u32)>) -> Deck {
        let mut deck = Deck::new("T");
        for (card, qty) in cards {
            deck.add_card(card, qty);
        }
        let missing = total.saturating_sub(deck.total_cards());
        deck.add_card(fire(), missing);
        deck
    }

    fn messages(issues: &[RuleIssue]) -> Vec<String> {
        issues.iter().map(|i| i.message.clone()).collect()
    }

    fn errors(issues: &[RuleIssue]) -> Vec<String> {
        issues.iter().filter(|i| i.severity == Severity::Error).map(|i| i.message.clone()).collect()
    }

    fn warnings(issues: &[RuleIssue]) -> Vec<String> {
        issues.iter().filter(|i| i.severity == Severity::Warning).map(|i| i.message.clone()).collect()
    }

    #[test]
    fn legal_deck_has_no_issues() {
        let db = db();
        let deck = deck_of(60, vec![(pokemon("Pikachu", "CUR", "1"), 4), (trainer("Ultra Ball", "CUR", "11"), 4)]);
        assert_eq!(messages(&rules(&db).validate_deck(&deck)), Vec::<String>::new());
    }

    #[test]
    fn wrong_card_count() {
        let db = db();
        for total in [59, 61] {
            let deck = deck_of(total, vec![(pokemon("Pikachu", "CUR", "1"), 1)]);
            assert_eq!(
                errors(&rules(&db).validate_deck(&deck)),
                vec![format!("Deck must contain exactly 60 cards (currently has {}).", total)]
            );
        }
    }

    #[test]
    fn copy_limit_counts_all_printings_together() {
        let db = db();
        let deck = deck_of(
            60,
            vec![(pokemon("Pikachu", "CUR", "1"), 1), (trainer("Ultra Ball", "CUR", "11"), 3), (trainer("Ultra Ball", "OLD", "11"), 2)],
        );
        assert_eq!(
            errors(&rules(&db).validate_deck(&deck)),
            vec!["Too many copies of 'Ultra Ball' (5 found, max 4 allowed).".to_string()]
        );
    }

    #[test]
    fn basic_energy_is_unlimited_and_always_legal() {
        let db = db();
        let deck = deck_of(60, vec![(pokemon("Pikachu", "CUR", "1"), 1)]); // + 59 Basic Fire Energy
        assert!(is_legal(&rules(&db).validate_deck(&deck)));
    }

    #[test]
    fn only_one_ace_spec_card_in_total() {
        let db = db();
        let two_different = deck_of(
            60,
            vec![(pokemon("Pikachu", "CUR", "1"), 1), (trainer("Prime Catcher", "CUR", "12"), 1), (trainer("Master Ball", "CUR", "13"), 1)],
        );
        assert_eq!(
            errors(&rules(&db).validate_deck(&two_different)),
            vec!["Only 1 ACE SPEC card is allowed per deck (2 found: 1× Prime Catcher, 1× Master Ball).".to_string()]
        );

        let one = deck_of(60, vec![(pokemon("Pikachu", "CUR", "1"), 1), (trainer("Prime Catcher", "CUR", "12"), 1)]);
        assert!(is_legal(&rules(&db).validate_deck(&one)));
    }

    #[test]
    fn only_one_radiant_pokemon() {
        let db = db();
        let deck = deck_of(
            60,
            vec![(pokemon("Radiant Charizard", "OLD", "20"), 1), (pokemon("Radiant Greninja", "OLD", "21"), 1)],
        );
        let errs = errors(&rules(&db).validate_deck(&deck));
        assert!(errs.contains(&"Only 1 Radiant Pokémon is allowed per deck (2 found: 1× Radiant Charizard, 1× Radiant Greninja).".to_string()));
    }

    #[test]
    fn needs_a_basic_pokemon() {
        let db = db();
        let deck = deck_of(60, vec![(pokemon("Raichu", "CUR", "2"), 4)]);
        assert_eq!(errors(&rules(&db).validate_deck(&deck)), vec!["Deck must contain at least 1 Basic Pokémon.".to_string()]);
    }

    #[test]
    fn rotated_cards_are_illegal() {
        let db = db();
        let deck = deck_of(
            60,
            vec![(pokemon("Pikachu", "CUR", "1"), 1), (trainer("Iono", "OLD", "10"), 4), (pokemon("Starter Bulbasaur", "OLD", "30"), 1)],
        );
        assert_eq!(
            errors(&rules(&db).validate_deck(&deck)),
            vec![
                "Iono (OLD 10) isn't legal in Standard 2026–27: regulation mark G.".to_string(),
                "Starter Bulbasaur (OLD 30) isn't legal in Standard 2026–27: no regulation mark.".to_string(),
            ]
        );
    }

    #[test]
    fn older_printing_is_legal_through_identical_reprint() {
        let db = db();
        let r = rules(&db);
        // Ultra Ball (G) was reprinted with mark I; Pidgey (G) reprinted with identical attacks.
        let deck = deck_of(60, vec![(trainer("Ultra Ball", "OLD", "11"), 4), (pokemon("Pidgey", "OLD", "3"), 4)]);
        assert!(is_legal(&r.validate_deck(&deck)));

        let reprints = legal_reprints(&r, &deck);
        assert_eq!(reprints.get("Ultra Ball (OLD 11)").map(String::as_str), Some("CUR 11"));
        assert_eq!(reprints.get("Pidgey (OLD 3)").map(String::as_str), Some("CUR 3"));
    }

    #[test]
    fn same_name_pokemon_with_different_attacks_is_not_a_reprint() {
        let db = db();
        // The legal Charmander has different HP and attacks, so the old one stays illegal.
        let deck = deck_of(60, vec![(pokemon("Pikachu", "CUR", "1"), 1), (pokemon("Charmander", "OLD", "4"), 1)]);
        assert_eq!(
            errors(&rules(&db).validate_deck(&deck)),
            vec!["Charmander (OLD 4) isn't legal in Standard 2026–27: regulation mark G.".to_string()]
        );
    }

    #[test]
    fn future_marks_are_legal() {
        let db = CardDatabase::from_json(&TEST_DB.replace(r#""name": "Promo Pal", "category": "Pokemon", "mark": "J""#, r#""name": "Promo Pal", "category": "Pokemon", "mark": "K""#)).unwrap();
        let deck = deck_of(60, vec![(pokemon("Promo Pal", "PRM", "1"), 1)]);
        assert!(is_legal(&rules(&db).validate_deck(&deck)));
    }

    #[test]
    fn brand_new_set_gets_a_warning_until_its_legal_date() {
        let db = db();
        let deck = deck_of(60, vec![(pokemon("Pikachu", "CUR", "1"), 1), (trainer("Shiny Thing", "NEW", "1"), 1)]);
        let issues = rules(&db).validate_deck(&deck);
        assert!(is_legal(&issues), "a warning, not an error");
        // Released Friday 2026-11-27 -> legal from the second Friday after: 2026-12-11.
        assert_eq!(
            warnings(&issues),
            vec!["Brand New Set cards become tournament-legal on 2026-12-11 (they may already be playable in Pokémon TCG Live).".to_string()]
        );

        let later = PokemonTcg::new(&db, &STANDARD_2026, Date::parse("2026-12-11").unwrap());
        assert!(later.validate_deck(&deck).is_empty());
    }

    #[test]
    fn unmarked_card_from_a_new_set_is_a_warning_not_an_error() {
        let db = db();
        let r = PokemonTcg::new(&db, &STANDARD_2026, Date::parse("2026-12-11").unwrap());
        let deck = deck_of(60, vec![(pokemon("Unmarked Newcomer", "NEW", "2"), 1)]);
        let issues = r.validate_deck(&deck);
        assert!(is_legal(&issues));
        assert_eq!(
            warnings(&issues),
            vec!["Couldn't check 1 card (card data from 2026-11-01): Unmarked Newcomer (NEW 2 has no regulation mark in the card data yet).".to_string()]
        );
    }

    #[test]
    fn promos_are_not_held_back_by_release_dates() {
        let db = db();
        let early = PokemonTcg::new(&db, &STANDARD_2026, Date::parse("2025-09-27").unwrap());
        let deck = deck_of(60, vec![(pokemon("Promo Pal", "PRM", "1"), 1)]);
        assert!(early.validate_deck(&deck).is_empty());
    }

    #[test]
    fn unknown_cards_are_warnings() {
        let db = db();
        let deck = deck_of(
            60,
            vec![
                (pokemon("Pikachu", "CUR", "1"), 1),
                (pokemon("Mystery Mon", "ZZZ", "1"), 1),
                // Unknown printing of a Trainer with a legal printing: fine.
                (trainer("Boss's Orders", "ZZZ", "99"), 2),
            ],
        );
        let issues = rules(&db).validate_deck(&deck);
        assert!(is_legal(&issues));
        assert_eq!(
            warnings(&issues),
            vec!["Couldn't check 1 card (card data from 2026-11-01): Mystery Mon (set ZZZ isn't in the card data).".to_string()]
        );
    }

    #[test]
    fn unknown_pokemon_only_deck_warns_about_basics() {
        let db = db();
        let deck = deck_of(60, vec![(pokemon("Mystery Mon", "ZZZ", "1"), 4)]);
        let issues = rules(&db).validate_deck(&deck);
        assert!(is_legal(&issues));
        assert!(warnings(&issues)[0].starts_with("Couldn't confirm the deck has a Basic Pokémon"));
    }

    #[test]
    fn banned_cards() {
        let db = db();
        let format = StandardFormat { banned: &["Boss’s Orders"], ..STANDARD_2026 };
        let r = PokemonTcg::new(&db, &format, Date::parse("2026-11-28").unwrap());
        let deck = deck_of(60, vec![(pokemon("Pikachu", "CUR", "1"), 1), (trainer("Boss's Orders", "CUR", "14"), 1)]);
        assert_eq!(errors(&r.validate_deck(&deck)), vec!["Boss's Orders is banned in Standard 2026–27.".to_string()]);
    }

    #[test]
    fn reports_all_problems_errors_first() {
        let db = db();
        let mut deck = Deck::new("T");
        deck.add_card(trainer("Ultra Ball", "CUR", "11"), 6);
        deck.add_card(trainer("Iono", "OLD", "10"), 5);
        deck.add_card(pokemon("Mystery Mon", "ZZZ", "1"), 1);
        let issues = rules(&db).validate_deck(&deck);
        assert_eq!(
            messages(&issues),
            vec![
                "Deck must contain exactly 60 cards (currently has 12).".to_string(),
                "Too many copies of 'Iono' (5 found, max 4 allowed).".to_string(),
                "Too many copies of 'Ultra Ball' (6 found, max 4 allowed).".to_string(),
                "Iono (OLD 10) isn't legal in Standard 2026–27: regulation mark G.".to_string(),
                "Couldn't confirm the deck has a Basic Pokémon (some Pokémon aren't in the card data).".to_string(),
                "Couldn't check 1 card (card data from 2026-11-01): Mystery Mon (set ZZZ isn't in the card data).".to_string(),
            ]
        );
    }
}
