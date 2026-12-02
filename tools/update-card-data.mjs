// Downloads card data and writes data/cards.json, the card database bundled
// into the deck_reveal library.
//
// Run with:  npm run update-cards
//
// Sources:
//   1. TCGdex (https://tcgdex.dev): every card, with attacks for reprint matching.
//   2. pokemontcg.io (https://pokemontcg.io): fills gaps. TCGdex is often slow to
//      add regulation marks for a new set (e.g. Delta Reign had none), so any set
//      with unmarked cards is patched from pokemontcg.io: regulation mark, stage,
//      Trainer type and ACE SPEC. Its "legalities" flags are NOT used: they still
//      list rotated cards (e.g. Iono PAL 185) as Standard-legal. Legality is
//      worked out from regulation marks by the Rust rules instead.
//
// Covers every set in the Sword & Shield, Scarlet & Violet and Mega Evolution
// series: all Standard-legal cards (regulation marks H and later) plus the
// older printings players still own, so those are reported as rotated (with
// their mark) rather than as unknown, and the reprint rule can match them.
// New sets in these series are picked up automatically.
//
// Only the fields the deck rules need are kept, to keep the file small.

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const API = "https://api.tcgdex.net/v2/en";
const PTCGIO = "https://api.pokemontcg.io/v2";
const SERIES = ["swsh", "sv", "me"];
// Sets TCGdex has no code for, mapped to the code Pokémon TCG Live exports.
const CODE_OVERRIDES = { swshp: "PR-SW" };
const CONCURRENCY = 8;
const OUT = path.join(path.dirname(fileURLToPath(import.meta.url)), "..", "data", "cards.json");

async function getJson(url, attempt = 1) {
  try {
    const res = await fetch(url, { headers: { "user-agent": "deck-reveal-card-data-updater" } });
    if (!res.ok) throw new Error(`HTTP ${res.status}`);
    return await res.json();
  } catch (err) {
    if (attempt >= 7) throw new Error(`${url}: ${err.message}`);
    await new Promise((r) => setTimeout(r, 500 * 2 ** attempt)); // 1s, 2s, 4s ... 32s
    return getJson(url, attempt + 1);
  }
}

/** Runs `fn` over `items` with limited concurrency, preserving order. */
async function mapLimit(items, limit, fn) {
  const results = new Array(items.length);
  let next = 0;
  let done = 0;
  async function worker() {
    while (next < items.length) {
      const i = next++;
      results[i] = await fn(items[i]);
      if (++done % 250 === 0) process.stdout.write(`  ${done}/${items.length} cards\n`);
    }
  }
  await Promise.all(Array.from({ length: limit }, worker));
  return results;
}

/**
 * "004" -> "4", "TG05" -> "TG5", "SWSH020" -> "SWSH20": upper-case, and leading
 * zeros dropped from the digits. Must match `normalize_number` in src/carddb.rs.
 */
function normNumber(n) {
  const m = /^([A-Za-z]*)0*(\d+)$/.exec(String(n).trim());
  return m ? m[1].toUpperCase() + m[2] : String(n).trim().toUpperCase();
}

/** TCGdex has a few inconsistent marks ("j", "None"); keep only a single capital letter. */
function normMark(mark) {
  const m = String(mark ?? "").trim().toUpperCase();
  return /^[A-Z]$/.test(m) ? m : null;
}

/**
 * What makes two Pokémon printings "functionally identical" for the reprint
 * rule (Tournament Handbook 4.1.3): same HP, stage, attacks and abilities.
 */
function fingerprint(card) {
  const attacks = (card.attacks || []).map((a) => `${a.name}:${a.damage ?? ""}`).join(";");
  const abilities = (card.abilities || []).map((a) => a.name).join(";");
  return `${card.hp ?? ""}|${card.stage ?? ""}|${attacks}|${abilities}`;
}

async function main() {
  const sets = [];
  for (const id of SERIES) {
    const series = await getJson(`${API}/series/${id}`);
    for (const s of series.sets) sets.push(await getJson(`${API}/sets/${s.id}`));
  }

  // Subsets are filed under their main set's code, as Pokémon TCG Live does:
  // "BRS:TG" (Trainer Gallery) -> "BRS" with numbers like "TG01".
  // When two sets share a code, the first one wins, so subsets go last:
  // ones with a ":" in their code, and ids ending in "-c"/"cc" (Classic Collections).
  const isSubset = (s) => (s.abbreviation?.official ?? "").includes(":") || /(-c|cc)$/.test(s.id);
  sets.sort((a, b) => Number(isSubset(a)) - Number(isSubset(b)));

  const setInfo = {};
  const cardIds = [];
  for (const s of sets) {
    const code = (CODE_OVERRIDES[s.id] ?? s.abbreviation?.official)?.split(":")[0];
    if (!code) {
      console.warn(`skipping ${s.id} (${s.name}): no set code`);
      continue;
    }
    setInfo[s.id] = { code, name: s.name, release: s.releaseDate };
    for (const c of s.cards) cardIds.push(c.id);
  }
  console.log(`${Object.keys(setInfo).length} sets, ${cardIds.length} cards`);

  const details = await mapLimit(cardIds, CONCURRENCY, (id) => getJson(`${API}/cards/${id}`));

  const cards = [];
  const seen = new Map();
  const skipped = [];
  for (const c of details) {
    const set = setInfo[c.set.id];
    const key = `${set.code} ${normNumber(c.localId)}`;
    if (seen.has(key)) {
      // Two sets share a code and number (e.g. a Classic Collection reprint).
      // Keep the main set's card; the subset's is skipped.
      skipped.push(`${c.id} (${key} is ${seen.get(key)})`);
      continue;
    }
    seen.set(key, c.id);

    const card = {
      set: set.code,
      number: normNumber(c.localId),
      name: c.name,
      category: c.category, // "Pokemon" | "Trainer" | "Energy"
      mark: normMark(c.regulationMark),
      rarity: c.rarity ?? null,
    };
    if (c.category === "Pokemon") {
      card.stage = c.stage ?? null;
      card.fingerprint = fingerprint(c);
    }
    if (c.category === "Trainer") card.trainer_type = c.trainerType ?? null;
    // Energy type is deliberately not kept: TCGdex marks several Special
    // Energy cards (Reversal, Prism, Ignition, ...) as "Normal". Basic Energy
    // is identified by name on the Rust side instead.
    cards.push(card);
  }

  if (skipped.length) {
    console.log(`skipped ${skipped.length} duplicate printings, e.g. ${skipped.slice(0, 3).join(", ")}`);
  }

  const filled = await fillGapsFromPokemonTcgIo(cards, setInfo);

  const sets_out = {};
  for (const { code, name, release } of Object.values(setInfo)) {
    if (!sets_out[code]) sets_out[code] = { name, release };
  }

  const out = {
    source: filled.length
      ? `TCGdex (https://tcgdex.dev); ${filled.join(", ")} completed from pokemontcg.io`
      : "TCGdex (https://tcgdex.dev)",
    generated: new Date().toISOString().slice(0, 10),
    sets: sets_out,
    cards,
  };
  fs.mkdirSync(path.dirname(OUT), { recursive: true });
  fs.writeFileSync(OUT, JSON.stringify(out) + "\n");
  console.log(`wrote ${cards.length} cards to ${path.relative(process.cwd(), OUT)} (${(fs.statSync(OUT).size / 1024).toFixed(0)} KB)`);
}

/** pokemontcg.io subtypes -> the stage names TCGdex uses. */
const STAGES = { Basic: "Basic", "Stage 1": "Stage1", "Stage 2": "Stage2" };
const TRAINER_TYPES = { Item: "Item", Supporter: "Supporter", Stadium: "Stadium", "Pokémon Tool": "Tool" };

/**
 * Patches cards that have no regulation mark (Energy aside) using pokemontcg.io.
 * Works set by set, only for sets with gaps, so it's a handful of requests.
 * Returns the codes of the sets that were patched.
 */
async function fillGapsFromPokemonTcgIo(cards, setInfo) {
  const gapCodes = [...new Set(cards.filter((c) => !c.mark && c.category !== "Energy").map((c) => c.set))];
  const nameByCode = {};
  for (const { code, name } of Object.values(setInfo)) nameByCode[code] ??= name;

  const patchedSets = [];
  for (const code of gapCodes) {
    // pokemontcg.io is flaky (frequent 502s). A failure only skips that set:
    // its cards keep the TCGdex data.
    let set;
    const remote = [];
    try {
      // Find the set by its PTCGL code, falling back to its name.
      set = (await getJson(`${PTCGIO}/sets?q=ptcgoCode:"${code}"&select=id,name`)).data[0];
      set ??= (await getJson(`${PTCGIO}/sets?q=name:"${nameByCode[code]}"&select=id,name`)).data[0];
      if (!set) {
        console.log(`  ${code}: not on pokemontcg.io either, left unmarked`);
        continue;
      }
      for (let page = 1; ; page++) {
        const res = await getJson(
          `${PTCGIO}/cards?q=set.id:${set.id}&page=${page}&pageSize=250&select=number,name,subtypes,regulationMark`,
        );
        remote.push(...res.data);
        if (remote.length >= res.totalCount || res.data.length === 0) break;
      }
    } catch (err) {
      console.warn(`  ${code}: pokemontcg.io unavailable (${err.message}), kept TCGdex data`);
      continue;
    }
    const byNumber = new Map(remote.map((r) => [normNumber(r.number), r]));

    let patched = 0;
    for (const card of cards.filter((c) => c.set === code)) {
      const r = byNumber.get(card.number);
      if (!r || r.name !== card.name) continue; // only patch an exact match
      const mark = normMark(r.regulationMark);
      if (!mark) continue;
      if (!card.mark) patched++;
      card.mark = mark;
      const subtypes = r.subtypes ?? [];
      if (card.category === "Pokemon") {
        const stage = subtypes.map((s) => STAGES[s]).find(Boolean);
        if (stage) card.stage = stage;
      }
      if (card.category === "Trainer") {
        const type = subtypes.map((s) => TRAINER_TYPES[s]).find(Boolean);
        if (type) card.trainer_type = type;
      }
      if (subtypes.includes("ACE SPEC") && !/ACE SPEC/i.test(card.rarity ?? "")) card.rarity = "ACE SPEC Rare";
    }
    console.log(`  ${code}: added ${patched} missing regulation marks from pokemontcg.io (${set.name})`);
    if (patched) patchedSets.push(code);
  }
  return patchedSets;
}

main().catch((err) => {
  console.error(err.message);
  process.exit(1);
});
