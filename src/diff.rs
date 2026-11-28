use std::collections::HashSet;

use crate::card::Card;
use crate::deck::Deck;

/// Holds the comparison results between a Base Deck and a Variant Deck.
///
/// NOTE: currently compares exact printings only. Functional (group-by-name)
/// mode is roadmap Step 5.
#[derive(Debug)]
pub struct DeckDiff {
    pub base_name: String,
    pub variant_name: String,
    pub remaining: Vec<(Card, u32)>, // Cards that stay in the deck
    pub cut: Vec<(Card, u32)>,       // Cards to remove (or reduce)
    pub added: Vec<(Card, u32)>,     // Cards to bring in (or increase)
}

impl DeckDiff {
    /// Compares `base` against `variant` and returns a structured `DeckDiff`.
    /// Notice we pass references (`&Deck`) so we borrow the decks without destroying them.
    pub fn compare(base: &Deck, variant: &Deck) -> Self {
        let mut remaining = Vec::new();
        let mut cut = Vec::new();
        let mut added = Vec::new();

        // Collect all unique cards across both decks using a HashSet.
        let mut all_cards: HashSet<&Card> = HashSet::new();
        all_cards.extend(base.cards.keys());
        all_cards.extend(variant.cards.keys());

        for card in all_cards {
            // `.copied().unwrap_or(0)` safely gets the count, or 0 if the card isn't in that deck.
            let base_qty = base.cards.get(card).copied().unwrap_or(0);
            let var_qty = variant.cards.get(card).copied().unwrap_or(0);

            if base_qty == var_qty {
                // Unchanged: All copies remain
                remaining.push((card.clone(), base_qty));
            } else if var_qty > base_qty {
                // Increased: Original copies remain, difference comes in
                if base_qty > 0 {
                    remaining.push((card.clone(), base_qty));
                }
                added.push((card.clone(), var_qty - base_qty));
            } else {
                // Decreased (var_qty < base_qty): Variant copies remain, difference goes
                if var_qty > 0 {
                    remaining.push((card.clone(), var_qty));
                }
                cut.push((card.clone(), base_qty - var_qty));
            }
        }

        // Sort by name, then printing, for clean, predictable output.
        let key = |c: &Card| (c.name.clone(), c.set_code.clone(), c.collector_number.clone());
        remaining.sort_by_key(|(c, _)| key(c));
        cut.sort_by_key(|(c, _)| key(c));
        added.sort_by_key(|(c, _)| key(c));

        Self {
            base_name: base.name.clone(),
            variant_name: variant.name.clone(),
            remaining,
            cut,
            added,
        }
    }
}
