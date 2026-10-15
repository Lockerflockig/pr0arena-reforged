//! Deck-Editor: Decks laden, speichern, löschen – immer mit Besitzprüfung.
//! (Der alte Server ließ das Löschen und Anzeigen fremder Decks zu.)

use std::collections::{HashMap, HashSet};

use serde::Serialize;

use crate::data::{DataSource, OwnedCard};
use crate::engine::CardTemplate;
use crate::settings::{DeckRules, Snapshot};
use crate::user_error::UserError;

pub const MAX_NAME_CHARS: usize = 40;

#[derive(Debug, Clone, Serialize, PartialEq, Eq, ts_rs::TS)]
pub struct DeckDetail {
    pub deck_id: i64,
    pub name: String,
    pub card_ids: Vec<i64>,
}

/// Prüft ein Deck gegen die Sammlung des Users. Gibt den bereinigten Namen zurück.
/// Regeln: Name nicht leer, nur eigene Karten, jede Basiskarte höchstens einmal, keine Karten aus
/// ausgeschalteten Sets, Deckgröße laut Einstellungen.
pub fn validate(
    name: &str,
    card_ids: &[i64],
    owned: &[OwnedCard],
    set_enabled: impl Fn(Option<&str>) -> bool,
    rules: DeckRules,
) -> Result<String, UserError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(UserError::new("deck_name_missing", "Das Deck braucht einen Namen"));
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Err(UserError::new("deck_name_too_long", format!("Der Name darf höchstens {MAX_NAME_CHARS} Zeichen lang sein"))
            .with("max", MAX_NAME_CHARS));
    }
    if card_ids.is_empty() {
        return Err(UserError::new("deck_empty", "Das Deck braucht mindestens eine Karte"));
    }

    let base_of: HashMap<i64, &OwnedCard> = owned.iter().map(|c| (c.id, c)).collect();
    let mut ids = HashSet::new();
    let mut bases = HashSet::new();
    for id in card_ids {
        let card = base_of.get(id).ok_or_else(|| UserError::new("card_not_owned", "Eine Karte gehört nicht zu deiner Sammlung"))?;
        if !ids.insert(*id) {
            return Err(UserError::new("card_duplicate", format!("„{}“ ist doppelt im Deck", card.name)).with("card", &card.name));
        }
        if !bases.insert(card.base_card_id) {
            return Err(UserError::new("card_variant_duplicate", format!("„{}“ ist schon in einer anderen Variante im Deck", card.name))
                .with("card", &card.name));
        }
        if !set_enabled(card.set.as_deref()) {
            return Err(UserError::new("card_set_disabled", format!("„{}“ gehört zu einem ausgeschalteten Set", card.name))
                .with("card", &card.name));
        }
    }
    rules.check(card_ids.len())?;
    Ok(name.to_string())
}

/// Darf mit diesem Deck gespielt werden? (Anmelden zum Spiel und Spielstart)
/// Prüft die aktuellen Einstellungen: keine Karten aus ausgeschalteten Sets, Deckgröße.
pub fn check_playable(cards: &[CardTemplate], settings: &Snapshot) -> Result<(), UserError> {
    let off: Vec<&str> = cards.iter().filter(|c| !settings.set_enabled(c.set.as_deref())).map(|c| c.name.as_str()).collect();
    if !off.is_empty() {
        const SHOWN: usize = 3;
        let mut names = off.iter().take(SHOWN).copied().collect::<Vec<_>>().join(", ");
        if off.len() > SHOWN {
            names.push_str(", …");
        }
        return Err(UserError::new(
            "deck_has_disabled_sets",
            format!("Dein Deck enthält {} Karte(n) aus ausgeschalteten Sets ({names}) – im Deck-Editor austauschen", off.len()),
        )
        .with("count", off.len())
        .with("cards", names));
    }
    settings.deck_rules.check(cards.len())
}

fn api_err(code: &'static str, action: &'static str) -> impl Fn(crate::api::ApiError) -> UserError {
    move |e| {
        tracing::warn!("Deck-Editor ({action}): {e}");
        UserError::new(code, format!("{action} fehlgeschlagen – bitte später erneut versuchen"))
    }
}

/// Name des Decks, falls es dem User gehört.
async fn owned_deck_name(data: &dyn DataSource, user_id: i64, deck_id: i64) -> Result<String, UserError> {
    let decks = data.user_decks(user_id).await.map_err(api_err("decks_load_failed", "Decks laden"))?;
    decks
        .into_iter()
        .find(|d| d.id == deck_id)
        .map(|d| d.name)
        .ok_or_else(|| UserError::new("not_your_deck", "Dieses Deck gehört dir nicht"))
}

pub async fn load(data: &dyn DataSource, user_id: i64, deck_id: i64) -> Result<DeckDetail, UserError> {
    let name = owned_deck_name(data, user_id, deck_id).await?;
    let card_ids = data.deck_card_ids(deck_id).await.map_err(api_err("deck_load_failed", "Deck laden"))?;
    Ok(DeckDetail { deck_id, name, card_ids })
}

pub async fn save(
    data: &dyn DataSource,
    settings: &Snapshot,
    user_id: i64,
    deck_id: Option<i64>,
    name: &str,
    card_ids: &[i64],
) -> Result<i64, UserError> {
    if let Some(id) = deck_id {
        owned_deck_name(data, user_id, id).await?;
    }
    let owned = data.user_cards(user_id).await.map_err(api_err("collection_load_failed", "Sammlung laden"))?;
    let name = validate(name, card_ids, &owned, |s| settings.set_enabled(s), settings.deck_rules)?;
    data.save_deck(user_id, deck_id, &name, card_ids).await.map_err(api_err("deck_save_failed", "Speichern"))
}

pub async fn delete(data: &dyn DataSource, user_id: i64, deck_id: i64) -> Result<(), UserError> {
    owned_deck_name(data, user_id, deck_id).await?;
    data.delete_deck(deck_id).await.map_err(api_err("deck_delete_failed", "Löschen"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(id: i64, base: i64) -> OwnedCard {
        OwnedCard {
            id,
            base_card_id: base,
            name: format!("K{base}"),
            variant: None,
            image_url: String::new(),
            set: None,
            stats: Vec::new(),
        }
    }

    const FREE: DeckRules = DeckRules { min_cards: 0, max_cards: 0, exact_cards: 0 };

    #[test]
    fn validation_rules() {
        let owned = [card(1, 10), card(2, 20), card(3, 10)];
        let all = |_: Option<&str>| true;
        assert_eq!(validate("  Mein Deck ", &[1, 2], &owned, all, FREE), Ok("Mein Deck".into()));
        assert!(validate("   ", &[1], &owned, all, FREE).is_err(), "leerer Name");
        assert!(validate(&"x".repeat(41), &[1], &owned, all, FREE).is_err(), "Name zu lang");
        assert!(validate("D", &[], &owned, all, FREE).is_err(), "leeres Deck");
        assert!(validate("D", &[1, 1], &owned, all, FREE).is_err(), "Exemplar doppelt");
        assert_eq!(validate("D", &[1, 3], &owned, all, FREE).unwrap_err().code, "card_variant_duplicate", "Basiskarte doppelt");
        assert_eq!(validate("D", &[99], &owned, all, FREE).unwrap_err().code, "card_not_owned", "fremde Karte");
    }

    #[test]
    fn deck_size_is_checked_on_save() {
        let owned = [card(1, 10), card(2, 20)];
        let all = |_: Option<&str>| true;
        let two = DeckRules { exact_cards: 2, ..FREE };
        assert_eq!(validate("D", &[1], &owned, all, two).unwrap_err().code, "deck_size_exact");
        assert!(validate("D", &[1, 2], &owned, all, two).is_ok());
    }

    fn template(name: &str, set: Option<&str>) -> CardTemplate {
        CardTemplate { base_card_id: 1, name: name.into(), image_url: String::new(), stats: Vec::new(), set: set.map(Into::into) }
    }

    #[test]
    fn playable_check_names_cards_from_disabled_sets_and_checks_size() {
        let settings = crate::settings::test_snapshot(serde_json::json!({ "sets": { "allstars": false }, "decks": { "min_cards": 3 } }));
        let deck = [template("A", Some("allstars")), template("B", Some("classic")), template("C", None)];
        let e = check_playable(&deck, &settings).unwrap_err();
        assert_eq!((e.code, e.params["count"].as_str(), e.params["cards"].as_str()), ("deck_has_disabled_sets", "1", "A"));
        assert_eq!(check_playable(&deck[1..], &settings).unwrap_err().code, "deck_too_small");
        let ok = [template("B", Some("classic")), template("C", None), template("D", None)];
        assert!(check_playable(&ok, &settings).is_ok());
    }

    #[test]
    fn disabled_sets_are_rejected() {
        let mut off = card(1, 10);
        off.set = Some("allstars".into());
        let owned = [off, card(2, 20)];
        let no_allstars = |s: Option<&str>| s != Some("allstars");
        assert_eq!(validate("D", &[1], &owned, no_allstars, FREE).unwrap_err().code, "card_set_disabled");
        assert!(validate("D", &[2], &owned, no_allstars, FREE).is_ok(), "Karte ohne Set ist immer erlaubt");
    }
}
