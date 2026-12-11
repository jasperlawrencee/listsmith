// Listsmith UI. All deck logic runs in Rust (the `listsmith` library);
// this file only collects input, calls the Tauri commands and renders results.
"use strict";

// In the desktop/mobile app, commands go to Tauri. In a browser they go to
// the self-hosted server (`server/`), which answers the same commands over HTTP.
const TAURI = window.__TAURI__;
const invoke = TAURI ? TAURI.core.invoke : async (command, args = {}) => {
  if (command === "plugin:clipboard-manager|write_text") return copyText(args.text);
  const res = await fetch(`api/${command}`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(args),
  });
  const body = await res.json();
  if (!res.ok) throw body;
  return body;
};

// navigator.clipboard only exists on https or localhost; plain-http LAN hosts need the old way.
async function copyText(text) {
  if (navigator.clipboard) return navigator.clipboard.writeText(text);
  const area = Object.assign(document.createElement("textarea"), { value: text });
  document.body.append(area);
  area.select();
  const ok = document.execCommand("copy");
  area.remove();
  if (!ok) throw "the browser blocked it";
}

// Calls `onProgress` with card data update progress until the returned function is called.
async function watchUpdateProgress(onProgress) {
  if (TAURI) return TAURI.event.listen("card-data-progress", ({ payload }) => onProgress(payload));
  let stopped = false;
  const timer = setInterval(async () => {
    const p = await invoke("update_progress").catch(() => null);
    if (p && !stopped) onProgress(p);
  }, 500);
  return () => {
    stopped = true;
    clearInterval(timer);
  };
}

// Old name kept on purpose (app was "Deck Reveal"): renaming it would drop users' saved drafts.
const DRAFT_KEY = "deck-reveal:draft";
// What changes in the UI per game. Keys match the Rust `GameId`.
const GAMES = {
  Pokemon: {
    client: "Pokémon TCG Live",
    copyLabel: "Copy as PTCGL",
    placeholder: "Paste a Pokémon TCG Live export…\n\nPokémon: 12\n3 Charizard ex OBF 125\n…",
  },
  Magic: {
    client: "MTG Arena",
    copyLabel: "Copy for Arena",
    placeholder: "Paste an MTG Arena export…\n\nDeck\n4 Lightning Bolt (STA) 42\n…\n\nSideboard\n2 Negate (M20) 69",
  },
};

const SIDES = {
  base:    { label: "Base",    defaultName: "Base deck" },
  variant: { label: "Variant", defaultName: "Variant deck" },
};

const state = {
  mode: "Functional",
  game: "Pokemon",
  mtgFormat: "Standard",             // "Standard" | "Pioneer" (Rust `MtgFormat`)
  library: [],                       // every saved deck, all games: [{ name, game, total_cards }]
  panels: {},                        // side -> { root, name, text, status, ... }
  reports: { base: null, variant: null },
};

// ---------- small helpers ----------

const $ = (sel, root = document) => root.querySelector(sel);

/** Creates an element; children may be strings (inserted as text, never HTML). */
function el(tag, attrs = {}, ...children) {
  const node = document.createElement(tag);
  for (const [key, value] of Object.entries(attrs)) {
    if (key === "class") node.className = value;
    else if (key.startsWith("on")) node.addEventListener(key.slice(2), value);
    else node.setAttribute(key, value);
  }
  for (const child of children.flat()) {
    if (child == null || child === false) continue;
    node.append(child instanceof Node ? child : document.createTextNode(String(child)));
  }
  return node;
}

function debounce(fn, ms) {
  let timer;
  return (...args) => {
    clearTimeout(timer);
    timer = setTimeout(() => fn(...args), ms);
  };
}

let toastTimer;
function toast(message, isError = false) {
  const node = $("#toast");
  node.textContent = message;
  node.classList.toggle("error", isError);
  node.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (node.hidden = true), isError ? 4000 : 1800);
}

/**
 * Two-step confirm without native dialogs: the first click arms the button
 * (relabels it), a second click within 3 seconds runs `action`.
 */
function armOrRun(button, armedLabel, action) {
  if (button.dataset.armed === "1") {
    clearTimeout(button._disarm);
    button.dataset.armed = "";
    button.textContent = button.dataset.label;
    button.classList.remove("confirm");
    action();
    return;
  }
  button.dataset.label = button.textContent;
  button.dataset.armed = "1";
  button.textContent = armedLabel;
  button.classList.add("confirm");
  button._disarm = setTimeout(() => {
    button.dataset.armed = "";
    button.textContent = button.dataset.label;
    button.classList.remove("confirm");
  }, 3000);
}

const sum = (list) => list.reduce((total, [, qty]) => total + qty, 0);
const plural = (n, word) => `${n} ${word}${n === 1 ? "" : "s"}`;

// ---------- drafts (keep what the user typed between sessions) ----------

// Each game keeps its own two decks, so switching games never loses typing.
function loadDraft() {
  let draft;
  try {
    draft = JSON.parse(localStorage.getItem(DRAFT_KEY)) || {};
  } catch {
    draft = {};
  }
  // Drafts from before multi-game support hold one Pokémon pair at the top level.
  draft.decks ??= { Pokemon: { base: draft.base, variant: draft.variant } };
  delete draft.base;
  delete draft.variant;
  return draft;
}

function writeDraft() {
  const draft = loadDraft();
  draft.mode = state.mode;
  draft.game = state.game;
  draft.mtgFormat = state.mtgFormat;
  draft.decks[state.game] = {};
  for (const side of Object.keys(SIDES)) {
    const p = state.panels[side];
    draft.decks[state.game][side] = { name: p.name.value, text: p.text.value };
  }
  localStorage.setItem(DRAFT_KEY, JSON.stringify(draft));
}

const saveDraft = debounce(writeDraft, 300);

// ---------- deck panels ----------

function buildPanels() {
  const container = $(".decks");
  const template = $("#deck-panel");

  for (const [side, info] of Object.entries(SIDES)) {
    const root = template.content.firstElementChild.cloneNode(true);
    root.dataset.side = side;
    container.append(root);

    const panel = {
      root,
      name: $(".deck-name", root),
      text: $(".deck-text", root),
      status: $(".deck-status", root),
      file: $(".deck-file", root),
      copy: $(".act-copy", root),
      save: $(".act-save", root),
    };
    state.panels[side] = panel;

    $(".role", root).textContent = info.label;

    const reanalyze = debounce(() => analyze(side), 200);
    panel.text.addEventListener("input", () => { reanalyze(); saveDraft(); });
    panel.name.addEventListener("input", () => { reanalyze(); saveDraft(); });

    panel.file.addEventListener("change", async () => {
      const file = panel.file.files[0];
      panel.file.value = "";
      if (!file) return;
      panel.text.value = await file.text();
      panel.name.value = file.name.replace(/\.[^.]+$/, "");
      saveDraft();
      analyze(side);
    });

    panel.copy.addEventListener("click", () => copyDeck(side));
    panel.save.addEventListener("click", () => saveDeck(side));
  }
}

/** Puts `game`'s saved draft decks and labels into both panels. */
function fillPanels(game) {
  const decks = loadDraft().decks[game] || {};
  for (const [side, info] of Object.entries(SIDES)) {
    const p = state.panels[side];
    p.name.value = decks[side]?.name || info.defaultName;
    p.text.value = decks[side]?.text || "";
    p.text.placeholder = GAMES[game].placeholder;
    p.copy.textContent = GAMES[game].copyLabel;
  }
}

async function setGame(game) {
  writeDraft(); // keep the current game's decks before swapping them out
  state.game = game;
  fillPanels(game);
  writeDraft();
  await refreshForGame();
}

/** Re-reads everything that depends on the chosen game. */
async function refreshForGame() {
  $("#game").value = state.game;
  // In-app card data updates are Pokémon-only; Magic's data is built in.
  $(".data-menu").hidden = state.game !== "Pokemon";
  $("#mtg-format").hidden = state.game !== "Magic";
  $("#mtg-format").value = state.mtgFormat;
  await refreshRulesInfo();
  refreshLibrary();
  await Promise.all(Object.keys(SIDES).map(analyze));
}

function deckName(side) {
  return state.panels[side].name.value.trim() || SIDES[side].defaultName;
}

async function analyze(side) {
  const panel = state.panels[side];
  const text = panel.text.value;

  if (!text.trim()) {
    state.reports[side] = null;
    renderStatus(side);
    compare();
    return;
  }

  try {
    state.reports[side] = await invoke("analyze_deck", {
      text, name: deckName(side), game: state.game, format: state.mtgFormat,
    });
  } catch (err) {
    state.reports[side] = { deck: null, line_errors: [], error: String(err), validation: [], total_cards: 0 };
  }
  renderStatus(side);
  compare();
}

function renderStatus(side) {
  const panel = state.panels[side];
  const report = state.reports[side];
  panel.status.replaceChildren();
  panel.text.classList.remove("has-error");

  const hasDeck = Boolean(report?.deck);
  panel.copy.disabled = !hasDeck;
  panel.save.disabled = !hasDeck;

  if (!report) {
    panel.status.append(el("div", { class: "faint" }, "Paste a decklist or import a .txt file."));
    return;
  }

  if (report.line_errors.length) {
    panel.text.classList.add("has-error");
    const shown = report.line_errors.slice(0, 5);
    const more = report.line_errors.length - shown.length;
    panel.status.append(
      el("div", { class: "status-line status-err" },
        `Couldn't read ${plural(report.line_errors.length, "line")}:`),
      el("ul", { class: "issue-list" },
        shown.map((e) => el("li", {}, `Line ${e.line}: ${e.reason} `, el("code", {}, e.content))),
        more > 0 ? el("li", {}, `…and ${more} more`) : null),
    );
    return;
  }

  if (report.error) {
    panel.text.classList.add("has-error");
    panel.status.append(el("div", { class: "status-line status-err" }, report.error));
    return;
  }

  const errors = report.validation.filter((v) => v.severity === "Error");
  const warnings = report.validation.filter((v) => v.severity === "Warning");
  const format = state.format || "Standard";

  let verdict;
  if (errors.length) {
    verdict = el("span", { class: "status-err" }, `✗ Not legal in ${format} · ${plural(errors.length, "problem")}`);
  } else {
    verdict = el("span", { class: "status-ok" }, `✓ Legal in ${format}`);
  }
  panel.status.append(
    el("div", { class: "status-line" },
      el("span", { class: "pill" }, `${report.total_cards} cards`),
      verdict,
      warnings.length ? el("span", { class: "status-warn" }, `· ${plural(warnings.length, "note")}`) : null),
  );
  if (report.validation.length) {
    panel.status.append(
      el("ul", { class: "issue-list" },
        errors.map((v) => el("li", { class: "issue-error" }, v.message)),
        warnings.map((v) => el("li", { class: "issue-warning" }, v.message))),
    );
  }
}

async function copyDeck(side) {
  const deck = state.reports[side]?.deck;
  if (!deck) return;
  try {
    const text = await invoke("export_deck", { deck });
    await invoke("plugin:clipboard-manager|write_text", { text });
    toast(`Copied — paste it into ${GAMES[deck.game].client}`);
  } catch (err) {
    toast(`Couldn't copy: ${err}`, true);
  }
}

async function saveDeck(side) {
  const deck = state.reports[side]?.deck;
  if (!deck) return;
  const button = state.panels[side].save;
  const exists = state.library.some((d) => d.name === deck.name);

  const run = async () => {
    try {
      await invoke("save_deck", { deck });
      toast(`Saved “${deck.name}”`);
      refreshLibrary();
    } catch (err) {
      toast(`Couldn't save: ${err}`, true);
    }
  };

  if (exists) armOrRun(button, "Overwrite?", run);
  else run();
}

// ---------- comparison ----------

function setMode(mode) {
  state.mode = mode;
  for (const btn of document.querySelectorAll(".mode-btn")) {
    btn.setAttribute("aria-pressed", String(btn.dataset.mode === mode));
  }
  saveDraft();
  compare();
}

let compareSeq = 0;
async function compare() {
  const base = state.reports.base?.deck;
  const variant = state.reports.variant?.deck;
  const seq = ++compareSeq;

  if (!base || !variant) {
    renderEmpty(base, variant);
    return;
  }

  try {
    const diff = await invoke("compare_decks", { base, variant, mode: state.mode });
    if (seq === compareSeq) renderDiff(diff); // ignore out-of-date replies
  } catch (err) {
    toast(`Comparison failed: ${err}`, true);
  }
}

function renderEmpty(base, variant) {
  $("#results-body").hidden = true;
  $("#summary").replaceChildren();
  const empty = $("#results-empty");
  empty.hidden = false;

  const pending = [];
  if (!base) pending.push(state.reports.base ? "fix the Base deck" : "add a Base deck");
  if (!variant) pending.push(state.reports.variant ? "fix the Variant deck" : "add a Variant deck");
  empty.textContent = pending.length === 2 && !state.reports.base && !state.reports.variant
    ? "Paste two decklists to see what changes."
    : `To compare, ${pending.join(" and ")}.`;
}

// ---------- card images and prints ----------

// Card images from Limitless's CDN, the one image source (it uses PTCGL set codes).
// Checked 2026-12-10: 8,718 of 8,782 printings in data/cards.json have an image;
// the gaps are My First Battle, Futsal and a few event promos, shown as "No image".
function cardImage(set, number, size = "SM") {
  let code = set.toUpperCase();
  let n = String(number).toUpperCase();
  if (code === "PR-SW") { code = "SP"; n = n.replace(/^SWSH/, ""); } // PR-SW SWSH020 -> SP_020
  n = n.replace(/^([A-Z]*)0*(?=\d)/, "$1"); // "004" -> "4", "TG05" -> "TG5"
  if (/^\d+$/.test(n)) n = n.padStart(3, "0");
  return `https://limitlesstcg.nyc3.cdn.digitaloceanspaces.com/tpci/${code}/${code}_${n}_R_EN_${size}.png`;
}

// Magic images come from Scryfall by name: it also knows Arena's front-face-only names.
function magicImage(name) {
  return `https://api.scryfall.com/cards/named?exact=${encodeURIComponent(name)}&format=image&version=normal`;
}

/** Makes `node` show the card's image on hover and (Pokémon) its prints on click/Enter. */
function cardHover(node, card) {
  const magic = state.game === "Magic";
  const preview = $("#card-preview");
  preview.onerror = () => (preview.hidden = true);
  let timer;
  // Short delay so sweeping the mouse across a list doesn't request every image.
  node.addEventListener("mouseenter", () => {
    timer = setTimeout(() => {
      preview.src = magic ? magicImage(card.name) : cardImage(card.set_code, card.collector_number);
      preview.hidden = false;
    }, 150);
  });
  node.addEventListener("mouseleave", () => clearTimeout(timer));
  node.addEventListener("mousemove", (e) => {
    const w = 245, h = 342, gap = 16;
    const x = e.clientX + gap + w > innerWidth ? e.clientX - gap - w : e.clientX + gap;
    preview.style.left = `${Math.max(0, x)}px`;
    preview.style.top = `${Math.max(0, Math.min(e.clientY - h / 2, innerHeight - h))}px`;
  });
  node.addEventListener("mouseleave", () => (preview.hidden = true));
  // shortcut: the prints dialog reads Pokémon card data; Magic gets hover images only until it has printings data.
  if (magic) return node;
  node.classList.add("card-link");
  node.tabIndex = 0;
  node.addEventListener("click", () => showPrints(card));
  node.addEventListener("keydown", (e) => { if (e.key === "Enter") showPrints(card); });
  return node;
}

function printImage(set, number) {
  const img = el("img", { src: cardImage(set, number), alt: `${set} ${number}`, loading: "lazy" });
  img.addEventListener("error", () => img.replaceWith(el("div", { class: "no-image" }, "No image")), { once: true });
  return img;
}

async function showPrints(card) {
  $("#card-preview").hidden = true;
  $("#cd-title").textContent = card.name;
  $("#cd-sub").textContent = "Loading prints…";
  $("#cd-prints").replaceChildren();
  $("#card-dialog").showModal();

  let prints;
  try {
    prints = await invoke("card_prints", { card });
  } catch (err) {
    $("#cd-sub").textContent = `Couldn't load prints: ${err}`;
    return;
  }
  if (!prints.length) {
    prints = [{ set: card.set_code, number: card.collector_number, legal: null }];
    $("#cd-sub").textContent = `${card.set_code} ${card.collector_number} isn't in the card data, so its reprints are unknown.`;
  } else {
    const legal = prints.filter((p) => p.legal).length;
    $("#cd-sub").textContent =
      `${plural(prints.length, "print")} with the same name and text · ${legal} with a ${state.format || "Standard"}-legal mark`;
  }
  const isDeckPrint = (p) => cardImage(p.set, p.number) === cardImage(card.set_code, card.collector_number);
  $("#cd-prints").replaceChildren(
    ...prints.map((p) =>
      el("li", { class: `cd-print${isDeckPrint(p) ? " current" : ""}` },
        printImage(p.set, p.number),
        el("div", { class: "cd-meta" },
          el("strong", {}, `${p.set} ${p.number}`),
          p.set_name ? el("span", { class: "muted" }, p.set_name) : null,
          el("span", { class: "faint" }, [p.release, p.rarity].filter(Boolean).join(" · ")),
          p.legal == null ? null
            : el("span", { class: p.legal ? "status-ok" : "status-err" },
              `Mark ${p.mark || "—"} · ${p.legal ? "legal" : "not legal"}`)))),
  );
}

function setupCardDialog() {
  const dialog = $("#card-dialog");
  $("#cd-close").addEventListener("click", () => dialog.close());
  dialog.addEventListener("click", (e) => { if (e.target === dialog) dialog.close(); }); // backdrop
}

function cardRow(card, qty, sign, showPrinting) {
  return el("li", { class: "card-row" },
    el("span", { class: "qty" }, `${sign}${qty}`),
    cardHover(el("span", { class: "card-name", title: `${card.name} ${card.set_code} ${card.collector_number}` },
      card.name,
      showPrinting ? el("span", { class: "print" }, `${card.set_code} ${card.collector_number}`) : null), card));
}

function fillList(id, entries, sign, showPrinting) {
  const list = $(id);
  list.replaceChildren(
    ...(entries.length
      ? entries.map(([card, qty]) => cardRow(card, qty, sign, showPrinting))
      : [el("li", { class: "none" }, "None")]),
  );
}

function renderDiff(diff) {
  const exact = diff.mode === "ExactPrinting";
  $("#results-empty").hidden = true;
  $("#results-body").hidden = false;

  fillList("#list-cut", diff.cut, "−", exact);
  fillList("#list-add", diff.added, "+", exact);
  fillList("#list-keep", diff.remaining, "", exact);

  const cut = sum(diff.cut);
  const added = sum(diff.added);
  const kept = sum(diff.remaining);
  $("#count-cut").textContent = cut;
  $("#count-add").textContent = added;
  $("#count-keep").textContent = kept;

  const swaps = diff.printing_swaps;
  $("#swaps").hidden = swaps.length === 0;
  $("#list-swaps").replaceChildren(
    ...swaps.map((s) =>
      el("li", { class: "swap-row" },
        cardHover(el("span", { class: "swap-name" }, s.name), s.to[0][0]),
        el("span", { class: "print" }, s.from.map(([c, q]) => `${q}× ${c.set_code} ${c.collector_number}`).join(", ")),
        el("span", { class: "swap-arrow" }, "→"),
        el("span", { class: "print" }, s.to.map(([c, q]) => `${q}× ${c.set_code} ${c.collector_number}`).join(", ")))),
  );

  // Only MTG decks have sideboards; the section stays hidden for Pokémon.
  const side = diff.sideboard;
  const sbCut = side ? sum(side.cut) : 0;
  const sbAdded = side ? sum(side.added) : 0;
  $("#sideboard").hidden = !side;
  if (side) {
    fillList("#sb-list-cut", side.cut, "−", exact);
    fillList("#sb-list-add", side.added, "+", exact);
    fillList("#sb-list-keep", side.remaining, "", exact);
    $("#sb-count-cut").textContent = sbCut;
    $("#sb-count-add").textContent = sbAdded;
    $("#sb-count-keep").textContent = sum(side.remaining);
  }

  const summary = $("#summary");
  if (cut === 0 && added === 0 && swaps.length === 0 && sbCut === 0 && sbAdded === 0) {
    summary.replaceChildren(el("span", { class: "chip same" }, "Identical decks"));
  } else {
    const chips = [
      el("span", { class: "chip cut" }, `−${cut} cut`),
      el("span", { class: "chip add" }, `+${added} added`),
    ];
    if (swaps.length) chips.push(el("span", { class: "chip swap" }, plural(swaps.length, "printing swap")));
    if (sbCut || sbAdded) chips.push(el("span", { class: "chip swap" }, `Sideboard −${sbCut} +${sbAdded}`));
    summary.replaceChildren(...chips);
  }
}

// ---------- library ----------

async function refreshLibrary() {
  let view;
  try {
    view = await invoke("list_decks");
  } catch (err) {
    toast(`Couldn't read saved decks: ${err}`, true);
    return;
  }
  state.library = view.decks;
  const decks = view.decks.filter((d) => d.game === state.game);

  $("#library-list").replaceChildren(
    ...decks.map((deck) => {
      const del = el("button", { type: "button", class: "btn ghost mini danger", title: "Delete this saved deck" }, "Delete");
      del.addEventListener("click", () =>
        armOrRun(del, "Delete?", async () => {
          try {
            await invoke("delete_deck", { name: deck.name });
            toast(`Deleted “${deck.name}”`);
            refreshLibrary();
          } catch (err) {
            toast(`Couldn't delete: ${err}`, true);
          }
        }));

      return el("li", { class: "lib-item" },
        el("div", { class: "lib-name", title: deck.name }, deck.name),
        el("div", { class: "lib-meta" }, `${deck.total_cards} cards`),
        el("div", { class: "lib-actions" },
          el("button", { type: "button", class: "btn ghost mini", onclick: () => loadInto("base", deck.name) }, "→ Base"),
          el("button", { type: "button", class: "btn ghost mini", onclick: () => loadInto("variant", deck.name) }, "→ Variant"),
          del));
    }),
  );

  $("#library-empty").hidden = decks.length > 0;
  const broken = $("#library-broken");
  broken.hidden = view.broken.length === 0;
  broken.textContent = view.broken.length
    ? `Couldn't read: ${view.broken.join(", ")}`
    : "";
}

async function loadInto(side, name) {
  try {
    const loaded = await invoke("load_deck", { name });
    const panel = state.panels[side];
    panel.name.value = loaded.name;
    panel.text.value = loaded.text;
    saveDraft();
    analyze(side);
  } catch (err) {
    toast(`Couldn't load: ${err}`, true);
  }
}

// ---------- card data panel ----------

async function refreshRulesInfo() {
  let info;
  try {
    info = await invoke("rules_info", { game: state.game, format: state.mtgFormat });
  } catch {
    return; // statuses fall back to "Standard"
  }
  state.format = info.format;

  // (replaceChildren would turn a null into the text "null", so build the list first.)
  const badgeParts = [];
  if (info.downloaded) badgeParts.push(el("span", { class: "live", title: "Using downloaded card data" }));
  badgeParts.push(`${info.format} · card data ${info.card_data_date}`);
  badgeParts.push(el("span", { class: "chev", "aria-hidden": "true" }, "▾"));
  $("#rules-info").replaceChildren(...badgeParts);

  $("#df-format").textContent = `${info.format} (regulation marks H and later)`;
  $("#df-cards").textContent = info.card_count.toLocaleString();
  const newest = info.newest_set;
  $("#df-newest").replaceChildren(
    ...(newest
      ? [`${newest.name} `, el("span", { class: "sub" }, `${newest.code}${newest.release ? ", released " + newest.release : ""}`)]
      : ["—"]),
  );
  $("#df-date").replaceChildren(
    info.card_data_date,
    el("span", { class: "sub" }, info.downloaded ? " · downloaded" : " · built into the app"),
  );
  $("#df-source").textContent = info.card_data_source;
  $("#df-reset").hidden = !info.downloaded;
}

function openDataPanel(open) {
  $("#data-panel").hidden = !open;
  $("#rules-info").setAttribute("aria-expanded", String(open));
}

function showProgress(percent, text) {
  $("#df-progress").hidden = false;
  $("#df-bar").style.width = `${Math.max(3, Math.min(100, percent))}%`;
  $("#df-progress-text").textContent = text;
}

function showResult(text, kind) {
  const node = $("#df-result");
  node.hidden = false;
  node.className = `small df-result ${kind || ""}`;
  node.textContent = text;
}

/** Human summary of an UpdateSummary from the backend. */
function describeUpdate(s) {
  const parts = [];
  if (s.new_sets.length) parts.push(`Added ${s.new_sets.join(", ")}.`);
  else if (s.fetched) parts.push(`Downloaded ${plural(s.fetched, "new card")}.`);
  else parts.push("No new sets: you already have the latest cards.");
  if (s.filled_sets.length) parts.push(`Regulation marks completed for ${s.filled_sets.join(", ")}.`);
  if (s.unavailable_sets.length) {
    parts.push(`Couldn't reach pokemontcg.io for ${s.unavailable_sets.join(", ")}; try again later.`);
  }
  return parts.join(" ");
}

async function updateCardData() {
  const button = $("#df-update");
  button.disabled = true;
  $("#df-reset").disabled = true;
  $("#df-result").hidden = true;
  button.textContent = "Checking…";
  showProgress(3, "Connecting…");

  const unlisten = await watchUpdateProgress((p) => {
    if (p.stage === "ListingSets") showProgress(6, "Looking for new sets…");
    else if (p.stage === "FetchingCards") {
      if (p.total === 0) showProgress(85, "No new cards to download.");
      else showProgress(10 + (75 * p.done) / p.total, `Downloading cards: ${p.done} of ${p.total}`);
    } else if (p.stage === "FillingGaps") showProgress(92, `Checking regulation marks for ${p.set}…`);
  });

  try {
    const summary = await invoke("update_card_data");
    showProgress(100, "Done.");
    showResult(describeUpdate(summary), "ok");
    await refreshRulesInfo();
    // Re-check both decks against the new data.
    await Promise.all(Object.keys(SIDES).map(analyze));
  } catch (err) {
    showResult(`Update failed: ${err}`, "err");
  } finally {
    unlisten();
    $("#df-progress").hidden = true;
    button.disabled = false;
    $("#df-reset").disabled = false;
    button.textContent = "Check for new cards";
  }
}

function setupDataPanel() {
  const badge = $("#rules-info");
  badge.addEventListener("click", (e) => {
    e.stopPropagation();
    openDataPanel($("#data-panel").hidden);
  });
  $("#data-panel").addEventListener("click", (e) => e.stopPropagation());
  document.addEventListener("click", () => openDataPanel(false));
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape") openDataPanel(false);
  });

  $("#df-update").addEventListener("click", updateCardData);

  const reset = $("#df-reset");
  reset.addEventListener("click", () =>
    armOrRun(reset, "Delete download?", async () => {
      try {
        await invoke("reset_card_data");
        showResult("Using the card data built into the app.", "");
        await refreshRulesInfo();
        await Promise.all(Object.keys(SIDES).map(analyze));
      } catch (err) {
        showResult(`Couldn't reset: ${err}`, "err");
      }
    }));
}

// ---------- start ----------

async function init() {
  setupDataPanel();
  setupCardDialog();

  const draft = loadDraft();
  state.game = draft.game in GAMES ? draft.game : "Pokemon";
  state.mtgFormat = draft.mtgFormat === "Pioneer" ? "Pioneer" : "Standard";
  buildPanels();
  fillPanels(state.game);
  $("#game").addEventListener("change", (e) => setGame(e.target.value));
  $("#mtg-format").addEventListener("change", async (e) => {
    state.mtgFormat = e.target.value;
    writeDraft();
    await refreshRulesInfo();
    await Promise.all(Object.keys(SIDES).map(analyze));
  });

  for (const btn of document.querySelectorAll(".mode-btn")) {
    btn.addEventListener("click", () => setMode(btn.dataset.mode));
  }
  setMode(draft.mode === "ExactPrinting" ? "ExactPrinting" : "Functional");

  invoke("library_dir").then((dir) => ($("#library-dir").textContent = dir)).catch(() => {});
  (TAURI ? TAURI.app.getVersion() : invoke("app_version")).then((v) => ($("#app-version").textContent = `Listsmith v${v}`)).catch(() => {});

  await refreshForGame();
}

init();
