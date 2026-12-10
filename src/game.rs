//! Which trading card game a deck belongs to, and what each game provides.

use serde::{Deserialize, Serialize};

use crate::deck::Deck;
use crate::parser::{DeckParser, ParseError, PtcglParser};
use crate::rules::{PokemonTcg, TcgRules};

/// The games Listsmith supports. Stored on every deck.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GameId {
    /// Decks saved before multi-game support have no `game` field and load as this.
    #[default]
    Pokemon,
    Magic,
}

/// Everything one game plugs into the app: reading and writing its decklist
/// format, plus its deck rules (via `TcgRules`, for the format chosen when
/// the rules were built).
pub trait Game: TcgRules {
    fn id(&self) -> GameId;
    /// Reads the game's usual decklist text (its client's clipboard export).
    fn parse(&self, text: &str, deck_name: &str) -> Result<Deck, ParseError>;
    /// Writes a deck back out in that same text format.
    fn export(&self, deck: &Deck) -> String;
}

impl Game for PokemonTcg<'_> {
    fn id(&self) -> GameId {
        GameId::Pokemon
    }

    fn parse(&self, text: &str, deck_name: &str) -> Result<Deck, ParseError> {
        PtcglParser.parse_str(text, deck_name)
    }

    fn export(&self, deck: &Deck) -> String {
        deck.export_ptcgl()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::carddb::CardDatabase;
    use crate::date::Date;
    use crate::rules::STANDARD_2026;

    #[test]
    fn pokemon_game_round_trips_a_decklist() {
        let db = CardDatabase::from_json(r#"{ "generated": "x", "source": "x", "sets": {}, "cards": [] }"#).unwrap();
        let game = PokemonTcg::new(&db, &STANDARD_2026, Date::parse("2026-11-28").unwrap());
        let deck = game.parse("Pokémon: 1\n2 Pidgey OBF 162\n\nTotal Cards: 2\n", "T").unwrap();
        assert_eq!(game.id(), GameId::Pokemon);
        assert_eq!(deck.game, GameId::Pokemon);
        assert_eq!(game.parse(&game.export(&deck), "T").unwrap().cards, deck.cards);
    }
}
