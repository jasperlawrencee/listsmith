use std::collections::{HashMap, HashSet};
use std::fmt;

/// Represents a generic TCG card.
/// 
/// We derive `Debug`, `Clone`, `PartialEq`, `Eq`, and `Hash`.
/// `Eq` and `Hash` are required so we can use `Card` as a key in a `HashMap`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Card {
    pub name: String,
    pub set_code: String,
    pub collector_number: String,
    pub is_basic_energy: bool, // Specific helper for Pokemon rules
}

impl Card {
    /// Constructor for creating a new Card cleanly.
    pub fn new(name: &str, set_code: &str, collector_number: &str, is_basic_energy: bool) -> Self {
        Self {
            name: name.to_string(),
            set_code: set_code.to_string(),
            collector_number: collector_number.to_string(),
            is_basic_energy,
        }
    }
}

/// Implementing `Display` lets us format how a Card prints to the console cleanly.
impl fmt::Display for Card {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({} {})", self.name, self.set_code, self.collector_number)
    }
}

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

/// Holds the comparison results between a Base Deck and a Variant Deck.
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

        // Sort alphabetically by card name for clean, predictable output
        remaining.sort_by(|a, b| a.0.name.cmp(&b.0.name));
        cut.sort_by(|a, b| a.0.name.cmp(&b.0.name));
        added.sort_by(|a, b| a.0.name.cmp(&b.0.name));

        Self {
            base_name: base.name.clone(),
            variant_name: variant.name.clone(),
            remaining,
            cut,
            added,
        }
    }

    /// Pretty-prints the comparison report to the terminal.
    pub fn print_report(&self) {
        println!("====================================================");
        println!(" DECK_REVEALS XD | Comparison Report");
        println!(" Base:    {}", self.base_name);
        println!(" Variant: {}", self.variant_name);
        println!("====================================================\n");

        println!("[-] CARDS TO CUT (Should Go):");
        if self.cut.is_empty() {
            println!("    None");
        } else {
            for (card, qty) in &self.cut {
                println!("    -{}x {}", qty, card);
            }
        }

        println!("\n[+] CARDS TO ADD (Come In):");
        if self.added.is_empty() {
            println!("    None");
        } else {
            for (card, qty) in &self.added {
                println!("    +{}x {}", qty, card);
            }
        }

        println!("\n[=] CARDS REMAINING (Core Engine):");
        if self.remaining.is_empty() {
            println!("    None");
        } else {
            for (card, qty) in &self.remaining {
                println!("     {}x {}", qty, card);
            }
        }
        println!("\n====================================================");
    }
}

fn main() {
    // 1. Define some sample Pokémon cards
    let charizard_ex = Card::new("Charizard ex", "OBF", "125", false);
    let charmander = Card::new("Charmander", "MEW", "004", false);
    let rare_candy = Card::new("Rare Candy", "SVI", "191", false);
    let pidgey = Card::new("Pidgey", "OBF", "162", false);
    let pidgeot_ex = Card::new("Pidgeot ex", "OBF", "164", false);
    let bibarel = Card::new("Bibarel", "BRS", "121", false);
    let bidoof = Card::new("Bidoof", "CRZ", "111", false);
    let iono = Card::new("Iono", "PAL", "185", false);
    let fire_energy = Card::new("Basic Fire Energy", "SVE", "002", true);

    // 2. Build Base Deck: "Charizard / Bibarel" (Simplified list for demo)
    let mut base_deck = Deck::new("Charizard / Bibarel (Standard)");
    base_deck.add_card(charizard_ex.clone(), 3);
    base_deck.add_card(charmander.clone(), 4);
    base_deck.add_card(rare_candy.clone(), 4);
    base_deck.add_card(bidoof.clone(), 2);
    base_deck.add_card(bibarel.clone(), 2);
    base_deck.add_card(iono.clone(), 4);
    base_deck.add_card(fire_energy.clone(), 8);

    // 3. Build Variant Deck: "Charizard / Pidgeot ex"
    let mut variant_deck = Deck::new("Charizard / Pidgeot Turbo");
    variant_deck.add_card(charizard_ex.clone(), 3); // Unchanged
    variant_deck.add_card(charmander.clone(), 3);   // Cut 1
    variant_deck.add_card(rare_candy.clone(), 4);   // Unchanged
    variant_deck.add_card(pidgey.clone(), 2);       // Added 2
    variant_deck.add_card(pidgeot_ex.clone(), 2);   // Added 2
    variant_deck.add_card(iono.clone(), 3);         // Cut 1
    variant_deck.add_card(fire_energy.clone(), 6);  // Cut 2

    // 4. Validate decks using our scalable TCG Rules trait
    let rules = PokemonTcg;
    println!("Running validation for {}...", rules.game_name());
    if let Err(issues) = rules.validate_deck(&variant_deck) {
        println!("Note on Variant Deck ({}):", variant_deck.name);
        for issue in issues {
            println!("  * {}", issue);
        }
        println!();
    }

    // 5. Compare & Contrast!
    let diff = DeckDiff::compare(&base_deck, &variant_deck);
    diff.print_report();
}