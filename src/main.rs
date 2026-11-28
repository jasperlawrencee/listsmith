//! Thin terminal harness for quick testing. All logic lives in the library (`src/lib.rs`).

use deck_reveal::{Card, Deck, DeckDiff, DeckParser, PokemonTcg, PtcglParser, TcgRules};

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

// Sample Pokémon TCG Live clipboard exports (simplified lists for the demo).
const BASE_LIST: &str = "\
Pokémon: 11
3 Charizard ex OBF 125
4 Charmander MEW 4
2 Bidoof CRZ 111
2 Bibarel BRS 121

Trainer: 8
4 Rare Candy SVI 191
4 Iono PAL 185

Energy: 8
8 Basic {R} Energy SVE 2

Total Cards: 27
";

const VARIANT_LIST: &str = "\
Pokémon: 10
3 Charizard ex OBF 125
3 Charmander MEW 4
2 Pidgey OBF 162
2 Pidgeot ex OBF 164

Trainer: 7
4 Rare Candy SVI 191
3 Iono PAL 185

Energy: 6
6 Basic {R} Energy SVE 2

Total Cards: 23
";

/// Parses a decklist or exits with a readable error.
fn parse_or_exit(list: &str, name: &str) -> Deck {
    PtcglParser.parse_str(list, name).unwrap_or_else(|err| {
        eprintln!("Failed to parse '{}': {}", name, err);
        std::process::exit(1);
    })
}

fn main() {
    // 1. Parse both decks from Pokémon TCG Live clipboard exports
    let base_deck = parse_or_exit(BASE_LIST, "Charizard / Bibarel (Standard)");
    let variant_deck = parse_or_exit(VARIANT_LIST, "Charizard / Pidgeot Turbo");

    // 2. Validate decks using our scalable TCG Rules trait
    let rules = PokemonTcg;
    println!("Running validation for {}...", rules.game_name());
    if let Err(issues) = rules.validate_deck(&variant_deck) {
        println!("Note on Variant Deck ({}):", variant_deck.name);
        for issue in issues {
            println!("  * {}", issue);
        }
        println!();
    }

    // 3. Compare & Contrast!
    let diff = DeckDiff::compare(&base_deck, &variant_deck);
    print_report(&diff);

    // 4. Export the variant back to PTCGL format, ready to paste into the game
    println!("\nVariant as PTCGL export:\n");
    print!("{}", variant_deck.export_ptcgl());
}
