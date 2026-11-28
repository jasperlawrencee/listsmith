use std::collections::HashMap;

use crate::card::Card;

/// Represents a Deck of cards using a HashMap mapping a Card to its quantity.
#[derive(Debug, Clone)]
pub struct Deck {
    pub name: String,
    pub cards: HashMap<Card, u32>,
}

impl Deck {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            cards: HashMap::new(),
        }
    }

    /// Adds a specified quantity of a card to the deck.
    pub fn add_card(&mut self, card: Card, quantity: u32) {
        if quantity > 0 {
            *self.cards.entry(card).or_insert(0) += quantity;
        }
    }

    /// Calculates the total number of cards in the deck.
    pub fn total_cards(&self) -> u32 {
        self.cards.values().sum()
    }
}
