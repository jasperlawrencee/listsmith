//! Exporters: turn a `Deck` back into text other tools understand.

use crate::card::{Card, CardCategory};
use crate::deck::Deck;

impl Deck {
    /// Formats the deck as a Pokémon TCG Live clipboard export, which can be
    /// pasted straight into the game's deck import screen:
    ///
    /// ```text
    /// Pokémon: 3
    /// 3 Charizard ex OBF 125
    ///
    /// Trainer: 4
    /// 4 Rare Candy SVI 191
    ///
    /// Energy: 8
    /// 8 Basic {R} Energy SVE 2
    ///
    /// Total Cards: 15
    /// ```
    ///
    /// - Empty sections are left out.
    /// - Cards within a section keep the deck's order (the order they were
    ///   added or parsed in), so a parsed list exports in its original order.
    /// - Cards with an `Other` category are written first, before any header.
    ///   `PtcglParser` reads them back as `Other("Unknown")`, so a custom
    ///   `Other` label does not survive a round trip.
    pub fn export_ptcgl(&self) -> String {
        let mut out = String::new();

        let other = self.section(|c| matches!(c, CardCategory::Other(_)));
        for (card, qty) in &other {
            out.push_str(&card_line(card, *qty));
        }
        if !other.is_empty() {
            out.push('\n');
        }

        let sections = [
            ("Pokémon", CardCategory::Pokemon),
            ("Trainer", CardCategory::Trainer),
            ("Energy", CardCategory::Energy),
        ];
        for (header, category) in sections {
            let cards = self.section(|c| *c == category);
            if cards.is_empty() {
                continue;
            }
            let count: u32 = cards.iter().map(|(_, qty)| qty).sum();
            out.push_str(&format!("{}: {}\n", header, count));
            for (card, qty) in &cards {
                out.push_str(&card_line(card, *qty));
            }
            out.push('\n');
        }

        out.push_str(&format!("Total Cards: {}\n", self.total_cards()));
        out
    }

    /// Cards whose category matches `pred`, in deck order.
    fn section(&self, pred: impl Fn(&CardCategory) -> bool) -> Vec<(&Card, u32)> {
        self.cards
            .iter()
            .filter(|(card, _)| pred(&card.category))
            .map(|(card, qty)| (card, *qty))
            .collect()
    }
}

fn card_line(card: &Card, qty: u32) -> String {
    format!("{} {} {} {}\n", qty, card.name, card.set_code, card.collector_number)
}

#[cfg(test)]
mod tests {
    use crate::card::{Card, CardCategory};
    use crate::deck::Deck;
    use crate::parser::{DeckParser, PtcglParser};

    /// Everything about a deck's contents, in a comparable form.
    /// (`Card`'s `==` ignores category and basic-energy flag, so compare them explicitly.)
    fn snapshot(deck: &Deck) -> Vec<(String, String, String, CardCategory, bool, u32)> {
        let mut rows: Vec<_> = deck
            .cards
            .iter()
            .map(|(c, q)| {
                (
                    c.name.clone(),
                    c.set_code.clone(),
                    c.collector_number.clone(),
                    c.category.clone(),
                    c.is_basic_energy,
                    *q,
                )
            })
            .collect();
        rows.sort_by(|a, b| (&a.0, &a.1, &a.2).cmp(&(&b.0, &b.1, &b.2)));
        rows
    }

    const SAMPLE: &str = "\
Pokémon: 5
3 Charizard ex OBF 125
2 Pidgey OBF 162

Trainer: 6
2 Professor's Research PR-SV 122
4 Rare Candy SVI 191

Energy: 10
8 Basic {R} Energy SVE 2
2 Double Turbo Energy BRS 151

Total Cards: 21
";

    #[test]
    fn exports_expected_text() {
        let deck = PtcglParser.parse_str(SAMPLE, "T").unwrap();
        // SAMPLE is already in export order, so the output should match it exactly.
        assert_eq!(deck.export_ptcgl(), SAMPLE);
    }

    #[test]
    fn keeps_original_card_order() {
        // Deliberately not alphabetical.
        let list = "\
Trainer: 9
4 Ultra Ball SVI 196
3 Iono PAL 185
2 Boss's Orders PAL 172

Total Cards: 9
";
        let deck = PtcglParser.parse_str(list, "T").unwrap();
        assert_eq!(deck.export_ptcgl(), list);
    }

    #[test]
    fn round_trip_preserves_deck() {
        let original = PtcglParser.parse_str(SAMPLE, "T").unwrap();
        let reparsed = PtcglParser.parse_str(&original.export_ptcgl(), "T").unwrap();
        assert_eq!(snapshot(&original), snapshot(&reparsed));
    }

    #[test]
    fn round_trip_of_hand_built_deck() {
        let mut deck = Deck::new("Hand built");
        deck.add_card(Card::new("Iono", "PAL", "185", CardCategory::Trainer, false), 4);
        deck.add_card(Card::new("Basic Fire Energy", "SVE", "002", CardCategory::Energy, true), 7);
        deck.add_card(Card::new("Jet Energy", "PAL", "190", CardCategory::Energy, false), 1);
        deck.add_card(Card::new("Mystery Card", "XYZ", "1", CardCategory::Other("Unknown".into()), false), 1);

        let reparsed = PtcglParser.parse_str(&deck.export_ptcgl(), "Hand built").unwrap();
        assert_eq!(snapshot(&deck), snapshot(&reparsed));
    }

    #[test]
    fn skips_empty_sections_and_writes_other_first() {
        let mut deck = Deck::new("T");
        deck.add_card(Card::new("Iono", "PAL", "185", CardCategory::Trainer, false), 2);
        deck.add_card(Card::new("Mystery Card", "XYZ", "1", CardCategory::Other("Unknown".into()), false), 1);

        let text = deck.export_ptcgl();
        assert_eq!(text, "1 Mystery Card XYZ 1\n\nTrainer: 2\n2 Iono PAL 185\n\nTotal Cards: 3\n");
        assert!(!text.contains("Pokémon:"));
        assert!(!text.contains("Energy:"));
    }

    #[test]
    fn empty_deck_exports_only_total() {
        assert_eq!(Deck::new("Empty").export_ptcgl(), "Total Cards: 0\n");
    }
}
