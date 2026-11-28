use std::collections::HashMap;

use crate::deck::Deck;

/// A Trait (Interface) to make `Deck_Reveals XD` scalable for future TCGs!
/// Any game we add later (Magic, Yu-Gi-Oh, Lorcana) just needs to implement this trait.
pub trait TcgRules {
    fn game_name(&self) -> &str;
    fn validate_deck(&self, deck: &Deck) -> Result<(), Vec<String>>;
}

/// Pokémon TCG implementation of our rules engine.
pub struct PokemonTcg;

impl TcgRules for PokemonTcg {
    fn game_name(&self) -> &str {
        "Pokémon TCG"
    }

    fn validate_deck(&self, deck: &Deck) -> Result<(), Vec<String>> {
        let mut errors = Vec::new();

        // Rule 1: Standard Pokémon decks must have exactly 60 cards.
        let total = deck.total_cards();
        if total != 60 {
            errors.push(format!("Deck must contain 60 cards (currently has {}).", total));
        }

        // Rule 2: Max 4 copies of any card with the same name (except Basic Energy).
        // We group by card name first because different printings share the 4-copy limit.
        let mut name_counts: HashMap<&str, u32> = HashMap::new();
        for (card, &qty) in &deck.cards {
            if !card.is_basic_energy {
                *name_counts.entry(&card.name).or_insert(0) += qty;
            }
        }

        // Sorted so error messages come out in a stable order.
        let mut name_counts: Vec<_> = name_counts.into_iter().collect();
        name_counts.sort();
        for (name, count) in name_counts {
            if count > 4 {
                errors.push(format!("Too many copies of '{}' ({} found, max 4 allowed).", name, count));
            }
        }

        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::{Card, CardCategory};

    fn pokemon(name: &str, set: &str, num: &str) -> Card {
        Card::new(name, set, num, CardCategory::Pokemon, false)
    }
    fn trainer(name: &str, set: &str, num: &str) -> Card {
        Card::new(name, set, num, CardCategory::Trainer, false)
    }
    fn basic_fire() -> Card {
        Card::new("Basic {R} Energy", "SVE", "2", CardCategory::Energy, true)
    }

    /// Builds a deck from `cards`, then tops it up to `total` with Basic Energy.
    fn deck_of(total: u32, cards: Vec<(Card, u32)>) -> Deck {
        let mut deck = Deck::new("T");
        for (card, qty) in cards {
            deck.add_card(card, qty);
        }
        let missing = total.saturating_sub(deck.total_cards());
        deck.add_card(basic_fire(), missing);
        deck
    }

    #[test]
    fn legal_60_card_deck_passes() {
        let deck = deck_of(60, vec![(pokemon("Charizard ex", "OBF", "125"), 4), (trainer("Iono", "PAL", "185"), 4)]);
        assert_eq!(PokemonTcg.validate_deck(&deck), Ok(()));
    }

    #[test]
    fn wrong_card_count_fails() {
        for total in [0, 59, 61] {
            let deck = deck_of(total, vec![]);
            let errors = PokemonTcg.validate_deck(&deck).unwrap_err();
            assert_eq!(errors, vec![format!("Deck must contain 60 cards (currently has {}).", total)]);
        }
    }

    #[test]
    fn five_copies_of_one_printing_fails() {
        let deck = deck_of(60, vec![(trainer("Iono", "PAL", "185"), 5)]);
        let errors = PokemonTcg.validate_deck(&deck).unwrap_err();
        assert_eq!(errors, vec!["Too many copies of 'Iono' (5 found, max 4 allowed).".to_string()]);
    }

    #[test]
    fn copy_limit_counts_all_printings_together() {
        // 2 regular + 3 full art = 5 Iono, even though no single printing exceeds 4.
        let deck = deck_of(60, vec![(trainer("Iono", "PAL", "185"), 2), (trainer("Iono", "PAL", "269"), 3)]);
        let errors = PokemonTcg.validate_deck(&deck).unwrap_err();
        assert_eq!(errors, vec!["Too many copies of 'Iono' (5 found, max 4 allowed).".to_string()]);
    }

    #[test]
    fn four_copies_across_printings_passes() {
        let deck = deck_of(
            60,
            vec![(pokemon("Charizard ex", "OBF", "125"), 2), (pokemon("Charizard ex", "PAF", "54"), 2)],
        );
        assert_eq!(PokemonTcg.validate_deck(&deck), Ok(()));
    }

    #[test]
    fn basic_energy_is_unlimited() {
        let deck = deck_of(60, vec![]); // 60 Basic Fire Energy
        assert_eq!(PokemonTcg.validate_deck(&deck), Ok(()));
    }

    #[test]
    fn special_energy_is_limited() {
        let dte = Card::new("Double Turbo Energy", "BRS", "151", CardCategory::Energy, false);
        let deck = deck_of(60, vec![(dte, 5)]);
        assert!(PokemonTcg.validate_deck(&deck).is_err());
    }

    #[test]
    fn different_names_are_counted_separately() {
        // "Charizard" and "Charizard ex" are different cards.
        let deck = deck_of(
            60,
            vec![(pokemon("Charizard", "OBF", "1"), 4), (pokemon("Charizard ex", "OBF", "125"), 4)],
        );
        assert_eq!(PokemonTcg.validate_deck(&deck), Ok(()));
    }

    #[test]
    fn reports_all_problems_in_a_stable_order() {
        let mut deck = Deck::new("T");
        deck.add_card(trainer("Ultra Ball", "SVI", "196"), 6);
        deck.add_card(trainer("Arven", "SVI", "166"), 5);
        let errors = PokemonTcg.validate_deck(&deck).unwrap_err();
        assert_eq!(
            errors,
            vec![
                "Deck must contain 60 cards (currently has 11).".to_string(),
                "Too many copies of 'Arven' (5 found, max 4 allowed).".to_string(),
                "Too many copies of 'Ultra Ball' (6 found, max 4 allowed).".to_string(),
            ]
        );
    }
}
