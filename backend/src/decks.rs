//! Deck-Editor: Decks laden, speichern, löschen – immer mit Besitzprüfung.
//! (Der alte Server ließ das Löschen und Anzeigen fremder Decks zu.)

use std::collections::{HashMap, HashSet};

use serde::Serialize;

use crate::data::{DataSource, OwnedCard};
use crate::settings::Snapshot;

pub const MAX_NAME_CHARS: usize = 40;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct DeckDetail {
    pub deck_id: i64,
    pub name: String,
    pub card_ids: Vec<i64>,
}

/// Prüft ein Deck gegen die Sammlung des Users. Gibt den bereinigten Namen zurück.
/// Regeln: Name nicht leer, nur eigene Karten, jede Basiskarte höchstens einmal, keine Karten aus ausgeschalteten Sets.
pub fn validate(
    name: &str,
    card_ids: &[i64],
    owned: &[OwnedCard],
    set_enabled: impl Fn(Option<&str>) -> bool,
) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Das Deck braucht einen Namen".into());
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Err(format!("Der Name darf höchstens {MAX_NAME_CHARS} Zeichen lang sein"));
    }
    if card_ids.is_empty() {
        return Err("Das Deck braucht mindestens eine Karte".into());
    }

    let base_of: HashMap<i64, &OwnedCard> = owned.iter().map(|c| (c.id, c)).collect();
    let mut ids = HashSet::new();
    let mut bases = HashSet::new();
    for id in card_ids {
        let card = base_of.get(id).ok_or("Eine Karte gehört nicht zu deiner Sammlung")?;
        if !ids.insert(*id) {
            return Err(format!("„{}“ ist doppelt im Deck", card.name));
        }
        if !bases.insert(card.base_card_id) {
            return Err(format!("„{}“ ist schon in einer anderen Variante im Deck", card.name));
        }
        if !set_enabled(card.set.as_deref()) {
            return Err(format!("„{}“ gehört zu einem ausgeschalteten Set", card.name));
        }
    }
    Ok(name.to_string())
}

fn api_err(action: &str) -> impl Fn(crate::api::ApiError) -> String + '_ {
    move |e| {
        tracing::warn!("Deck-Editor ({action}): {e}");
        format!("{action} fehlgeschlagen – bitte später erneut versuchen")
    }
}

/// Name des Decks, falls es dem User gehört.
async fn owned_deck_name(data: &dyn DataSource, user_id: i64, deck_id: i64) -> Result<String, String> {
    let decks = data.user_decks(user_id).await.map_err(api_err("Decks laden"))?;
    decks
        .into_iter()
        .find(|d| d.id == deck_id)
        .map(|d| d.name)
        .ok_or_else(|| "Dieses Deck gehört dir nicht".into())
}

pub async fn load(data: &dyn DataSource, user_id: i64, deck_id: i64) -> Result<DeckDetail, String> {
    let name = owned_deck_name(data, user_id, deck_id).await?;
    let card_ids = data.deck_card_ids(deck_id).await.map_err(api_err("Deck laden"))?;
    Ok(DeckDetail { deck_id, name, card_ids })
}

pub async fn save(
    data: &dyn DataSource,
    settings: &Snapshot,
    user_id: i64,
    deck_id: Option<i64>,
    name: &str,
    card_ids: &[i64],
) -> Result<i64, String> {
    if let Some(id) = deck_id {
        owned_deck_name(data, user_id, id).await?;
    }
    let owned = data.user_cards(user_id).await.map_err(api_err("Sammlung laden"))?;
    let name = validate(name, card_ids, &owned, |s| settings.set_enabled(s))?;
    data.save_deck(user_id, deck_id, &name, card_ids).await.map_err(api_err("Speichern"))
}

pub async fn delete(data: &dyn DataSource, user_id: i64, deck_id: i64) -> Result<(), String> {
    owned_deck_name(data, user_id, deck_id).await?;
    data.delete_deck(deck_id).await.map_err(api_err("Löschen"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(id: i64, base: i64) -> OwnedCard {
        OwnedCard { id, base_card_id: base, name: format!("K{base}"), variant: None, image_url: String::new(), set: None, stats: Vec::new() }
    }

    #[test]
    fn validation_rules() {
        let owned = [card(1, 10), card(2, 20), card(3, 10)];
        let all = |_: Option<&str>| true;
        assert_eq!(validate("  Mein Deck ", &[1, 2], &owned, all), Ok("Mein Deck".into()));
        assert!(validate("   ", &[1], &owned, all).is_err(), "leerer Name");
        assert!(validate(&"x".repeat(41), &[1], &owned, all).is_err(), "Name zu lang");
        assert!(validate("D", &[], &owned, all).is_err(), "leeres Deck");
        assert!(validate("D", &[1, 1], &owned, all).is_err(), "Exemplar doppelt");
        assert!(validate("D", &[1, 3], &owned, all).unwrap_err().contains("Variante"), "Basiskarte doppelt");
        assert!(validate("D", &[99], &owned, all).unwrap_err().contains("Sammlung"), "fremde Karte");
    }

    #[test]
    fn disabled_sets_are_rejected() {
        let mut off = card(1, 10);
        off.set = Some("allstars".into());
        let owned = [off, card(2, 20)];
        let no_allstars = |s: Option<&str>| s != Some("allstars");
        assert!(validate("D", &[1], &owned, no_allstars).unwrap_err().contains("Set"));
        assert!(validate("D", &[2], &owned, no_allstars).is_ok(), "Karte ohne Set ist immer erlaubt");
    }
}
