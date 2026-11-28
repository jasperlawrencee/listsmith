//! Thin terminal harness for quick testing. All logic lives in the library (`src/lib.rs`).

use deck_reveal::{
    Card, Deck, DeckDiff, DeckLibrary, DeckParser, DiffMode, PokemonTcg, PtcglParser, Severity,
    TcgRules,
};

/// Pretty-prints a comparison report to the terminal.
/// Presentation lives here (not in the library) so a GUI can render `DeckDiff` its own way.
fn print_report(diff: &DeckDiff) {
    let mode = match diff.mode {
        DiffMode::Functional => "Functional (printings merged)",
        DiffMode::ExactPrinting => "Exact Printing (binder)",
    };
    // In functional mode the printing isn't meaningful, so show names only.
    let show_printing = diff.mode == DiffMode::ExactPrinting;

    println!("====================================================");
    println!(" DECK_REVEALS XD | Comparison Report");
    println!(" Base:    {}", diff.base_name);
    println!(" Variant: {}", diff.variant_name);
    println!(" Mode:    {}", mode);
    println!("====================================================\n");

    print_section("[-] CARDS TO CUT (Should Go):", &diff.cut, "-", show_printing);
    print_section("\n[+] CARDS TO ADD (Come In):", &diff.added, "+", show_printing);
    print_section("\n[=] CARDS REMAINING (Core Engine):", &diff.remaining, " ", show_printing);

    if !diff.printing_swaps.is_empty() {
        println!("\n[~] PRINTING SWAPS (Same Card, Different Print):");
        for swap in &diff.printing_swaps {
            println!("    {}: {} -> {}", swap.name, printings(&swap.from), printings(&swap.to));
        }
    }

    println!("\n====================================================");
}

fn print_section(title: &str, cards: &[(Card, u32)], sign: &str, show_printing: bool) {
    println!("{}", title);
    if cards.is_empty() {
        println!("    None");
    }
    for (card, qty) in cards {
        if show_printing {
            println!("    {}{}x {}", sign, qty, card);
        } else {
            println!("    {}{}x {}", sign, qty, card.name);
        }
    }
}

/// "1x OBF 125, 2x PAF 54"
fn printings(list: &[(Card, u32)]) -> String {
    list.iter()
        .map(|(c, q)| format!("{}x {} {}", q, c.set_code, c.collector_number))
        .collect::<Vec<_>>()
        .join(", ")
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
2 Charizard ex OBF 125
1 Charizard ex PAF 54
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
    let rules = PokemonTcg::standard();
    println!(
        "Checking {} decks against {} (card data from {})...",
        rules.game_name(),
        rules.format_name(),
        rules.card_data().generated
    );
    let issues = rules.validate_deck(&variant_deck);
    if issues.is_empty() {
        println!("Variant Deck ({}) is legal.\n", variant_deck.name);
    } else {
        println!("Variant Deck ({}):", variant_deck.name);
        for issue in issues {
            let tag = match issue.severity {
                Severity::Error => "error",
                Severity::Warning => "warning",
            };
            println!("  [{}] {}", tag, issue.message);
        }
        println!();
    }

    // 3. Compare & Contrast, in both modes
    for mode in [DiffMode::Functional, DiffMode::ExactPrinting] {
        let diff = DeckDiff::compare(&base_deck, &variant_deck, mode);
        print_report(&diff);
        println!();
    }

    // 4. Export the variant back to PTCGL format, ready to paste into the game
    println!("Variant as PTCGL export:\n");
    print!("{}", variant_deck.export_ptcgl());

    // 5. Save both decks to a library folder and read them back
    let library_dir = std::env::temp_dir().join("deck_reveal_demo_library");
    let library = DeckLibrary::open(&library_dir).expect("could not open deck library");
    for deck in [&base_deck, &variant_deck] {
        library.save(deck).expect("could not save deck");
    }
    let listing = library.list().expect("could not list deck library");
    println!("\nSaved decks in {}:", library.dir().display());
    for entry in &listing.decks {
        println!("  * {} ({} cards) -> {}", entry.deck.name, entry.deck.total_cards(), entry.path.display());
    }
}
