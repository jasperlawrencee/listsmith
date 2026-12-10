//! End-to-end test of the full pipeline on real 60-card lists, using only the
//! public library API (the same calls a GUI would make):
//! file -> parse -> validate -> diff (both modes) -> save/load -> export.

use std::fs;
use std::path::{Path, PathBuf};

use listsmith::{
    Card, CardCategory, CardDatabase, Date, Deck, DeckDiff, DeckLibrary, DeckParser, DiffMode,
    PokemonTcg, PtcglParser, STANDARD_2026, Severity, TcgRules, is_legal,
};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join(name)
}

fn load(name: &str) -> Deck {
    PtcglParser.parse_file(&fixture(name)).unwrap()
}

/// Fixture text with `\n` line endings (git may check files out with `\r\n`).
fn fixture_text(name: &str) -> String {
    fs::read_to_string(fixture(name)).unwrap().replace("\r\n", "\n")
}

fn names(list: &[(Card, u32)]) -> Vec<(&str, u32)> {
    list.iter().map(|(c, q)| (c.name.as_str(), *q)).collect()
}

fn printings(list: &[(Card, u32)]) -> Vec<(&str, &str, &str, u32)> {
    list.iter()
        .map(|(c, q)| (c.name.as_str(), c.set_code.as_str(), c.collector_number.as_str(), *q))
        .collect()
}

#[test]
fn parses_real_lists_from_files() {
    let pidgeot = load("charizard_pidgeot.txt");
    assert_eq!(pidgeot.name, "charizard_pidgeot");
    assert_eq!(pidgeot.total_cards(), 60);
    assert_eq!(pidgeot.cards.len(), 22);

    let bibarel = load("charizard_bibarel.txt");
    assert_eq!(bibarel.total_cards(), 60);

    let jet = bibarel.cards.keys().find(|c| c.name == "Jet Energy").unwrap();
    assert_eq!(jet.category, CardCategory::Energy);
    assert!(!jet.unlimited);
}

/// Checks against the current Standard format with the bundled card data.
/// The date is pinned so the test doesn't change as new sets come out.
fn standard() -> PokemonTcg<'static> {
    PokemonTcg::new(CardDatabase::bundled(), &STANDARD_2026, Date::parse("2026-11-28").unwrap())
}

#[test]
fn current_standard_list_is_legal() {
    let issues = standard().validate_deck(&load("mega_lucario.txt"));
    assert!(issues.is_empty(), "unexpected issues: {:#?}", issues);
}

#[test]
fn newest_set_delta_reign_is_legal() {
    // Delta Reign (DLR, regulation mark J) was released 2026-11-06 and became
    // tournament-legal on 2026-11-20. TCGdex had no marks for it; the card data
    // gets them from pokemontcg.io.
    let mut list = fixture_text("mega_lucario.txt");
    list = list
        .replace("3 Switch MEG 130", "1 Switch MEG 130\n2 Tasty Rice Ball DLR 101")
        .replace("2 Hilda WHT 84", "1 Hilda WHT 84\n1 Zinnia's Trust DLR 103")
        .replace("2 Solrock MEG 75", "1 Solrock MEG 75\n1 Heat Rotom ex DLR 23");
    let deck = PtcglParser.parse_str(&list, "Lucario + Delta Reign").unwrap();
    assert_eq!(deck.total_cards(), 60);

    let issues = standard().validate_deck(&deck);
    assert!(issues.is_empty(), "unexpected issues: {:#?}", issues);

    // Before its tournament-legal date, the set gets a warning (not an error).
    let early = PokemonTcg::new(CardDatabase::bundled(), &STANDARD_2026, Date::parse("2026-11-10").unwrap());
    let issues = early.validate_deck(&deck);
    assert!(is_legal(&issues));
    assert_eq!(issues.len(), 1);
    assert!(issues[0].message.starts_with("Delta Reign cards become tournament-legal on 2026-11-20"));
}

#[test]
fn pre_rotation_list_is_flagged_card_by_card() {
    // A 2025 list: built around regulation-mark G cards that rotated on 2026-04-10.
    let issues = standard().validate_deck(&load("charizard_pidgeot.txt"));
    assert!(!is_legal(&issues));
    let flagged: Vec<&str> = issues
        .iter()
        .filter(|i| i.severity == Severity::Error)
        .map(|i| i.message.split(" (").next().unwrap())
        .collect();

    // Every card is in the card data, including the Sword & Shield ones.
    let notes: Vec<_> = issues.iter().filter(|i| i.severity == Severity::Warning).collect();
    assert!(notes.is_empty(), "unexpected warnings: {:#?}", notes);

    // Rotated with no legal reprint (G marks, and F marks from Sword & Shield).
    for name in ["Charizard ex", "Iono", "Arven", "Nest Ball", "Counter Catcher", "Rotom V", "Lumineon V"] {
        assert!(flagged.contains(&name), "{} should be flagged; got {:?}", name, flagged);
    }
    // Old printings that stay legal through a Mega Evolution-era reprint,
    // H-mark cards, and Basic Energy.
    for name in ["Ultra Ball", "Rare Candy", "Boss's Orders", "Buddy-Buddy Poffin", "Basic {R} Energy"] {
        assert!(!flagged.contains(&name), "{} should be legal; got {:?}", name, flagged);
    }
}

#[test]
fn functional_diff_shows_only_gameplay_changes() {
    let base = load("charizard_pidgeot.txt");
    let variant = load("charizard_bibarel.txt");
    let diff = DeckDiff::compare(&base, &variant, DiffMode::Functional);

    assert_eq!(names(&diff.cut), vec![("Pidgey", 2), ("Pidgeot ex", 2), ("Forest Seal Stone", 1)]);
    assert_eq!(names(&diff.added), vec![("Bidoof", 2), ("Bibarel", 2), ("Jet Energy", 1)]);

    // Charizard ex (1 reprinted) and Arven (all 4 reprinted) are not cut or added...
    assert!(!diff.cut.iter().any(|(c, _)| c.name == "Arven" || c.name == "Charizard ex"));
    // ...they show up as printing swaps instead.
    let swapped: Vec<_> = diff.printing_swaps.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(swapped, vec!["Charizard ex", "Arven"]);

    let cut: u32 = diff.cut.iter().map(|(_, q)| q).sum();
    let added: u32 = diff.added.iter().map(|(_, q)| q).sum();
    assert_eq!(cut, added, "both decks are 60 cards, so cuts and adds must balance");
}

#[test]
fn exact_diff_lists_binder_pulls() {
    let base = load("charizard_pidgeot.txt");
    let variant = load("charizard_bibarel.txt");
    let diff = DeckDiff::compare(&base, &variant, DiffMode::ExactPrinting);

    assert_eq!(
        printings(&diff.cut),
        vec![
            ("Charizard ex", "OBF", "125", 1),
            ("Pidgey", "OBF", "162", 2),
            ("Pidgeot ex", "OBF", "164", 2),
            ("Arven", "SVI", "166", 4),
            ("Forest Seal Stone", "SIT", "156", 1),
        ]
    );
    assert_eq!(
        printings(&diff.added),
        vec![
            ("Charizard ex", "PAF", "54", 1),
            ("Bidoof", "CRZ", "111", 2),
            ("Bibarel", "BRS", "121", 2),
            ("Arven", "OBF", "235", 4),
            ("Jet Energy", "PAL", "190", 1),
        ]
    );
    assert!(diff.printing_swaps.is_empty());
}

#[test]
fn export_reproduces_the_original_file() {
    for name in ["charizard_pidgeot.txt", "charizard_bibarel.txt"] {
        assert_eq!(load(name).export_ptcgl(), fixture_text(name), "{} export differs", name);
    }
}

#[test]
fn library_round_trip_then_export() {
    let dir = std::env::temp_dir().join(format!("listsmith_e2e_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let library = DeckLibrary::open(&dir).unwrap();

    let original = load("charizard_bibarel.txt");
    library.save(&original).unwrap();
    let reloaded = library.load(&original.name).unwrap();

    // Saved and reloaded deck diffs as identical and exports the same text.
    let diff = DeckDiff::compare(&original, &reloaded, DiffMode::ExactPrinting);
    assert!(diff.cut.is_empty() && diff.added.is_empty());
    assert_eq!(reloaded.export_ptcgl(), fixture_text("charizard_bibarel.txt"));
    // Saving must not change how the deck is judged (categories, energy flags...).
    assert_eq!(standard().validate_deck(&reloaded), standard().validate_deck(&original));

    fs::remove_dir_all(dir).ok();
}

/// A Magic deck through the same pipeline, checked against the bundled Scryfall data.
/// Kumano Faces Kakkazan is listed by its front face only, as Arena does.
#[test]
fn magic_arena_list_against_bundled_card_data() {
    use listsmith::{ArenaParser, MagicRules, MtgCardDb, MtgFormat};

    let base = ArenaParser
        .parse_str(
            "Deck\n4 Monastery Swiftspear (KTK) 118\n4 Kumano Faces Kakkazan (NEO) 152\n\
             4 Fable of the Mirror-Breaker (NEO) 141\n4 Play with Fire (MID) 154\n\
             4 Lightning Strike (M19) 152\n40 Mountain (FDN) 279\n\nSideboard\n2 Lightning Strike (M19) 152\n",
            "Base",
        )
        .unwrap();
    let pioneer = MagicRules::new(MtgCardDb::bundled(), MtgFormat::Pioneer);
    let issues = pioneer.validate_deck(&base);
    // 6 Lightning Strike across main deck and sideboard is the only problem.
    assert_eq!(
        issues.iter().map(|i| i.message.as_str()).collect::<Vec<_>>(),
        ["Too many copies of 'Lightning Strike' (6 found, max 4 allowed)."]
    );

    let standard = MagicRules::new(MtgCardDb::bundled(), MtgFormat::Standard);
    assert!(!is_legal(&standard.validate_deck(&base)), "Swiftspear and friends aren't in Standard");

    let mut variant = base.clone();
    variant.sideboard.clear();
    variant.add_sideboard_card(Card::new("Bloodstained Mire", "KTK", "230", CardCategory::Other("Land".into()), false), 1);
    assert!(pioneer.validate_deck(&variant).iter().any(|i| i.message == "'Bloodstained Mire' is banned in Pioneer."));

    let diff = DeckDiff::compare(&base, &variant, DiffMode::Functional);
    assert!(diff.cut.is_empty() && diff.added.is_empty());
    let side = diff.sideboard.unwrap();
    assert_eq!(names(&side.cut), [("Lightning Strike", 2)]);
    assert_eq!(names(&side.added), [("Bloodstained Mire", 1)]);
}
