//! Draft: Kartenbewertung und Stufen (PLAN.md Abschnitt 6).
//!
//! Bewertung 0–100 je Basiskarte, aus dem aktiven Pool berechnet: je Eigenschaft der Anteil der anderen
//! Karten, die sie schlägt (Gleichstand halb). Angriff = Mittel der besten Eigenschaften (man wählt selbst),
//! Verteidigung = Mittel aller (man muss überall halten). Seltene Höchstwerte zählen so von selbst mehr.
//! Der Pool wird nach Bewertung in gleich große Stufen geteilt (1 = stärkste). Bewertungen lassen sich
//! je Karte im Dev-Panel überschreiben (`DATA_DIR/draft_ratings.json`).
//!
//! Optik: Angebotene Karten kommen in zufälliger Seltenheit (Version mit Bild), mit den Chancen der Booster-Packs.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::RwLock;

use rand::Rng;
use rand::seq::SliceRandom;
use serde::Serialize;
use serde_json::Value;

use crate::hub::Hub;

/// Einstellungen der Bewertung (`[draft]` in den Einstellungen)
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct RatingSettings {
    /// Anzahl Stufen
    pub tiers: usize,
    /// Anteil Angriff in Prozent (Rest = Verteidigung)
    pub attack_weight: u32,
    /// So viele beste Eigenschaften zählen für den Angriff
    pub attack_stats: usize,
}

impl Default for RatingSettings {
    fn default() -> Self {
        Self { tiers: 5, attack_weight: 60, attack_stats: 2 }
    }
}

impl RatingSettings {
    /// Aus `[draft]` der wirksamen Einstellungen; fehlende oder unsinnige Werte → Standard bzw. Grenze
    pub fn from_settings(draft: &Value) -> Self {
        let d = Self::default();
        let num = |k: &str, def: u64, min: u64, max: u64| draft[k].as_u64().unwrap_or(def).clamp(min, max);
        Self {
            tiers: num("tiers", d.tiers as u64, 1, 10) as usize,
            attack_weight: num("attack_weight", d.attack_weight.into(), 0, 100) as u32,
            attack_stats: num("attack_stats", d.attack_stats as u64, 1, 6) as usize,
        }
    }
}

/// Karte im Pool (Werte schon mit eigenen Werten aus dem Dev-Panel)
#[derive(Debug, Clone, PartialEq)]
pub struct PoolCard {
    pub id: i64,
    pub name: String,
    pub set: Option<String>,
    pub image_url: String,
    pub stats: Vec<(String, u32)>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RatedCard {
    pub id: i64,
    pub name: String,
    pub set: Option<String>,
    pub image: String,
    pub stats: BTreeMap<String, u32>,
    /// berechnet
    pub auto: u32,
    /// gilt (überschrieben oder berechnet)
    pub rating: u32,
    pub overridden: bool,
    /// 1 = stärkste Stufe
    pub tier: usize,
    /// Version (Seltenheit), deren Bild gilt; `None` = Bild der Basiskarte
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

/// Bewertet den Pool und teilt ihn in Stufen; Ergebnis nach Bewertung absteigend (bei Gleichstand nach Name)
pub fn rate(pool: &[PoolCard], s: RatingSettings, overrides: &BTreeMap<i64, u32>) -> Vec<RatedCard> {
    let names: Vec<&str> = {
        let mut n: Vec<&str> = pool.iter().flat_map(|c| c.stats.iter().map(|(k, _)| k.as_str())).collect();
        n.sort_unstable();
        n.dedup();
        n
    };
    let value = |c: &PoolCard, stat: &str| c.stats.iter().find(|(k, _)| k == stat).map_or(0, |(_, v)| *v);
    let others = pool.len().saturating_sub(1).max(1) as f64;
    let mut rated: Vec<RatedCard> = pool
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let mut shares: Vec<f64> = names
                .iter()
                .map(|stat| {
                    let v = value(c, stat);
                    let beaten: f64 = pool
                        .iter()
                        .enumerate()
                        .filter(|(j, _)| *j != i)
                        .map(|(_, o)| match value(o, stat).cmp(&v) {
                            std::cmp::Ordering::Less => 1.0,
                            std::cmp::Ordering::Equal => 0.5,
                            std::cmp::Ordering::Greater => 0.0,
                        })
                        .sum();
                    beaten / others
                })
                .collect();
            shares.sort_by(|a, b| b.total_cmp(a));
            let mean = |xs: &[f64]| if xs.is_empty() { 0.0 } else { xs.iter().sum::<f64>() / xs.len() as f64 };
            let attack = mean(&shares[..s.attack_stats.min(shares.len())]);
            let defense = mean(&shares);
            let w = f64::from(s.attack_weight) / 100.0;
            let auto = (100.0 * (w * attack + (1.0 - w) * defense)).round() as u32;
            let own = overrides.get(&c.id).copied();
            RatedCard {
                id: c.id,
                name: c.name.clone(),
                set: c.set.clone(),
                image: c.image_url.clone(),
                stats: c.stats.iter().cloned().collect(),
                auto,
                rating: own.unwrap_or(auto),
                overridden: own.is_some(),
                tier: 0,
                version: None,
            }
        })
        .collect();
    rated.sort_by(|a, b| b.rating.cmp(&a.rating).then_with(|| a.name.cmp(&b.name)).then_with(|| a.id.cmp(&b.id)));
    let n = rated.len();
    let tiers = s.tiers.max(1);
    for (i, c) in rated.iter_mut().enumerate() {
        c.tier = i * tiers / n.max(1) + 1;
    }
    rated
}

/// Aktiver Pool: alle Karten des Katalogs (Karten-Repo, sonst die gelernten Karten) mit eigenen Werten,
/// ohne ausgeschaltete Sets und ohne Karten ganz ohne Werte
pub fn pool(hub: &Hub) -> Vec<PoolCard> {
    // ausgeschaltete Karten (Dev-Panel) kommen nicht ins Angebot
    let off = hub.cards.disabled();
    let settings = hub.settings.get();
    let cards: Vec<PoolCard> = match hub.card_repo.get() {
        Some(repo) => {
            // eine Karte je Basis-ID, Bild der ersten Version (Reihenfolge wie im Katalog)
            let mut seen = std::collections::BTreeSet::new();
            repo.all()
                .into_iter()
                .filter(|c| seen.insert(c.base_card_id))
                .map(|c| PoolCard {
                    id: c.base_card_id,
                    name: c.name,
                    set: c.set,
                    image_url: c.image_url,
                    stats: c.stats.into_iter().map(|s| (s.name, s.value)).collect(),
                })
                .collect()
        }
        None => hub.cards.pool(),
    };
    cards
        .into_iter()
        .filter(|c| !c.stats.is_empty() && settings.set_enabled(c.set.as_deref()) && !off.contains(&c.id))
        .map(|mut c| {
            hub.cards.apply_pairs(c.id, &mut c.stats);
            c
        })
        .collect()
}

/// Versionen mit Bild je Basiskarte (Karten-Repo); ohne Repo leer
pub fn versions(hub: &Hub) -> HashMap<i64, Vec<(&'static str, String)>> {
    let mut map: HashMap<i64, Vec<(&'static str, String)>> = HashMap::new();
    if let Some(repo) = hub.card_repo.get() {
        for c in repo.with_images() {
            if let Some(v) = crate::boosters::version_of(&c) {
                map.entry(c.base_card_id).or_default().push((v, c.image_url));
            }
        }
    }
    map
}

/// Jede Karte bekommt eine zufällige Seltenheit (`weights` = Chancen der Booster-Packs). Nur Bild und Anzeige –
/// Werte und Bewertung bleiben. Ohne passende Version (oder ohne Gewicht) bleibt das Bild der Basiskarte.
pub fn dress(
    rated: &mut [RatedCard],
    versions: &HashMap<i64, Vec<(&'static str, String)>>,
    weights: &BTreeMap<String, u32>,
    rng: &mut impl Rng,
) {
    for c in rated {
        let Some(options) = versions.get(&c.id) else { continue };
        let weight = |(v, _): &(&'static str, String)| weights.get(*v).copied().unwrap_or(0);
        if let Ok((version, image)) = options.choose_weighted(rng, weight) {
            c.version = Some(version.to_string());
            c.image = image.clone();
        }
    }
}

/// Eigene Bewertungen aus dem Dev-Panel
pub struct DraftRatings {
    path: Option<PathBuf>,
    overrides: RwLock<BTreeMap<i64, u32>>,
}

impl DraftRatings {
    pub fn open(path: Option<PathBuf>) -> Self {
        let overrides = path
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str(&t).map_err(|e| tracing::error!("draft_ratings.json ungültig ({e}) – ignoriert")).ok())
            .unwrap_or_default();
        Self { path, overrides: RwLock::new(overrides) }
    }

    pub fn overrides(&self) -> BTreeMap<i64, u32> {
        self.overrides.read().expect("draft lock").clone()
    }

    /// Bewertung setzen (`None` = wieder berechnen); gibt die vorige eigene Bewertung zurück
    pub fn set(&self, id: i64, rating: Option<u32>) -> Result<Option<u32>, String> {
        if rating.is_some_and(|r| r > 100) {
            return Err("Bewertung: 0 bis 100".into());
        }
        let mut o = self.overrides.write().expect("draft lock");
        let before = match rating {
            Some(r) => o.insert(id, r),
            None => o.remove(&id),
        };
        if let Some(p) = &self.path {
            let tmp = p.with_extension("tmp");
            let result =
                std::fs::write(&tmp, serde_json::to_string(&*o).expect("JSON serialisierbar")).and_then(|_| std::fs::rename(&tmp, p));
            if let Err(e) = result {
                tracing::error!("{} nicht schreibbar ({e})", p.display());
            }
        }
        Ok(before)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(id: i64, values: [u32; 6]) -> PoolCard {
        let names = ["REP", "DIP", "AGG", "END", "TAC", "ACT"];
        PoolCard {
            id,
            name: format!("K{id}"),
            set: None,
            image_url: String::new(),
            stats: names.iter().zip(values).map(|(n, v)| (n.to_string(), v)).collect(),
        }
    }

    #[test]
    fn dress_picks_a_version_by_weight_and_keeps_stats() {
        use rand::SeedableRng;
        let mut rated = rate(&[card(1, [50; 6]), card(2, [60; 6])], RatingSettings::default(), &BTreeMap::new());
        let before: Vec<(u32, BTreeMap<String, u32>)> = rated.iter().map(|c| (c.rating, c.stats.clone())).collect();
        let versions = HashMap::from([(1, vec![("common", "c.png".to_string()), ("common_holo", "h.gif".to_string())])]);
        let weights = BTreeMap::from([("common".to_string(), 0), ("common_holo".to_string(), 5)]);
        dress(&mut rated, &versions, &weights, &mut rand::rngs::StdRng::seed_from_u64(1));
        let one = rated.iter().find(|c| c.id == 1).unwrap();
        assert_eq!((one.version.as_deref(), one.image.as_str()), (Some("common_holo"), "h.gif"), "nur mit Gewicht");
        let two = rated.iter().find(|c| c.id == 2).unwrap();
        assert_eq!(two.version, None, "ohne Versionen bleibt die Basiskarte");
        let after: Vec<(u32, BTreeMap<String, u32>)> = rated.iter().map(|c| (c.rating, c.stats.clone())).collect();
        assert_eq!(before, after, "nur Optik");
        // keine Version mit Gewicht → unverändert
        let mut plain = rate(&[card(1, [50; 6])], RatingSettings::default(), &BTreeMap::new());
        dress(&mut plain, &versions, &BTreeMap::new(), &mut rand::rngs::StdRng::seed_from_u64(2));
        assert_eq!(plain[0].version, None);
    }

    #[test]
    fn rare_top_values_count_more() {
        // K1 und K2 haben je eine 99: in DIP hat die sonst keiner, in ACT haben sie viele
        let mut pool = vec![card(1, [50, 99, 50, 50, 50, 50]), card(2, [50, 50, 50, 50, 50, 99])];
        for id in 3..8 {
            pool.push(card(id, [50, 50, 50, 50, 50, 99]));
        }
        let rated = rate(&pool, RatingSettings::default(), &BTreeMap::new());
        let of = |id| rated.iter().find(|c| c.id == id).unwrap().rating;
        assert!(of(1) > of(2), "seltene 99 zählt mehr: {} vs {}", of(1), of(2));
    }

    #[test]
    fn strong_cards_rate_high_and_tiers_are_equal_sized() {
        let pool: Vec<PoolCard> = (0..10).map(|i| card(i, [i as u32 * 10; 6])).collect();
        let rated = rate(&pool, RatingSettings::default(), &BTreeMap::new());
        assert_eq!(rated[0].id, 9);
        assert_eq!(rated[0].rating, 100, "schlägt alle in allem");
        assert_eq!(rated[9].rating, 0);
        let per_tier: Vec<usize> = (1..=5).map(|t| rated.iter().filter(|c| c.tier == t).count()).collect();
        assert_eq!(per_tier, [2, 2, 2, 2, 2]);
    }

    #[test]
    fn attack_weight_moves_specialists() {
        // Spezialist: eine Eigenschaft top, sonst schwach; Allrounder: überall Mitte
        let mut pool = vec![card(1, [99, 10, 10, 10, 10, 10]), card(2, [60; 6])];
        for id in 3..8 {
            pool.push(card(id, [40; 6]));
        }
        let of = |weight, id| {
            let s = RatingSettings { attack_weight: weight, attack_stats: 1, ..Default::default() };
            rate(&pool, s, &BTreeMap::new()).into_iter().find(|c| c.id == id).unwrap().rating
        };
        assert!(of(100, 1) > of(0, 1), "mehr Angriff → Spezialist steigt");
        assert!(of(0, 2) > of(0, 1), "nur Verteidigung → Allrounder vorn");
    }

    #[test]
    fn overrides_win_and_persist() {
        let pool: Vec<PoolCard> = (0..4).map(|i| card(i, [i as u32 * 10; 6])).collect();
        let path = std::env::temp_dir().join(format!("pr0arena-draft-{}-{}.json", std::process::id(), rand::random::<u32>()));
        let r = DraftRatings::open(Some(path.clone()));
        assert!(r.set(0, Some(101)).is_err());
        r.set(0, Some(99)).unwrap();
        let reopened = DraftRatings::open(Some(path.clone()));
        let rated = rate(&pool, RatingSettings::default(), &reopened.overrides());
        assert_eq!(rated[0].id, 3, "100 bleibt vor der überschriebenen 99");
        let c = &rated[1];
        assert_eq!((c.id, c.rating, c.overridden, c.auto, c.tier), (0, 99, true, 0, 2));
        assert_eq!(reopened.set(0, None).unwrap(), Some(99));
        assert!(rate(&pool, RatingSettings::default(), &reopened.overrides()).iter().all(|c| !c.overridden));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn settings_are_clamped() {
        let s = RatingSettings::from_settings(&serde_json::json!({ "tiers": 50, "attack_weight": 70 }));
        assert_eq!(s, RatingSettings { tiers: 10, attack_weight: 70, attack_stats: 2 });
        assert_eq!(RatingSettings::from_settings(&Value::Null), RatingSettings::default());
    }

    #[test]
    fn real_pool_matches_plan() {
        // mitgelieferte Kartenliste: Spitze und Ende wie im Probelauf (PLAN.md 6.2)
        let defs: Vec<Value> = serde_json::from_str(include_str!("cards.default.json")).unwrap();
        let pool: Vec<PoolCard> = defs
            .iter()
            .enumerate()
            .map(|(i, d)| PoolCard {
                id: i as i64,
                name: d["name"].as_str().unwrap().into(),
                set: d["set"].as_str().map(Into::into),
                image_url: String::new(),
                stats: d["stats"].as_object().unwrap().iter().map(|(k, v)| (k.to_uppercase(), v.as_u64().unwrap() as u32)).collect(),
            })
            .filter(|c| c.stats.iter().any(|(_, v)| *v > 0))
            .collect();
        let rated = rate(&pool, RatingSettings::default(), &BTreeMap::new());
        let top: Vec<&str> = rated.iter().take(2).map(|c| c.name.as_str()).collect();
        assert!(top.contains(&"DMANROLF") && top.contains(&"Cornag & Rolf"), "{top:?}");
        assert_eq!(rated.last().unwrap().name, "Kreischfluch");
    }
}
