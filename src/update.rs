//! Downloading card data (feature `update`).
//!
//! Used by the desktop app's "Check for new cards" button and by the
//! `update-cards` developer tool (`npm run update-cards`), which refreshes the
//! bundled `data/cards.json`.
//!
//! Sources:
//! 1. **TCGdex** (<https://tcgdex.dev>): every card in the Sword & Shield,
//!    Scarlet & Violet and Mega Evolution series, with attacks for reprint matching.
//! 2. **pokemontcg.io** (<https://pokemontcg.io>): fills gaps. TCGdex is often slow
//!    to add regulation marks for a new set (Delta Reign had none), so any set with
//!    unmarked cards is patched from pokemontcg.io: regulation mark, stage, Trainer
//!    type and ACE SPEC. Its "legalities" flags are *not* used: they still list
//!    rotated cards (e.g. Iono PAL 185) as Standard-legal.
//!
//! Updates are incremental: cards already in the existing data are reused, so
//! normally only new sets are downloaded card by card.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::carddb::{CardDatabase, CardRecord, SetInfo, normalize_number};
use crate::date::Date;

const TCGDEX: &str = "https://api.tcgdex.net/v2/en";
const PTCGIO: &str = "https://api.pokemontcg.io/v2";
/// TCGdex series covered by the card data.
const SERIES: [&str; 3] = ["swsh", "sv", "me"];
/// Sets TCGdex has no code for, mapped to the code Pokémon TCG Live exports.
const CODE_OVERRIDES: [(&str, &str); 1] = [("swshp", "PR-SW")];
const CONCURRENCY: usize = 8;

/// Where JSON comes from. Abstracted so the update logic can be tested offline.
pub trait JsonSource: Sync {
    fn get(&self, url: &str) -> Result<Value, String>;
}

/// Fetches over HTTPS, retrying with back-off (both APIs have flaky moments).
/// pokemontcg.io gets fewer attempts: it is only used to fill gaps, and a set
/// it can't serve simply keeps its TCGdex data.
pub struct HttpSource {
    agent: ureq::Agent,
    attempts: u32,
    gap_fill_attempts: u32,
}

impl HttpSource {
    pub fn new() -> Self {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(60)))
            .user_agent("deck-reveal-card-data-updater")
            .build()
            .into();
        Self { agent, attempts: 7, gap_fill_attempts: 3 }
    }
}

impl Default for HttpSource {
    fn default() -> Self {
        Self::new()
    }
}

impl JsonSource for HttpSource {
    fn get(&self, url: &str) -> Result<Value, String> {
        let attempts = if url.starts_with(PTCGIO) { self.gap_fill_attempts } else { self.attempts };
        let mut last_error = String::new();
        for attempt in 0..attempts {
            if attempt > 0 {
                // 1s, 2s, 4s ... 32s
                std::thread::sleep(Duration::from_millis(500 << attempt));
            }
            match self.agent.get(url).call() {
                Ok(mut res) => match res.body_mut().with_config().limit(50 * 1024 * 1024).read_json::<Value>() {
                    Ok(json) => return Ok(json),
                    Err(err) => last_error = err.to_string(),
                },
                Err(err) => last_error = err.to_string(),
            }
        }
        Err(format!("{}: {}", url, last_error))
    }
}

/// Progress reports, for a progress bar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "stage")]
pub enum Progress {
    ListingSets,
    FetchingCards { done: usize, total: usize },
    FillingGaps { set: String },
}

/// What an update changed.
#[derive(Debug, Clone, Default, Serialize)]
pub struct UpdateSummary {
    /// Total printings in the new data.
    pub cards: usize,
    /// Printings downloaded card by card (the rest were reused).
    pub fetched: usize,
    /// Names of sets that weren't in the previous data.
    pub new_sets: Vec<String>,
    /// Codes of sets whose missing regulation marks were filled from pokemontcg.io.
    pub filled_sets: Vec<String>,
    /// Codes of sets that needed filling but pokemontcg.io couldn't be reached.
    pub unavailable_sets: Vec<String>,
    /// Date stamp of the new data.
    pub generated: String,
}

// ---------- TCGdex response shapes ----------

#[derive(Deserialize)]
struct TdSeries {
    sets: Vec<TdBrief>,
}

#[derive(Deserialize)]
struct TdBrief {
    id: String,
}

#[derive(Deserialize)]
struct TdAbbreviation {
    official: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TdSet {
    id: String,
    name: String,
    release_date: Option<String>,
    abbreviation: Option<TdAbbreviation>,
    #[serde(default)]
    cards: Vec<TdSetCard>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TdSetCard {
    id: String,
    local_id: String,
    name: String,
}

#[derive(Deserialize)]
struct TdNamed {
    #[serde(default)]
    name: String,
    #[serde(default)]
    damage: Option<Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TdCard {
    name: String,
    category: String,
    regulation_mark: Option<String>,
    rarity: Option<String>,
    stage: Option<String>,
    trainer_type: Option<String>,
    hp: Option<Value>,
    #[serde(default)]
    attacks: Vec<TdNamed>,
    #[serde(default)]
    abilities: Vec<TdNamed>,
}

// ---------- pokemontcg.io response shapes ----------

#[derive(Deserialize)]
struct PtList<T> {
    data: Vec<T>,
    #[serde(rename = "totalCount", default)]
    total_count: usize,
}

#[derive(Deserialize)]
struct PtSet {
    id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PtCard {
    number: String,
    name: String,
    #[serde(default)]
    subtypes: Vec<String>,
    regulation_mark: Option<String>,
}

// ---------- URLs ----------

fn series_url(id: &str) -> String {
    format!("{}/series/{}", TCGDEX, id)
}
fn set_url(id: &str) -> String {
    format!("{}/sets/{}", TCGDEX, id)
}
fn card_url(id: &str) -> String {
    format!("{}/cards/{}", TCGDEX, id)
}
fn pt_set_by_code_url(code: &str) -> String {
    format!("{}/sets?q={}&select=id,name", PTCGIO, encode(&format!("ptcgoCode:\"{}\"", code)))
}
fn pt_set_by_name_url(name: &str) -> String {
    format!("{}/sets?q={}&select=id,name", PTCGIO, encode(&format!("name:\"{}\"", name)))
}
fn pt_cards_url(set_id: &str, page: usize) -> String {
    format!(
        "{}/cards?q={}&page={}&pageSize=250&select=number,name,subtypes,regulationMark",
        PTCGIO,
        encode(&format!("set.id:{}", set_id)),
        page
    )
}

/// Percent-encodes a query-string value.
fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b':' => (b as char).to_string(),
            _ => format!("%{:02X}", b),
        })
        .collect()
}

fn parse<T: for<'de> Deserialize<'de>>(value: Value, url: &str) -> Result<T, String> {
    serde_json::from_value(value).map_err(|e| format!("unexpected response from {}: {}", url, e))
}

fn fetch<T: for<'de> Deserialize<'de>>(source: &dyn JsonSource, url: &str) -> Result<T, String> {
    parse(source.get(url)?, url)
}

// ---------- normalisation (must stay compatible with existing data) ----------

/// TCGdex has a few inconsistent marks ("j", "None"); keep only a single capital letter.
fn norm_mark(mark: Option<&str>) -> Option<String> {
    let m = mark?.trim().to_ascii_uppercase();
    (m.len() == 1 && m.as_bytes()[0].is_ascii_uppercase()).then_some(m)
}

fn value_text(v: &Option<Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

/// What makes two Pokémon printings "functionally identical" for the reprint
/// rule (Tournament Handbook 4.1.3): same HP, stage, attacks and abilities.
fn fingerprint(card: &TdCard) -> String {
    let attacks: Vec<String> = card.attacks.iter().map(|a| format!("{}:{}", a.name, value_text(&a.damage))).collect();
    let abilities: Vec<&str> = card.abilities.iter().map(|a| a.name.as_str()).collect();
    format!(
        "{}|{}|{}|{}",
        value_text(&card.hp),
        card.stage.as_deref().unwrap_or(""),
        attacks.join(";"),
        abilities.join(";")
    )
}

fn to_record(card: TdCard, set: &str, number: &str) -> CardRecord {
    let is_pokemon = card.category == "Pokemon";
    let is_trainer = card.category == "Trainer";
    CardRecord {
        set: set.to_string(),
        number: number.to_string(),
        fingerprint: is_pokemon.then(|| fingerprint(&card)),
        mark: norm_mark(card.regulation_mark.as_deref()),
        stage: if is_pokemon { card.stage } else { None },
        trainer_type: if is_trainer { card.trainer_type } else { None },
        name: card.name,
        category: card.category,
        rarity: card.rarity,
    }
}

// ---------- parallel fetching ----------

/// Runs `f` over `items` on a few threads, preserving order. Stops at the first error.
fn par_map<T: Sync, R: Send>(
    items: &[T],
    f: impl Fn(&T) -> Result<R, String> + Sync,
    on_done: impl Fn(usize) + Sync,
) -> Result<Vec<R>, String> {
    let next = AtomicUsize::new(0);
    let done = AtomicUsize::new(0);
    let results: Mutex<Vec<Option<R>>> = Mutex::new((0..items.len()).map(|_| None).collect());
    let error: Mutex<Option<String>> = Mutex::new(None);

    std::thread::scope(|scope| {
        for _ in 0..CONCURRENCY.min(items.len()) {
            scope.spawn(|| {
                loop {
                    if error.lock().unwrap().is_some() {
                        break;
                    }
                    let i = next.fetch_add(1, Ordering::SeqCst);
                    if i >= items.len() {
                        break;
                    }
                    match f(&items[i]) {
                        Ok(r) => {
                            results.lock().unwrap()[i] = Some(r);
                            on_done(done.fetch_add(1, Ordering::SeqCst) + 1);
                        }
                        Err(e) => {
                            error.lock().unwrap().get_or_insert(e);
                            break;
                        }
                    }
                }
            });
        }
    });

    if let Some(e) = error.into_inner().unwrap() {
        return Err(e);
    }
    Ok(results.into_inner().unwrap().into_iter().map(|r| r.expect("every item processed")).collect())
}

// ---------- the update ----------

/// A card slot in the output: either reused from the existing data or to be fetched.
enum Slot {
    Ready(CardRecord),
    Fetch { id: String, set: String, number: String },
}

/// Downloads card data. With `existing` data, cards already in it are reused
/// and only missing ones are downloaded; with `None`, everything is downloaded.
pub fn update(
    source: &dyn JsonSource,
    existing: Option<&CardDatabase>,
    today: Date,
    progress: &(dyn Fn(Progress) + Sync),
) -> Result<(CardDatabase, UpdateSummary), String> {
    progress(Progress::ListingSets);

    let mut set_ids = Vec::new();
    for series in SERIES {
        let s: TdSeries = fetch(source, &series_url(series))?;
        set_ids.extend(s.sets.into_iter().map(|b| b.id));
    }
    let mut sets: Vec<TdSet> = par_map(&set_ids, |id| fetch(source, &set_url(id)), |_| {})?;

    // Subsets are filed under their main set's code, as Pokémon TCG Live does:
    // "BRS:TG" (Trainer Gallery) -> "BRS" with numbers like "TG01". When two sets
    // share a code and number the first wins, so subsets go last.
    let is_subset = |s: &TdSet| {
        s.abbreviation.as_ref().and_then(|a| a.official.as_deref()).is_some_and(|o| o.contains(':'))
            || s.id.ends_with("-c")
            || s.id.ends_with("cc")
    };
    sets.sort_by_key(|s| is_subset(s)); // stable: keeps series order otherwise

    let mut set_infos: HashMap<String, SetInfo> = HashMap::new();
    let mut set_order: Vec<String> = Vec::new();
    let mut slots: Vec<Slot> = Vec::new();
    let mut seen: HashSet<(String, String)> = HashSet::new();

    for set in &sets {
        let code = CODE_OVERRIDES
            .iter()
            .find(|(id, _)| *id == set.id)
            .map(|(_, code)| code.to_string())
            .or_else(|| set.abbreviation.as_ref().and_then(|a| a.official.clone()))
            .map(|c| c.split(':').next().unwrap_or_default().to_string());
        let Some(code) = code.filter(|c| !c.is_empty()) else { continue };

        if !set_infos.contains_key(&code) {
            set_infos.insert(code.clone(), SetInfo { name: set.name.clone(), release: set.release_date.clone() });
            set_order.push(code.clone());
        }

        for card in &set.cards {
            let number = normalize_number(&card.local_id);
            if !seen.insert((code.clone(), number.clone())) {
                continue; // duplicate code + number (e.g. a Classic Collection reprint)
            }
            let reusable = existing
                .and_then(|db| db.printing(&code, &number))
                .filter(|r| r.name == card.name && normalize_number(&r.number) == number);
            slots.push(match reusable {
                Some(record) => Slot::Ready(record.clone()),
                None => Slot::Fetch { id: card.id.clone(), set: code.clone(), number },
            });
        }
    }

    // Download the cards we don't have yet.
    let to_fetch: Vec<(String, String, String)> = slots
        .iter()
        .filter_map(|s| match s {
            Slot::Fetch { id, set, number } => Some((id.clone(), set.clone(), number.clone())),
            Slot::Ready(_) => None,
        })
        .collect();
    let total = to_fetch.len();
    progress(Progress::FetchingCards { done: 0, total });
    let fetched = par_map(
        &to_fetch,
        |(id, set, number)| fetch::<TdCard>(source, &card_url(id)).map(|c| to_record(c, set, number)),
        |done| {
            if done % 25 == 0 || done == total {
                progress(Progress::FetchingCards { done, total });
            }
        },
    )?;
    let mut fetched = fetched.into_iter();
    let mut cards: Vec<CardRecord> = slots
        .into_iter()
        .map(|slot| match slot {
            Slot::Ready(record) => record,
            Slot::Fetch { .. } => fetched.next().expect("one fetched card per slot"),
        })
        .collect();

    // Only sets that are new this run or recent can have gaps that the other
    // source has since filled; older gaps are permanent (e.g. unmarked promos).
    let fresh: HashSet<String> = to_fetch.iter().map(|(_, set, _)| set.clone()).collect();
    let recent_cutoff = today.add_days(-365);
    let worth_checking = |code: &str| {
        fresh.contains(code)
            || set_infos.get(code).and_then(SetInfo::release_date).is_some_and(|d| d >= recent_cutoff)
    };
    let (filled_sets, unavailable_sets) = fill_gaps(source, &mut cards, &set_infos, &worth_checking, progress);

    let new_sets = match existing {
        Some(db) => set_order
            .iter()
            .filter(|code| db.set(code).is_none())
            .map(|code| set_infos[code].name.clone())
            .collect(),
        None => Vec::new(),
    };

    let source_text = "TCGdex (https://tcgdex.dev), missing regulation marks from pokemontcg.io".to_string();
    let summary = UpdateSummary {
        cards: cards.len(),
        fetched: total,
        new_sets,
        filled_sets,
        unavailable_sets,
        generated: today.to_string(),
    };
    let db = CardDatabase::from_parts(source_text, today.to_string(), set_infos, cards);
    Ok((db, summary))
}

/// Patches cards without a regulation mark (Energy aside) from pokemontcg.io,
/// set by set. A set that can't be fetched keeps its TCGdex data.
/// Returns (sets patched, sets where pokemontcg.io was unavailable).
fn fill_gaps(
    source: &dyn JsonSource,
    cards: &mut [CardRecord],
    sets: &HashMap<String, SetInfo>,
    worth_checking: &dyn Fn(&str) -> bool,
    progress: &(dyn Fn(Progress) + Sync),
) -> (Vec<String>, Vec<String>) {
    let mut gap_codes: Vec<String> = Vec::new();
    for c in cards.iter().filter(|c| c.mark.is_none() && c.category != "Energy" && worth_checking(&c.set)) {
        if !gap_codes.contains(&c.set) {
            gap_codes.push(c.set.clone());
        }
    }

    let mut filled = Vec::new();
    let mut unavailable = Vec::new();
    for code in gap_codes {
        progress(Progress::FillingGaps { set: code.clone() });
        let remote = match fetch_pt_set(source, &code, sets.get(&code).map(|s| s.name.as_str())) {
            Ok(Some(remote)) => remote,
            Ok(None) => continue, // not on pokemontcg.io either (e.g. novelty promos)
            Err(_) => {
                unavailable.push(code);
                continue;
            }
        };
        let by_number: HashMap<String, &PtCard> = remote.iter().map(|r| (normalize_number(&r.number), r)).collect();

        let mut patched = 0;
        for card in cards.iter_mut().filter(|c| c.set == code) {
            let Some(r) = by_number.get(&card.number).filter(|r| r.name == card.name) else { continue };
            let Some(mark) = norm_mark(r.regulation_mark.as_deref()) else { continue };
            if card.mark.is_none() {
                patched += 1;
            }
            card.mark = Some(mark);
            if card.category == "Pokemon"
                && let Some(stage) = r.subtypes.iter().find_map(|s| match s.as_str() {
                    "Basic" => Some("Basic"),
                    "Stage 1" => Some("Stage1"),
                    "Stage 2" => Some("Stage2"),
                    _ => None,
                })
            {
                card.stage = Some(stage.to_string());
            }
            if card.category == "Trainer"
                && let Some(kind) = r.subtypes.iter().find_map(|s| match s.as_str() {
                    "Item" => Some("Item"),
                    "Supporter" => Some("Supporter"),
                    "Stadium" => Some("Stadium"),
                    "Pokémon Tool" => Some("Tool"),
                    _ => None,
                })
            {
                card.trainer_type = Some(kind.to_string());
            }
            if r.subtypes.iter().any(|s| s == "ACE SPEC") && !card.rarity.as_deref().is_some_and(|x| x.contains("ACE SPEC")) {
                card.rarity = Some("ACE SPEC Rare".to_string());
            }
        }
        if patched > 0 {
            filled.push(code);
        }
    }
    (filled, unavailable)
}

/// All cards of a set on pokemontcg.io, found by PTCGL code or set name.
fn fetch_pt_set(source: &dyn JsonSource, code: &str, name: Option<&str>) -> Result<Option<Vec<PtCard>>, String> {
    let mut set = fetch::<PtList<PtSet>>(source, &pt_set_by_code_url(code))?.data.into_iter().next();
    if set.is_none()
        && let Some(name) = name
    {
        set = fetch::<PtList<PtSet>>(source, &pt_set_by_name_url(name))?.data.into_iter().next();
    }
    let Some(set) = set else { return Ok(None) };

    let mut cards = Vec::new();
    for page in 1.. {
        let list: PtList<PtCard> = fetch(source, &pt_cards_url(&set.id, page))?;
        let got = list.data.len();
        cards.extend(list.data);
        if got == 0 || cards.len() >= list.total_count {
            break;
        }
    }
    Ok(Some(cards))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::Mutex;

    /// Serves canned responses; records which URLs were requested.
    #[derive(Default)]
    struct FakeSource {
        responses: HashMap<String, Value>,
        requested: Mutex<Vec<String>>,
    }

    impl FakeSource {
        fn add(&mut self, url: String, value: Value) {
            self.responses.insert(url, value);
        }
        fn card_requests(&self) -> Vec<String> {
            self.requested.lock().unwrap().iter().filter(|u| u.contains("/cards/")).cloned().collect()
        }
    }

    impl JsonSource for FakeSource {
        fn get(&self, url: &str) -> Result<Value, String> {
            self.requested.lock().unwrap().push(url.to_string());
            self.responses.get(url).cloned().ok_or_else(|| format!("no response for {}", url))
        }
    }

    fn pokemon(name: &str, mark: Option<&str>, stage: &str) -> Value {
        json!({ "name": name, "category": "Pokemon", "regulationMark": mark, "rarity": "Common",
                "stage": stage, "hp": 70, "attacks": [{ "name": "Tackle", "damage": 20 }, { "name": "Grow" }] })
    }

    /// A small fake world: series "sv" with OLD (known) and NEW (released since),
    /// plus a Trainer Gallery subset; "me" and "swsh" are empty.
    fn world() -> FakeSource {
        let mut f = FakeSource::default();
        f.add(series_url("swsh"), json!({ "sets": [] }));
        f.add(series_url("sv"), json!({ "sets": [{ "id": "old" }, { "id": "oldtg" }, { "id": "new" }] }));
        f.add(series_url("me"), json!({ "sets": [] }));
        f.add(set_url("old"), json!({ "id": "old", "name": "Old Set", "releaseDate": "2025-01-01",
            "abbreviation": { "official": "OLD" },
            "cards": [{ "id": "old-001", "localId": "001", "name": "Pichu" }] }));
        f.add(set_url("oldtg"), json!({ "id": "oldtg", "name": "Old Set Trainer Gallery", "releaseDate": "2025-01-01",
            "abbreviation": { "official": "OLD:TG" },
            "cards": [{ "id": "oldtg-TG01", "localId": "TG01", "name": "Gallery Mon" }] }));
        f.add(set_url("new"), json!({ "id": "new", "name": "New Set", "releaseDate": "2026-11-06",
            "abbreviation": { "official": "NEW" },
            "cards": [
                { "id": "new-001", "localId": "001", "name": "Golisopod ex" },
                { "id": "new-002", "localId": "002", "name": "Fancy Ball" }
            ] }));
        f.add(card_url("old-001"), pokemon("Pichu", Some("H"), "Basic"));
        f.add(card_url("oldtg-TG01"), pokemon("Gallery Mon", Some("H"), "Basic"));
        // The new set's marks are missing on TCGdex, and its stage is wrong.
        f.add(card_url("new-001"), pokemon("Golisopod ex", None, "Basic"));
        f.add(card_url("new-002"), json!({ "name": "Fancy Ball", "category": "Trainer", "regulationMark": null,
            "rarity": "Rare", "trainerType": "Item" }));
        // pokemontcg.io has them.
        f.add(pt_set_by_code_url("NEW"), json!({ "data": [{ "id": "nw1", "name": "New Set" }] }));
        f.add(pt_cards_url("nw1", 1), json!({ "totalCount": 2, "data": [
            { "number": "1", "name": "Golisopod ex", "subtypes": ["Stage 1", "MEGA", "ex"], "regulationMark": "J" },
            { "number": "2", "name": "Fancy Ball", "subtypes": ["Item", "ACE SPEC"], "regulationMark": "J" }
        ] }));
        f
    }

    fn today() -> Date {
        Date::parse("2026-12-02").unwrap()
    }

    #[test]
    fn full_download_builds_complete_data() {
        let f = world();
        let (db, summary) = update(&f, None, today(), &|_| {}).unwrap();

        assert_eq!(db.len(), 4);
        assert_eq!(summary.fetched, 4);
        assert_eq!(db.generated, "2026-12-02");

        // Trainer Gallery filed under the main code, with a normalised number.
        assert_eq!(db.printing("OLD", "TG1").unwrap().name, "Gallery Mon");
        assert_eq!(db.set("OLD").unwrap().name, "Old Set");

        // Fingerprint format matches the existing data's.
        assert_eq!(db.printing("OLD", "1").unwrap().fingerprint.as_deref(), Some("70|Basic|Tackle:20;Grow:|"));
    }

    #[test]
    fn missing_marks_are_filled_from_pokemontcg_io() {
        let f = world();
        let (db, summary) = update(&f, None, today(), &|_| {}).unwrap();

        let golisopod = db.printing("NEW", "1").unwrap();
        assert_eq!(golisopod.mark.as_deref(), Some("J"));
        assert_eq!(golisopod.stage.as_deref(), Some("Stage1"), "stage corrected");
        let ball = db.printing("NEW", "2").unwrap();
        assert_eq!(ball.mark.as_deref(), Some("J"));
        assert!(ball.is_ace_spec());
        assert_eq!(summary.filled_sets, vec!["NEW".to_string()]);
        assert!(db.source.contains("pokemontcg.io"));
    }

    #[test]
    fn incremental_update_only_downloads_new_cards() {
        let f = world();
        // Existing data knows the old set only.
        let existing = CardDatabase::from_parts(
            "test".into(),
            "2026-11-01".into(),
            HashMap::from([("OLD".to_string(), SetInfo { name: "Old Set".into(), release: Some("2025-01-01".into()) })]),
            vec![
                CardRecord { set: "OLD".into(), number: "1".into(), name: "Pichu".into(), category: "Pokemon".into(),
                    mark: Some("H".into()), rarity: Some("Common".into()), stage: Some("Basic".into()), trainer_type: None,
                    fingerprint: Some("kept".into()) },
                CardRecord { set: "OLD".into(), number: "TG1".into(), name: "Gallery Mon".into(), category: "Pokemon".into(),
                    mark: Some("H".into()), rarity: Some("Common".into()), stage: Some("Basic".into()), trainer_type: None,
                    fingerprint: Some("kept".into()) },
            ],
        );
        let (db, summary) = update(&f, Some(&existing), today(), &|_| {}).unwrap();

        assert_eq!(summary.fetched, 2);
        let mut requested = f.card_requests();
        requested.sort();
        assert_eq!(requested, vec![card_url("new-001"), card_url("new-002")]);
        assert_eq!(summary.new_sets, vec!["New Set".to_string()]);
        assert_eq!(db.printing("OLD", "1").unwrap().fingerprint.as_deref(), Some("kept"), "reused, not refetched");
        assert_eq!(db.len(), 4);
    }

    #[test]
    fn pokemontcg_io_outage_keeps_tcgdex_data() {
        let mut f = world();
        f.responses.remove(&pt_set_by_code_url("NEW"));
        let (db, summary) = update(&f, None, today(), &|_| {}).unwrap();
        assert_eq!(db.printing("NEW", "1").unwrap().mark, None);
        assert_eq!(summary.unavailable_sets, vec!["NEW".to_string()]);
        assert!(summary.filled_sets.is_empty());
    }

    #[test]
    fn tcgdex_failure_is_an_error() {
        let mut f = world();
        f.responses.remove(&card_url("new-002"));
        let err = update(&f, None, today(), &|_| {}).unwrap_err();
        assert!(err.contains("new-002"), "{}", err);
    }

    #[test]
    fn reports_progress() {
        let f = world();
        let seen = Mutex::new(Vec::new());
        update(&f, None, today(), &|p| seen.lock().unwrap().push(p)).unwrap();
        let seen = seen.into_inner().unwrap();
        assert_eq!(seen[0], Progress::ListingSets);
        assert!(seen.contains(&Progress::FetchingCards { done: 4, total: 4 }));
        assert!(seen.contains(&Progress::FillingGaps { set: "NEW".into() }));
    }

    #[test]
    fn query_values_are_encoded() {
        assert_eq!(
            pt_set_by_name_url("Delta Reign"),
            "https://api.pokemontcg.io/v2/sets?q=name:%22Delta%20Reign%22&select=id,name"
        );
    }

    #[test]
    fn old_permanent_gaps_are_not_rechecked() {
        let f = world();
        // The old set (released 2025-01-01, over a year ago) has an unmarked card
        // in the existing data: that's permanent, so pokemontcg.io isn't asked.
        let existing = CardDatabase::from_parts(
            "test".into(),
            "2026-11-01".into(),
            HashMap::from([("OLD".to_string(), SetInfo { name: "Old Set".into(), release: Some("2025-01-01".into()) })]),
            vec![
                CardRecord { set: "OLD".into(), number: "1".into(), name: "Pichu".into(), category: "Pokemon".into(),
                    mark: None, rarity: Some("Promo".into()), stage: Some("Basic".into()), trainer_type: None, fingerprint: None },
                CardRecord { set: "OLD".into(), number: "TG1".into(), name: "Gallery Mon".into(), category: "Pokemon".into(),
                    mark: Some("H".into()), rarity: Some("Common".into()), stage: Some("Basic".into()), trainer_type: None, fingerprint: None },
            ],
        );
        update(&f, Some(&existing), today(), &|_| {}).unwrap();
        let asked_pokemontcg: Vec<_> =
            f.requested.lock().unwrap().iter().filter(|u| u.starts_with(PTCGIO)).cloned().collect();
        assert!(asked_pokemontcg.iter().all(|u| !u.contains("OLD")), "{:?}", asked_pokemontcg);
        assert!(asked_pokemontcg.iter().any(|u| u.contains("NEW")), "new set still checked");
    }

    #[test]
    fn marks_are_normalised() {
        assert_eq!(norm_mark(Some("j")), Some("J".to_string()));
        assert_eq!(norm_mark(Some("None")), None);
        assert_eq!(norm_mark(None), None);
    }
}
