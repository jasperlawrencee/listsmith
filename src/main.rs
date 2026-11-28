//! Thin terminal harness for quick testing. All logic lives in the library (`src/lib.rs`).

use deck_reveal::{Card, CardCategory, Deck, DeckDiff, PokemonTcg, TcgRules};

/// Pretty-prints a comparison report to the terminal.
/// Presentation lives here (not in the library) so a GUI can render `DeckDiff` its own way.
fn print_report(diff: &DeckDiff) {
    println!("====================================================");
    println!(" DECK_REVEALS XD | Comparison Report");
    println!(" Base:    {}", diff.base_name);
    println!(" Variant: {}", diff.variant_name);
    println!("====================================================\n");

    print_section("[-] CARDS TO CUT (Should Go):", &diff.cut, "-");
    print_section("\n[+] CARDS TO ADD (Come In):", &diff.added, "+");
    print_section("\n[=] CARDS REMAINING (Core Engine):", &diff.remaining, " ");

    println!("\n====================================================");
}

fn print_section(title: &str, cards: &[(Card, u32)], sign: &str) {
    println!("{}", title);
    if cards.is_empty() {
        println!("    None");
    }
    for (card, qty) in cards {
        println!("    {}{}x {}", sign, qty, card);
    }
}

fn main() {
    use CardCategory::{Energy, Pokemon, Trainer};

    // 1. Define some sample Pokémon cards
    let charizard_ex = Card::new("Charizard ex", "OBF", "125", Pokemon, false);
    let charmander = Card::new("Charmander", "MEW", "004", Pokemon, false);
    let rare_candy = Card::new("Rare Candy", "SVI", "191", Trainer, false);
    let pidgey = Card::new("Pidgey", "OBF", "162", Pokemon, false);
    let pidgeot_ex = Card::new("Pidgeot ex", "OBF", "164", Pokemon, false);
    let bibarel = Card::new("Bibarel", "BRS", "121", Pokemon, false);
    let bidoof = Card::new("Bidoof", "CRZ", "111", Pokemon, false);
    let iono = Card::new("Iono", "PAL", "185", Trainer, false);
    let fire_energy = Card::new("Basic Fire Energy", "SVE", "002", Energy, true);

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
    variant_deck.add_card(charmander.clone(), 3); // Cut 1
    variant_deck.add_card(rare_candy.clone(), 4); // Unchanged
    variant_deck.add_card(pidgey.clone(), 2); // Added 2
    variant_deck.add_card(pidgeot_ex.clone(), 2); // Added 2
    variant_deck.add_card(iono.clone(), 3); // Cut 1
    variant_deck.add_card(fire_energy.clone(), 6); // Cut 2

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
    print_report(&diff);
}
