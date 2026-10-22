//! Datenauskunft (Art. 15/20 DSGVO): alles, was zu einem Spieler gespeichert ist – fürs Dev-Panel
//! und für „Meine Daten“ im Profil. Daten anderer Spieler (Namen in Verdachtsfällen) und interne
//! Notizen bleiben draußen.

use serde_json::{Value, json};

/// Steht nach dem Löschen eines Spielers in Spielen und Turnieren, die andere betreffen
pub const DELETED_ID: i64 = 0;
pub const DELETED_NAME: &str = "Gelöschter Spieler";

/// Alle Daten eines Spielers löschen (Art. 17 DSGVO). PvP-Spiele und Turniere werden anonymisiert, damit Gegner ihre
/// Historie behalten; Spiele gegen die KI verschwinden. Nicht, solange der Spieler spielt. Gibt eine Übersicht
/// ohne personenbezogene Daten zurück.
pub fn delete_player(hub: &crate::hub::Hub, id: i64) -> Result<Value, crate::user_error::UserError> {
    use crate::user_error::UserError;
    if id == DELETED_ID {
        return Err(UserError::new("invalid", "Ungültige Spieler-ID"));
    }
    let fail = |what: &'static str| move |e: rusqlite::Error| UserError::new("delete_failed", format!("{what}: {e}"));
    // Name vorher holen: steht ggf. in Meldungen anderer über ihn
    let name = hub
        .player_accounts
        .info(id)
        .map(|(n, _, _)| n)
        .or_else(|| hub.prefs.seen().unwrap_or_default().into_iter().find(|p| p.user_id == id).map(|p| p.name))
        .or_else(|| hub.integrity.name_of(id));
    hub.forget_user(id)?;
    let own_account = hub.player_accounts.delete(id).map_err(fail("Konto"))?;
    if let Some(file) = hub.prefs.delete_user(id).map_err(fail("Profil"))? {
        crate::avatars::delete_stored(hub, &file);
    }
    let decks = hub.decks.delete_user(id).map_err(fail("Decks"))?;
    hub.cardbacks.delete_user(id).map_err(fail("Shop"))?;
    hub.boosters.delete_user(id).map_err(fail("Booster"))?;
    hub.integrity.delete_user(id).map_err(fail("Integrität"))?;
    let tickets = hub.tickets.delete_user(id, name.as_deref()).map_err(fail("Meldungen"))?;
    let (games_deleted, games_anonymised, tournaments) = hub.results.forget_player(id).map_err(fail("Spiele"))?;
    Ok(json!({
        "user_id": id,
        "eigenes_konto": own_account,
        "decks": decks,
        "meldungen": tickets,
        "spiele_geloescht": games_deleted,
        "spiele_anonymisiert": games_anonymised,
        "turniere_anonymisiert": tournaments,
    }))
}

pub fn player_data(hub: &crate::hub::Hub, id: i64) -> Value {
    let seen = hub.prefs.seen().unwrap_or_default().into_iter().find(|p| p.user_id == id);
    let account = match hub.player_accounts.info(id) {
        Some((name, created_at, pr0data)) => json!({
            "art": "eigenes Konto (Name + Passwort)",
            "name": name,
            "anzeigename": hub.player_accounts.nick(id),
            "angelegt": created_at,
            "passwort": "nur als Hash gespeichert (Argon2), nicht lesbar",
            "verknuepftes_pr0data_konto": pr0data,
        }),
        None => json!({ "art": "pr0data-Konto", "name": seen.as_ref().map(|s| s.name.clone()).or_else(|| hub.integrity.name_of(id)) }),
    };
    let decks: Vec<Value> = hub
        .decks
        .list(id)
        .unwrap_or_default()
        .into_iter()
        .map(|d| {
            let cards = hub.decks.get(d.id).ok().flatten().map(|s| s.card_ids).unwrap_or_default();
            json!({ "id": d.id, "name": d.name, "karten_ids": cards })
        })
        .collect();
    let games: Vec<Value> = hub
        .results
        .history(id, 100_000)
        .unwrap_or_default()
        .into_iter()
        .map(|g| {
            let won = g.winner_id == id;
            json!({
                "zeit": g.fought_at,
                "modus": g.gamemode,
                "ergebnis": if won { "Sieg" } else { "Niederlage" },
                "punkte": if won { [g.winner_points, g.loser_points] } else { [g.loser_points, g.winner_points] },
                "gegner": if won { g.loser_username } else { g.winner_username },
                "gegen_mensch": g.pvp_flag == 1,
            })
        })
        .collect();
    let catalog = hub.cardbacks.catalog();
    let name_of = |item: &str| catalog.iter().find(|d| d.id == item).map(|d| d.name.clone()).unwrap_or_else(|| item.to_string());
    let mut owned: Vec<String> = hub.cardbacks.owned(id).into_iter().map(|i| name_of(&i)).collect();
    owned.sort();
    let flag = hub.integrity.flags().unwrap_or_default().into_iter().find(|f| f.user_id == id);
    let suspicions: Vec<Value> = hub
        .integrity
        .suspicions(None, 100_000)
        .unwrap_or_default()
        .into_iter()
        .filter(|s| s.user_a == id || s.user_b == id)
        .map(|s| json!({ "zeit": s.created_at, "art": s.kind, "spiel": s.game_id, "status": s.status }))
        .collect();
    let reports: Vec<Value> = hub
        .tickets
        .by_user(id, 100_000)
        .unwrap_or_default()
        .into_iter()
        .map(|t| {
            json!({ "nr": t.id, "zeit": t.created_at, "art": t.category, "text": t.text, "status": t.status, "antwort": t.reply,
                    "screenshots": t.images })
        })
        .collect();
    json!({
        "erstellt": chrono_now(),
        "user_id": id,
        "konto": account,
        "online": seen.map(|s| json!({ "zuerst": s.first_seen, "zuletzt": s.last_seen })),
        "profilbild": crate::avatars::url_of(hub, id),
        "profilbild_gesperrt": hub.prefs.avatar_lock(id).map(|(_, at)| at),
        "einstellungen": hub.prefs.get(id),
        "oberflaeche": hub.prefs.ui(id),
        "decks": decks,
        "spiele": games,
        "shop": {
            "dunkle_materie": hub.cardbacks.coins(id),
            "buchungen": hub.cardbacks.ledger(id, 100_000).unwrap_or_default(),
            "besitz": owned,
            "rueckseite_standard": hub.cardbacks.selected(id).map(|d| d.name),
            "rueckseite_je_deck": hub.cardbacks.deck_backs(id).into_iter().map(|(deck, b)| (deck.to_string(), json!(name_of(&b)))).collect::<serde_json::Map<_, _>>(),
            "hintergrund": hub.cardbacks.background(id).map(|b| name_of(&b.id)),
            "zaehler": hub.cardbacks.stats(id),
            "booster_ungeoeffnet": hub.boosters.inventory(id),
            "booster_gezogen": hub.boosters.pulls(id),
        },
        "meldungen": reports,
        "integritaet": {
            "hinweis": "IP-Adresse und Geräte-ID nur als Hash, gelöscht nach 30 Tagen",
            "spuren": hub.integrity.sightings_of(id).unwrap_or_default().into_iter().map(|(kind, last)| json!({ "art": kind, "zuletzt": last })).collect::<Vec<_>>(),
            "markiert": flag.map(|f| json!({ "seit": f.flagged_at, "grund": f.reason })),
            "verdachtsfaelle": suspicions,
        },
    })
}

/// Jetzt als `YYYY-MM-DD HH:MM:SS` (UTC), wie die Zeitstempel in den Datenbanken
pub fn chrono_now() -> String {
    utc_text(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0))
}

/// Unix-Sekunden → `YYYY-MM-DD HH:MM:SS` (UTC)
fn utc_text(secs: u64) -> String {
    let (days, rest) = (secs / 86_400, secs % 86_400);
    // Tage seit 1970 → Datum (Algorithmus von Howard Hinnant)
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}", rest / 3600, rest % 3600 / 60, rest % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_text_formats_dates() {
        assert_eq!(utc_text(0), "1970-01-01 00:00:00");
        assert_eq!(utc_text(1_792_271_109), "2026-10-17 21:05:09");
        assert_eq!(utc_text(1_709_251_199), "2024-02-29 23:59:59", "Schaltjahr");
    }
}
