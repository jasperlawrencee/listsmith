//! Deck comparison.

use std::hash::Hash;

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use crate::card::Card;
use crate::deck::Deck;

/// How cards are matched up between the two decks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiffMode {
    /// Group by card name: different printings of the same card count as the
    /// same card (e.g. `Charizard ex OBF 125` vs `Charizard ex PAF 54`).
    /// Use this for "what changes in how the deck plays?".
    Functional,
    /// Group by exact printing (name + set + number).
    /// Use this for "which physical cards do I pull from my binder?".
    ExactPrinting,
}

/// A card whose count stayed the same but whose printings changed
/// (only reported in `Functional` mode).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PrintingSwap {
    pub name: String,
    /// Printings (and how many copies) that leave the deck.
    pub from: Vec<(Card, u32)>,
    /// Printings (and how many copies) that replace them.
    pub to: Vec<(Card, u32)>,
}

/// Holds the comparison results between a Base Deck and a Variant Deck.
///
/// All lists follow deck order: cards from the base deck in its order,
/// then cards only in the variant, in the variant's order.
///
/// In `Functional` mode each entry's `Card` is a representative printing
/// (the first one found); only its `name` is meaningful there.
#[derive(Debug, Serialize)]
pub struct DeckDiff {
    pub base_name: String,
    pub variant_name: String,
    pub mode: DiffMode,
    pub remaining: Vec<(Card, u32)>, // Cards that stay in the deck
    pub cut: Vec<(Card, u32)>,       // Cards to remove (or reduce)
    pub added: Vec<(Card, u32)>,     // Cards to bring in (or increase)
    /// Same card, different printing. Always empty in `ExactPrinting` mode,
    /// where a swap shows up as a cut plus an add instead.
    pub printing_swaps: Vec<PrintingSwap>,
    /// The same comparison for the sideboards. `None` when neither deck has one.
    pub sideboard: Option<Box<DeckDiff>>,
}

impl DeckDiff {
    /// Compares `base` against `variant` using the given `mode`.
    /// Notice we pass references (`&Deck`) so we borrow the decks without destroying them.
    pub fn compare(base: &Deck, variant: &Deck, mode: DiffMode) -> Self {
        let mut diff = Self {
            base_name: base.name.clone(),
            variant_name: variant.name.clone(),
            mode,
            remaining: Vec::new(),
            cut: Vec::new(),
            added: Vec::new(),
            printing_swaps: Vec::new(),
            sideboard: None,
        };

        match mode {
            DiffMode::ExactPrinting => diff.fill(base, variant, |card| card.clone()),
            DiffMode::Functional => {
                diff.fill(base, variant, |card| card.name.clone());
                diff.printing_swaps = find_printing_swaps(base, variant);
            }
        }
        if !base.sideboard.is_empty() || !variant.sideboard.is_empty() {
            diff.sideboard = Some(Box::new(Self::compare(&sideboard_of(base), &sideboard_of(variant), mode)));
        }
        diff
    }

    /// The shared comparison logic. `key` decides which cards count as "the same":
    /// the whole `Card` for exact mode, just the name for functional mode.
    fn fill<K: Hash + Eq>(&mut self, base: &Deck, variant: &Deck, key: impl Fn(&Card) -> K) {
        let base_groups = group_by(base, &key);
        let variant_groups = group_by(variant, &key);

        // Base keys first (in base order), then keys only in the variant.
        let keys = base_groups
            .keys()
            .chain(variant_groups.keys().filter(|k| !base_groups.contains_key(*k)));

        for k in keys {
            let base_entry = base_groups.get(k);
            let var_entry = variant_groups.get(k);
            let base_qty = base_entry.map_or(0, |(_, q)| *q);
            let var_qty = var_entry.map_or(0, |(_, q)| *q);

            // Prefer the base deck's printing for what stays or goes,
            // and the variant's printing for what comes in.
            let base_card = base_entry.or(var_entry).map(|(c, _)| c.clone()).unwrap();
            let var_card = var_entry.or(base_entry).map(|(c, _)| c.clone()).unwrap();

            let kept = base_qty.min(var_qty);
            if kept > 0 {
                self.remaining.push((base_card.clone(), kept));
            }
            if base_qty > var_qty {
                self.cut.push((base_card, base_qty - var_qty));
            } else if var_qty > base_qty {
                self.added.push((var_card, var_qty - base_qty));
            }
        }
    }
}

/// The sideboard as a deck of its own, so it can be compared the same way.
fn sideboard_of(deck: &Deck) -> Deck {
    Deck { cards: deck.sideboard.clone(), sideboard: IndexMap::new(), ..deck.clone() }
}

/// Groups a deck's cards by `key`, summing quantities. The first card seen
/// for each key is kept as its representative; deck order is preserved.
fn group_by<K: Hash + Eq>(deck: &Deck, key: impl Fn(&Card) -> K) -> IndexMap<K, (Card, u32)> {
    let mut groups: IndexMap<K, (Card, u32)> = IndexMap::new();
    for (card, &qty) in &deck.cards {
        groups.entry(key(card)).or_insert_with(|| (card.clone(), 0)).1 += qty;
    }
    groups
}

/// For each card name in both decks, finds printings that went down in count
/// and printings that went up. If both exist, that's a printing swap.
fn find_printing_swaps(base: &Deck, variant: &Deck) -> Vec<PrintingSwap> {
    let mut swaps = Vec::new();
    let names = group_by(base, |c| c.name.clone());

    for name in names.keys() {
        let mut from = Vec::new();
        let mut to = Vec::new();

        let base_prints = base.cards.iter().filter(|(c, _)| &c.name == name);
        for (card, &base_qty) in base_prints {
            let var_qty = variant.cards.get(card).copied().unwrap_or(0);
            if base_qty > var_qty {
                from.push((card.clone(), base_qty - var_qty));
            }
        }
        let var_prints = variant.cards.iter().filter(|(c, _)| &c.name == name);
        for (card, &var_qty) in var_prints {
            let base_qty = base.cards.get(card).copied().unwrap_or(0);
            if var_qty > base_qty {
                to.push((card.clone(), var_qty - base_qty));
            }
        }

        if !from.is_empty() && !to.is_empty() {
            swaps.push(PrintingSwap { name: name.clone(), from, to });
        }
    }
    swaps
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::CardCategory;
    use crate::parser::{DeckParser, PtcglParser};

    fn deck(list: &str) -> Deck {
        PtcglParser.parse_str(list, "T").unwrap()
    }

    /// Compact view of a diff list: (name, set, qty).
    fn rows(list: &[(Card, u32)]) -> Vec<(&str, &str, u32)> {
        list.iter().map(|(c, q)| (c.name.as_str(), c.set_code.as_str(), *q)).collect()
    }

    const BASE: &str = "\
Pokémon: 7
3 Charizard ex OBF 125
4 Charmander MEW 4
Trainer: 8
4 Arven SVI 166
4 Iono PAL 185
";

    // Charizard: 1 copy re-printed. Charmander: -1. Arven: all 4 swapped to full art.
    // Iono: 2 swapped + 1 extra. Pidgey: new.
    const VARIANT: &str = "\
Pokémon: 8
2 Charizard ex OBF 125
1 Charizard ex PAF 54
3 Charmander MEW 4
2 Pidgey OBF 162
Trainer: 9
4 Arven OBF 235
2 Iono PAL 185
3 Iono PAL 269
";

    #[test]
    fn exact_mode_treats_reprints_as_cut_and_add() {
        let diff = DeckDiff::compare(&deck(BASE), &deck(VARIANT), DiffMode::ExactPrinting);
        assert_eq!(
            rows(&diff.cut),
            vec![("Charizard ex", "OBF", 1), ("Charmander", "MEW", 1), ("Arven", "SVI", 4), ("Iono", "PAL", 2)]
        );
        assert_eq!(
            rows(&diff.added),
            vec![("Charizard ex", "PAF", 1), ("Pidgey", "OBF", 2), ("Arven", "OBF", 4), ("Iono", "PAL", 3)]
        );
        assert!(diff.printing_swaps.is_empty());
    }

    #[test]
    fn functional_mode_ignores_reprints() {
        let diff = DeckDiff::compare(&deck(BASE), &deck(VARIANT), DiffMode::Functional);
        let names = |l: &[(Card, u32)]| l.iter().map(|(c, q)| (c.name.clone(), *q)).collect::<Vec<_>>();

        assert_eq!(names(&diff.cut), vec![("Charmander".to_string(), 1)]);
        // Iono is in the base deck, so it comes before the brand-new Pidgey.
        assert_eq!(names(&diff.added), vec![("Iono".to_string(), 1), ("Pidgey".to_string(), 2)]);
        assert_eq!(
            names(&diff.remaining),
            vec![
                ("Charizard ex".to_string(), 3),
                ("Charmander".to_string(), 3),
                ("Arven".to_string(), 4),
                ("Iono".to_string(), 4),
            ]
        );
    }

    #[test]
    fn functional_mode_reports_printing_swaps() {
        let diff = DeckDiff::compare(&deck(BASE), &deck(VARIANT), DiffMode::Functional);
        let swaps: Vec<_> = diff
            .printing_swaps
            .iter()
            .map(|s| (s.name.as_str(), rows(&s.from), rows(&s.to)))
            .collect();
        assert_eq!(
            swaps,
            vec![
                ("Charizard ex", vec![("Charizard ex", "OBF", 1)], vec![("Charizard ex", "PAF", 1)]),
                ("Arven", vec![("Arven", "SVI", 4)], vec![("Arven", "OBF", 4)]),
                ("Iono", vec![("Iono", "PAL", 2)], vec![("Iono", "PAL", 3)]),
            ]
        );
    }

    #[test]
    fn count_change_without_new_printing_is_not_a_swap() {
        let diff = DeckDiff::compare(&deck(BASE), &deck(VARIANT), DiffMode::Functional);
        assert!(!diff.printing_swaps.iter().any(|s| s.name == "Charmander"));
    }

    #[test]
    fn identical_decks_have_no_changes() {
        for mode in [DiffMode::Functional, DiffMode::ExactPrinting] {
            let diff = DeckDiff::compare(&deck(BASE), &deck(BASE), mode);
            assert!(diff.cut.is_empty() && diff.added.is_empty() && diff.printing_swaps.is_empty());
            assert_eq!(diff.remaining.len(), 4);
        }
    }

    #[test]
    fn sideboards_are_compared_separately() {
        let negate = Card::new("Negate", "M20", "69", CardCategory::Other("Instant".into()), false);
        let duress = Card::new("Duress", "XLN", "105", CardCategory::Other("Sorcery".into()), false);
        let mut base = deck(BASE);
        base.add_sideboard_card(negate.clone(), 2);
        let mut variant = deck(BASE);
        variant.add_sideboard_card(negate.clone(), 1);
        variant.add_sideboard_card(duress.clone(), 3);

        let diff = DeckDiff::compare(&base, &variant, DiffMode::Functional);
        // Main decks are identical; only the sideboard changed.
        assert!(diff.cut.is_empty() && diff.added.is_empty());
        let side = diff.sideboard.expect("sideboard diff");
        assert_eq!(side.cut, vec![(negate.clone(), 1)]);
        assert_eq!(side.added, vec![(duress, 3)]);
        assert_eq!(side.remaining, vec![(negate, 1)]);
        assert!(side.sideboard.is_none());
    }

    #[test]
    fn decks_without_sideboards_have_no_sideboard_diff() {
        let diff = DeckDiff::compare(&deck(BASE), &deck(VARIANT), DiffMode::Functional);
        assert!(diff.sideboard.is_none());
    }

    #[test]
    fn empty_base_adds_everything_in_variant_order() {
        let diff = DeckDiff::compare(&Deck::new("Empty"), &deck(VARIANT), DiffMode::ExactPrinting);
        assert!(diff.cut.is_empty() && diff.remaining.is_empty());
        assert_eq!(diff.added.len(), 7);
        assert_eq!(diff.added[0].0.name, "Charizard ex");
        assert_eq!(diff.added[6].0.collector_number, "269");
    }
}
