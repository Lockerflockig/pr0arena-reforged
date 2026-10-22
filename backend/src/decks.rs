//! Deck-Editor: Decks laden, speichern, löschen – immer mit Besitzprüfung.
//! Decks liegen in der eigenen Deck-DB (`deck_store.rs`); pr0data liefert nur die Sammlung.

use std::collections::{BTreeSet, HashMap, HashSet};

use serde::Serialize;

use crate::data::OwnedCard;
use crate::deck_store::DeckStoreError;
use crate::engine::CardTemplate;
use crate::hub::Hub;
use crate::net::protocol::UserInfo;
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
/// ausgeschalteten Sets und keine einzeln ausgeschalteten Karten, Deckgröße laut Einstellungen.
pub fn validate(
    name: &str,
    card_ids: &[i64],
    owned: &[OwnedCard],
    set_enabled: impl Fn(Option<&str>) -> bool,
    cards_off: &BTreeSet<i64>,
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
        if cards_off.contains(&card.base_card_id) {
            return Err(UserError::new("card_disabled", format!("„{}“ ist gerade ausgeschaltet", card.name)).with("card", &card.name));
        }
    }
    rules.check(card_ids.len())?;
    Ok(name.to_string())
}

/// Darf mit diesem Deck gespielt werden? (Anmelden zum Spiel und Spielstart)
/// Prüft die aktuellen Einstellungen: keine Karten aus ausgeschalteten Sets, keine ausgeschalteten Karten, Deckgröße.
pub fn check_playable(cards: &[CardTemplate], settings: &Snapshot, cards_off: &BTreeSet<i64>) -> Result<(), UserError> {
    let off: Vec<&str> = cards
        .iter()
        .filter(|c| !settings.set_enabled(c.set.as_deref()) || cards_off.contains(&i64::from(c.base_card_id)))
        .map(|c| c.name.as_str())
        .collect();
    if !off.is_empty() {
        const SHOWN: usize = 3;
        let mut names = off.iter().take(SHOWN).copied().collect::<Vec<_>>().join(", ");
        if off.len() > SHOWN {
            names.push_str(", …");
        }
        return Err(UserError::new(
            "deck_has_disabled_sets",
            format!("Dein Deck enthält {} ausgeschaltete Karte(n) ({names}) – im Deck-Editor austauschen", off.len()),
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

/// Fehler der Deck-DB für Spieler: nur Code + allgemeiner Text; den echten Fehler sieht der Admin im Server-Log
pub fn store_err(code: &'static str, action: &'static str) -> impl Fn(DeckStoreError) -> UserError {
    move |e| match e {
        DeckStoreError::NotFound => not_your_deck(),
        DeckStoreError::Db(e) => {
            tracing::error!("Deck-DB ({action}): {e}");
            UserError::new(code, format!("{action} fehlgeschlagen – bitte später erneut versuchen"))
        }
    }
}

pub fn not_your_deck() -> UserError {
    UserError::new("not_your_deck", "Dieses Deck gehört dir nicht")
}

pub async fn load(hub: &Hub, user_id: i64, deck_id: i64) -> Result<DeckDetail, UserError> {
    let deck = hub.decks.get_owned(user_id, deck_id).map_err(store_err("deck_load_failed", "Deck laden"))?;
    Ok(DeckDetail { deck_id, name: deck.name, card_ids: deck.card_ids })
}

pub async fn save(
    hub: &Hub,
    settings: &Snapshot,
    user: &UserInfo,
    deck_id: Option<i64>,
    name: &str,
    card_ids: &[i64],
) -> Result<i64, UserError> {
    if let Some(id) = deck_id {
        hub.decks.get_owned(user.id, id).map_err(store_err("deck_load_failed", "Deck laden"))?;
    }
    let owned = hub.user_cards(user.id).await.map_err(api_err("collection_load_failed", "Sammlung laden"))?;
    // frische Sammlung auch fürs Spielen merken (sonst fehlen gerade erhaltene Karten bis zu 30 s)
    hub.remember_collection(user.id, std::sync::Arc::new(owned.clone()));
    let name = validate(name, card_ids, &owned, |s| settings.set_enabled(s), &hub.cards.disabled(), settings.deck_rules)?;
    hub.decks.save(user.id, (&user.name, &user.avatar), deck_id, &name, card_ids).map_err(store_err("deck_save_failed", "Speichern"))
}

pub async fn delete(hub: &Hub, user_id: i64, deck_id: i64) -> Result<(), UserError> {
    match hub.decks.delete(user_id, deck_id) {
        Ok(true) => Ok(()),
        Ok(false) => Err(not_your_deck()),
        Err(e) => {
            tracing::error!("Deck-DB (Löschen): {e}");
            Err(UserError::new("deck_delete_failed", "Löschen fehlgeschlagen – bitte später erneut versuchen"))
        }
    }
}

/// Karten eines Decks aus der aktuellen Sammlung des Besitzers. Fehlt ein Exemplar (abgegeben,
/// getauscht), ist das Deck nicht spielbar, bis es im Deck-Editor angepasst wurde.
pub fn resolve(card_ids: &[i64], owned: &[OwnedCard]) -> Result<Vec<CardTemplate>, UserError> {
    let by_id: HashMap<i64, &OwnedCard> = owned.iter().map(|c| (c.id, c)).collect();
    let missing = card_ids.iter().filter(|id| !by_id.contains_key(id)).count();
    if missing > 0 {
        return Err(UserError::new(
            "deck_cards_missing",
            format!("{missing} Karte(n) aus deinem Deck sind nicht mehr in deiner Sammlung – im Deck-Editor austauschen"),
        )
        .with("count", missing));
    }
    Ok(card_ids.iter().map(|id| by_id[id].to_template()).collect())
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
        assert_eq!(validate("  Mein Deck ", &[1, 2], &owned, all, &BTreeSet::new(), FREE), Ok("Mein Deck".into()));
        assert!(validate("   ", &[1], &owned, all, &BTreeSet::new(), FREE).is_err(), "leerer Name");
        assert!(validate(&"x".repeat(41), &[1], &owned, all, &BTreeSet::new(), FREE).is_err(), "Name zu lang");
        assert!(validate("D", &[], &owned, all, &BTreeSet::new(), FREE).is_err(), "leeres Deck");
        assert!(validate("D", &[1, 1], &owned, all, &BTreeSet::new(), FREE).is_err(), "Exemplar doppelt");
        assert_eq!(
            validate("D", &[1, 3], &owned, all, &BTreeSet::new(), FREE).unwrap_err().code,
            "card_variant_duplicate",
            "Basiskarte doppelt"
        );
        assert_eq!(validate("D", &[99], &owned, all, &BTreeSet::new(), FREE).unwrap_err().code, "card_not_owned", "fremde Karte");
    }

    #[test]
    fn deck_size_is_checked_on_save() {
        let owned = [card(1, 10), card(2, 20)];
        let all = |_: Option<&str>| true;
        let two = DeckRules { exact_cards: 2, ..FREE };
        assert_eq!(validate("D", &[1], &owned, all, &BTreeSet::new(), two).unwrap_err().code, "deck_size_exact");
        assert!(validate("D", &[1, 2], &owned, all, &BTreeSet::new(), two).is_ok());
    }

    fn template(name: &str, set: Option<&str>) -> CardTemplate {
        CardTemplate { base_card_id: 1, name: name.into(), image_url: String::new(), stats: Vec::new(), set: set.map(Into::into) }
    }

    #[test]
    fn playable_check_names_cards_from_disabled_sets_and_checks_size() {
        let settings = crate::settings::test_snapshot(serde_json::json!({ "sets": { "allstars": false }, "decks": { "min_cards": 3 } }));
        let deck = [template("A", Some("allstars")), template("B", Some("classic")), template("C", None)];
        let e = check_playable(&deck, &settings, &BTreeSet::new()).unwrap_err();
        assert_eq!((e.code, e.params["count"].as_str(), e.params["cards"].as_str()), ("deck_has_disabled_sets", "1", "A"));
        assert_eq!(check_playable(&deck[1..], &settings, &BTreeSet::new()).unwrap_err().code, "deck_too_small");
        let ok = [template("B", Some("classic")), template("C", None), template("D", None)];
        assert!(check_playable(&ok, &settings, &BTreeSet::new()).is_ok());
    }

    #[test]
    fn single_disabled_cards_are_rejected_and_block_playing() {
        let owned = [card(1, 10), card(2, 20)];
        let all = |_: Option<&str>| true;
        let off: BTreeSet<i64> = [20].into();
        let e = validate("D", &[1, 2], &owned, all, &off, FREE).unwrap_err();
        assert_eq!((e.code, e.params["card"].as_str()), ("card_disabled", "K20"));
        assert!(validate("D", &[1], &owned, all, &off, FREE).is_ok());
        let settings = crate::settings::test_snapshot(serde_json::json!({}));
        let mut b = template("B", None);
        b.base_card_id = 20;
        let e = check_playable(&[template("A", None), b], &settings, &off).unwrap_err();
        assert_eq!((e.code, e.params["cards"].as_str()), ("deck_has_disabled_sets", "B"));
    }

    #[test]
    fn deck_is_resolved_from_the_current_collection() {
        let mut a = card(1, 10);
        a.stats = vec![crate::engine::Stat { name: "REP".into(), value: 80 }];
        let owned = [a, card(2, 20)];
        let t = resolve(&[2, 1], &owned).unwrap();
        assert_eq!(t.iter().map(|c| c.base_card_id).collect::<Vec<_>>(), vec![20, 10], "Reihenfolge des Decks");
        assert_eq!(t[1].stats[0].value, 80);
        let e = resolve(&[1, 3, 4], &owned).unwrap_err();
        assert_eq!((e.code, e.params["count"].as_str()), ("deck_cards_missing", "2"));
    }

    #[test]
    fn disabled_sets_are_rejected() {
        let mut off = card(1, 10);
        off.set = Some("allstars".into());
        let owned = [off, card(2, 20)];
        let no_allstars = |s: Option<&str>| s != Some("allstars");
        assert_eq!(validate("D", &[1], &owned, no_allstars, &BTreeSet::new(), FREE).unwrap_err().code, "card_set_disabled");
        assert!(validate("D", &[2], &owned, no_allstars, &BTreeSet::new(), FREE).is_ok(), "Karte ohne Set ist immer erlaubt");
    }
}
