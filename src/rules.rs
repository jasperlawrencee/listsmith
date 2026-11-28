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
