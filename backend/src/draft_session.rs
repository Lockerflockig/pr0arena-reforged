//! Draft-Runde: alle Teilnehmer bekommen pro Runde **dasselbe Angebot** gleich starker Karten (eine Stufe)
//! und wählen geheim eine. Nach Ablauf der Zeit wählt der Server eine zufällige Karte. KI-Plätze wählen
//! sofort. Ergebnis: ein Deck je Teilnehmer (PLAN.md Abschnitt 6).
//!
//! Eine Runde = ein Task, wie ein Spiel. Zustand geht über `Hub::send_to` an die Spieler; nach einem
//! Reconnect schickt der Hub `Resend`.

use std::sync::Arc;
use std::time::Duration;

use rand::Rng;
use rand::seq::SliceRandom;
use serde::Serialize;
use serde_json::Value;
use tokio::sync::{mpsc, oneshot};
use tokio::time::Instant;

use crate::draft::RatedCard;
use crate::engine::{CardTemplate, Stat};
use crate::hub::Hub;
use crate::net::protocol::ServerMsg;

/// Karte im Angebot (mit Bewertung und Stufe)
#[derive(Debug, Clone, PartialEq, Serialize, ts_rs::TS)]
pub struct DraftCard {
    pub id: i64,
    pub name: String,
    pub set: Option<String>,
    pub image: String,
    pub stats: Vec<Stat>,
    pub rating: u32,
    pub tier: usize,
}

impl DraftCard {
    fn from_rated(c: &RatedCard) -> Self {
        // Reihenfolge wie auf den Karten
        const ORDER: [&str; 6] = ["REP", "DIP", "AGG", "END", "TAC", "ACT"];
        let mut stats: Vec<Stat> = c.stats.iter().map(|(name, value)| Stat { name: name.clone(), value: *value }).collect();
        stats.sort_by_key(|s| ORDER.iter().position(|o| *o == s.name).unwrap_or(ORDER.len()));
        Self { id: c.id, name: c.name.clone(), set: c.set.clone(), image: c.image.clone(), stats, rating: c.rating, tier: c.tier }
    }

    pub fn template(&self) -> CardTemplate {
        CardTemplate {
            base_card_id: self.id as u32,
            name: self.name.clone(),
            image_url: self.image.clone(),
            stats: self.stats.clone(),
            set: self.set.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, ts_rs::TS)]
pub struct DraftPlayerInfo {
    pub name: String,
    pub avatar: String,
    pub bot: bool,
    /// hat in dieser Runde gewählt
    pub done: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, ts_rs::TS)]
pub struct DraftPicks {
    pub name: String,
    pub picks: Vec<DraftCard>,
}

/// Sicht eines Spielers auf die Draft-Runde
#[derive(Debug, Clone, PartialEq, Serialize, ts_rs::TS)]
pub struct DraftState {
    pub id: String,
    /// z.B. „Draft gegen KI“ oder Turniername
    pub title: String,
    /// 1-basiert
    pub round: usize,
    pub rounds: usize,
    pub offer: Vec<DraftCard>,
    /// eigene Wahl in dieser Runde (Index ins Angebot)
    pub chosen: Option<usize>,
    pub remaining_ms: u64,
    pub total_ms: u64,
    /// bisher gewählte Karten
    pub picks: Vec<DraftCard>,
    pub players: Vec<DraftPlayerInfo>,
    /// Picks der anderen – nur, wenn im Dev-Panel eingeschaltet
    pub opponents: Vec<DraftPicks>,
    pub finished: bool,
}

/// Einstellungen der Draft-Runde (`[draft]`)
#[derive(Debug, Clone, PartialEq)]
pub struct SessionSettings {
    pub deck_size: usize,
    pub offer_size: usize,
    pub pick_time: Duration,
    /// Runden je Stufe (Index 0 = Stufe 1)
    pub pattern: Vec<usize>,
    pub show_opponent_picks: bool,
    /// Karte darf in mehreren Runden angeboten werden
    pub allow_repeats: bool,
}

/// Runden je Stufe: symmetrisch, die äußeren Stufen (stärkste und schwächste) am seltensten.
/// 8 Karten, 5 Stufen → 1, 2, 2, 2, 1
pub fn auto_pattern(deck_size: usize, tiers: usize) -> Vec<usize> {
    let tiers = tiers.max(1);
    let mut p = vec![deck_size / tiers; tiers];
    let mut rest = deck_size % tiers;
    // Rest von der Mitte nach außen verteilen, paarweise symmetrisch
    let mid = (tiers - 1) as f64 / 2.0;
    let mut order: Vec<usize> = (0..tiers).collect();
    order.sort_by(|a, b| ((*a as f64 - mid).abs()).total_cmp(&(*b as f64 - mid).abs()).then(a.cmp(b)));
    for i in order {
        if rest == 0 {
            break;
        }
        p[i] += 1;
        rest -= 1;
    }
    p
}

impl SessionSettings {
    pub fn from_settings(draft: &Value) -> Result<Self, String> {
        let num = |k: &str, def: u64, min: u64, max: u64| draft[k].as_u64().unwrap_or(def).clamp(min, max) as usize;
        let tiers = crate::draft::RatingSettings::from_settings(draft).tiers;
        let deck_size = num("deck_size", 8, 1, 40);
        let text = draft["tier_pattern"].as_str().unwrap_or("").trim();
        let pattern = if text.is_empty() { auto_pattern(deck_size, tiers) } else { parse_pattern(text, deck_size, tiers)? };
        Ok(Self {
            deck_size,
            offer_size: num("offer_size", 3, 1, 6),
            pick_time: Duration::from_secs(num("pick_seconds", 20, 5, 300) as u64),
            pattern,
            show_opponent_picks: draft["show_opponent_picks"].as_bool().unwrap_or(false),
            allow_repeats: draft["allow_repeats"].as_bool().unwrap_or(false),
        })
    }
}

/// „1,2,2,2,1“: Runden je Stufe; Summe = Deckgröße, Anzahl = Stufen
pub fn parse_pattern(text: &str, deck_size: usize, tiers: usize) -> Result<Vec<usize>, String> {
    let p: Vec<usize> = text
        .split(',')
        .map(|x| x.trim().parse::<usize>().map_err(|_| format!("Stufen-Muster „{text}“: nur Zahlen mit Komma, z.B. 1,2,2,2,1")))
        .collect::<Result<_, _>>()?;
    if p.len() != tiers {
        return Err(format!("Stufen-Muster: {} Zahlen für {tiers} Stufen", p.len()));
    }
    if p.iter().sum::<usize>() != deck_size {
        return Err(format!("Stufen-Muster: Summe {} ≠ Deckgröße {deck_size}", p.iter().sum::<usize>()));
    }
    Ok(p)
}

/// Angebote aller Runden. Stufen in zufälliger Reihenfolge nach Muster; je Runde `offer_size` Karten einer
/// Stufe. Reicht eine Stufe nicht, kommen Karten der Nachbarstufen dazu (dann ggf. auch Wiederholungen).
pub fn make_offers(rated: &[RatedCard], s: &SessionSettings, rng: &mut impl Rng) -> Result<Vec<Vec<DraftCard>>, String> {
    if rated.len() < s.offer_size {
        return Err(format!("Zu wenige Karten im Pool ({}) für Angebote mit {} Karten", rated.len(), s.offer_size));
    }
    let mut rounds: Vec<usize> = s.pattern.iter().enumerate().flat_map(|(t, n)| std::iter::repeat_n(t + 1, *n)).collect();
    rounds.shuffle(rng);
    let mut offered = std::collections::HashSet::new();
    let mut offers = Vec::new();
    for tier in rounds {
        // nächstgelegene Stufen zuerst, bis genug Karten da sind
        let mut by_distance: Vec<&RatedCard> = rated.iter().collect();
        by_distance.sort_by_key(|c| c.tier.abs_diff(tier));
        let fresh: Vec<&RatedCard> = by_distance.iter().copied().filter(|c| s.allow_repeats || !offered.contains(&c.id)).collect();
        let source = if fresh.len() >= s.offer_size { fresh } else { by_distance };
        let nearest = source[s.offer_size - 1].tier.abs_diff(tier);
        let mut candidates: Vec<&RatedCard> = source.into_iter().filter(|c| c.tier.abs_diff(tier) <= nearest).collect();
        candidates.shuffle(rng);
        let mut offer: Vec<&RatedCard> = candidates.into_iter().take(s.offer_size).collect();
        offer.sort_by_key(|c| std::cmp::Reverse(c.rating));
        offered.extend(offer.iter().map(|c| c.id));
        offers.push(offer.into_iter().map(DraftCard::from_rated).collect());
    }
    Ok(offers)
}

#[derive(Debug, Clone)]
pub enum DraftSeat {
    Human { user_id: i64, name: String, avatar: String },
    Bot { name: String },
}

impl DraftSeat {
    fn user_id(&self) -> Option<i64> {
        match self {
            DraftSeat::Human { user_id, .. } => Some(*user_id),
            DraftSeat::Bot { .. } => None,
        }
    }
}

#[derive(Debug)]
pub enum DraftCmd {
    Pick {
        user_id: i64,
        index: usize,
    },
    /// Zustand erneut schicken (Reconnect)
    Resend {
        user_id: i64,
    },
    /// Spieler verlässt die Runde
    Leave {
        user_id: i64,
    },
    /// von außen abbrechen (Herunterfahren)
    Abort,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DraftEnd {
    /// Decks in Reihenfolge der Plätze
    Done(Vec<Vec<DraftCard>>),
    Left(i64),
    Aborted,
}

pub struct Session {
    id: String,
    title: String,
    seats: Vec<DraftSeat>,
    offers: Vec<Vec<DraftCard>>,
    round: usize,
    picks: Vec<Vec<DraftCard>>,
    chosen: Vec<Option<usize>>,
    deadline: Instant,
    s: SessionSettings,
    hub: Option<Arc<Hub>>,
    /// `true`: wer geht, beendet die Runde (1 gegen 1). `false` (Turnier): für ihn wählt ab dann der Server.
    leave_ends: bool,
}

impl Session {
    pub fn new(id: String, title: String, seats: Vec<DraftSeat>, offers: Vec<Vec<DraftCard>>, s: SessionSettings) -> Self {
        let n = seats.len();
        Self {
            id,
            title,
            seats,
            offers,
            round: 0,
            picks: vec![Vec::new(); n],
            chosen: vec![None; n],
            deadline: Instant::now(),
            s,
            hub: None,
            leave_ends: true,
        }
    }

    /// Turnier: Verlassen beendet die Runde nicht
    pub fn keep_running_on_leave(mut self) -> Self {
        self.leave_ends = false;
        self
    }

    /// Startet den Task; `done` bekommt das Ergebnis
    pub fn spawn(mut self, hub: Arc<Hub>) -> (mpsc::UnboundedSender<DraftCmd>, oneshot::Receiver<DraftEnd>) {
        self.hub = Some(hub);
        let (tx, rx) = mpsc::unbounded_channel();
        let (done_tx, done_rx) = oneshot::channel();
        tokio::spawn(async move {
            let end = self.run(rx).await;
            let _ = done_tx.send(end);
        });
        (tx, done_rx)
    }

    async fn run(mut self, mut rx: mpsc::UnboundedReceiver<DraftCmd>) -> DraftEnd {
        tracing::info!("Draft {} ({}) gestartet: {} Plätze, {} Runden", self.id, self.title, self.seats.len(), self.offers.len());
        self.start_round();
        if self.settle() {
            return DraftEnd::Done(self.picks);
        }
        loop {
            tokio::select! {
                cmd = rx.recv() => match cmd {
                    Some(DraftCmd::Pick { user_id, index }) => {
                        if self.pick(user_id, index) && self.settle() {
                            return DraftEnd::Done(self.picks);
                        }
                    }
                    Some(DraftCmd::Resend { user_id }) => self.send_to(user_id),
                    Some(DraftCmd::Leave { user_id }) if self.leave_ends => return DraftEnd::Left(user_id),
                    Some(DraftCmd::Leave { user_id }) => {
                        if let Some(i) = self.seats.iter().position(|s| s.user_id() == Some(user_id)) {
                            let name = match &self.seats[i] {
                                DraftSeat::Human { name, .. } | DraftSeat::Bot { name } => name.clone(),
                            };
                            self.seats[i] = DraftSeat::Bot { name };
                            if let Some(hub) = &self.hub {
                                hub.draft_left(user_id, &self.id);
                            }
                            if self.chosen[i].is_none() {
                                self.chosen[i] = Some(self.random_index());
                            }
                            if self.settle() {
                                return DraftEnd::Done(self.picks);
                            }
                            self.broadcast();
                        }
                    }
                    Some(DraftCmd::Abort) | None => return DraftEnd::Aborted,
                },
                _ = tokio::time::sleep_until(self.deadline) => {
                    // Zeit um: zufällige Karte für alle, die nicht gewählt haben
                    for i in 0..self.chosen.len() {
                        if self.chosen[i].is_none() {
                            self.chosen[i] = Some(self.random_index());
                        }
                    }
                    if self.advance() || self.settle() {
                        return DraftEnd::Done(self.picks);
                    }
                }
            }
        }
    }

    fn start_round(&mut self) {
        self.chosen = vec![None; self.seats.len()];
        self.deadline = Instant::now() + self.s.pick_time;
        // KI wählt sofort: meist die beste, manchmal die zweitbeste (nicht ganz vorhersehbar)
        for (i, seat) in self.seats.iter().enumerate() {
            if matches!(seat, DraftSeat::Bot { .. }) {
                let n = self.offers[self.round].len();
                let pick = if n > 1 && rand::thread_rng().gen_bool(0.2) { 1 } else { 0 };
                self.chosen[i] = Some(pick);
            }
        }
        self.broadcast();
    }

    /// Zufällige Karte des aktuellen Angebots (Zeit abgelaufen, Spieler weg)
    fn random_index(&self) -> usize {
        rand::thread_rng().gen_range(0..self.offers[self.round].len().max(1))
    }

    /// Runden abschließen, solange alle gewählt haben (nur KI-Plätze: sofort bis zum Ende); `true` = fertig
    fn settle(&mut self) -> bool {
        while self.all_chosen() {
            if self.advance() {
                return true;
            }
        }
        false
    }

    fn all_chosen(&self) -> bool {
        self.chosen.iter().all(Option::is_some)
    }

    /// `true` = gültige Wahl
    fn pick(&mut self, user_id: i64, index: usize) -> bool {
        let Some(i) = self.seats.iter().position(|s| s.user_id() == Some(user_id)) else { return false };
        if self.chosen[i].is_some() || index >= self.offers[self.round].len() {
            return false;
        }
        self.chosen[i] = Some(index);
        self.broadcast();
        true
    }

    /// Runde abschließen; `true` = Draft fertig
    fn advance(&mut self) -> bool {
        for (i, c) in self.chosen.iter().enumerate() {
            let card = self.offers[self.round][c.unwrap_or(0)].clone();
            self.picks[i].push(card);
        }
        self.round += 1;
        if self.round >= self.offers.len() {
            self.round = self.offers.len() - 1;
            self.broadcast_finished();
            tracing::info!("Draft {} fertig", self.id);
            return true;
        }
        self.start_round();
        false
    }

    fn state(&self, i: usize, finished: bool) -> DraftState {
        let now = Instant::now();
        DraftState {
            id: self.id.clone(),
            title: self.title.clone(),
            round: self.round + 1,
            rounds: self.offers.len(),
            offer: if finished { Vec::new() } else { self.offers[self.round].clone() },
            chosen: if finished { None } else { self.chosen[i] },
            remaining_ms: self.deadline.saturating_duration_since(now).as_millis() as u64,
            total_ms: self.s.pick_time.as_millis() as u64,
            picks: self.picks[i].clone(),
            players: self
                .seats
                .iter()
                .zip(&self.chosen)
                .map(|(s, c)| match s {
                    DraftSeat::Human { name, avatar, .. } => {
                        DraftPlayerInfo { name: name.clone(), avatar: avatar.clone(), bot: false, done: c.is_some() }
                    }
                    DraftSeat::Bot { name } => DraftPlayerInfo { name: name.clone(), avatar: String::new(), bot: true, done: c.is_some() },
                })
                .collect(),
            opponents: if self.s.show_opponent_picks {
                self.seats
                    .iter()
                    .enumerate()
                    .filter(|(j, _)| *j != i)
                    .map(|(j, s)| DraftPicks {
                        name: match s {
                            DraftSeat::Human { name, .. } => name.clone(),
                            DraftSeat::Bot { name } => name.clone(),
                        },
                        picks: self.picks[j].clone(),
                    })
                    .collect()
            } else {
                Vec::new()
            },
            finished,
        }
    }

    fn send(&self, i: usize, finished: bool) {
        let (Some(hub), Some(user_id)) = (&self.hub, self.seats[i].user_id()) else { return };
        hub.send_to(user_id, ServerMsg::Draft { draft: Box::new(self.state(i, finished)) });
    }

    fn send_to(&self, user_id: i64) {
        if let Some(i) = self.seats.iter().position(|s| s.user_id() == Some(user_id)) {
            self.send(i, false);
        }
    }

    fn broadcast(&self) {
        for i in 0..self.seats.len() {
            self.send(i, false);
        }
    }

    fn broadcast_finished(&self) {
        for i in 0..self.seats.len() {
            self.send(i, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    fn rated(n: usize, tiers: usize) -> Vec<RatedCard> {
        (0..n)
            .map(|i| RatedCard {
                id: i as i64,
                name: format!("K{i}"),
                set: None,
                image: String::new(),
                stats: [("REP".to_string(), 50)].into(),
                auto: (100 - i) as u32,
                rating: (100 - i) as u32,
                overridden: false,
                tier: i * tiers / n + 1,
            })
            .collect()
    }

    fn settings() -> SessionSettings {
        SessionSettings {
            deck_size: 8,
            offer_size: 3,
            pick_time: Duration::from_secs(20),
            pattern: auto_pattern(8, 5),
            show_opponent_picks: false,
            allow_repeats: false,
        }
    }

    #[test]
    fn auto_pattern_is_symmetric_with_rare_extremes() {
        assert_eq!(auto_pattern(8, 5), [1, 2, 2, 2, 1]);
        assert_eq!(auto_pattern(10, 5), [2, 2, 2, 2, 2]);
        assert_eq!(auto_pattern(6, 5), [1, 1, 2, 1, 1]);
        assert_eq!(auto_pattern(4, 3), [1, 2, 1]);
        assert_eq!(auto_pattern(8, 1), [8]);
    }

    #[test]
    fn pattern_text_must_match_deck_and_tiers() {
        assert_eq!(parse_pattern("1, 2,2,2,1", 8, 5).unwrap(), [1, 2, 2, 2, 1]);
        assert!(parse_pattern("1,2,2,2", 8, 5).is_err());
        assert!(parse_pattern("2,2,2,2,2", 8, 5).is_err());
        assert!(parse_pattern("a,b", 8, 2).is_err());
        let s = SessionSettings::from_settings(&serde_json::json!({ "tier_pattern": "8,0,0,0,0" })).unwrap();
        assert_eq!(s.pattern, [8, 0, 0, 0, 0]);
        assert!(SessionSettings::from_settings(&serde_json::json!({ "tier_pattern": "9" })).is_err());
    }

    #[test]
    fn offers_follow_pattern_with_equal_tiers_and_no_repeats() {
        let pool = rated(100, 5);
        let s = settings();
        let offers = make_offers(&pool, &s, &mut StdRng::seed_from_u64(1)).unwrap();
        assert_eq!(offers.len(), 8);
        let mut per_tier = [0; 5];
        for o in &offers {
            assert_eq!(o.len(), 3);
            assert!(o.iter().all(|c| c.tier == o[0].tier), "ein Angebot = eine Stufe");
            assert!(o.windows(2).all(|w| w[0].rating >= w[1].rating), "beste zuerst");
            per_tier[o[0].tier - 1] += 1;
        }
        assert_eq!(per_tier, [1, 2, 2, 2, 1]);
        let ids: std::collections::HashSet<i64> = offers.iter().flatten().map(|c| c.id).collect();
        assert_eq!(ids.len(), 24, "keine Karte doppelt angeboten");
    }

    #[test]
    fn small_tiers_borrow_from_neighbours() {
        // 10 Karten, 5 Stufen → 2 je Stufe; Angebote mit 3 brauchen Nachbarn
        let offers = make_offers(&rated(10, 5), &settings(), &mut StdRng::seed_from_u64(2)).unwrap();
        assert!(offers.iter().all(|o| o.len() == 3));
        assert!(make_offers(&rated(2, 1), &settings(), &mut StdRng::seed_from_u64(3)).is_err());
    }

    #[tokio::test(start_paused = true)]
    async fn bots_pick_and_timeout_picks_random() {
        let pool = rated(40, 5);
        let mut s = settings();
        s.deck_size = 2;
        s.pattern = vec![0, 1, 0, 1, 0];
        let offers = make_offers(&pool, &s, &mut StdRng::seed_from_u64(4)).unwrap();
        let session = Session::new(
            "t".into(),
            "Test".into(),
            vec![DraftSeat::Human { user_id: 1, name: "A".into(), avatar: String::new() }, DraftSeat::Bot { name: "B".into() }],
            offers.clone(),
            s,
        );
        let (tx, rx) = mpsc::unbounded_channel();
        let task = tokio::spawn(session.run(rx));
        // Runde 1: Mensch wählt Karte 2; Runde 2: Zeit läuft ab → zufällige aus dem Angebot
        tx.send(DraftCmd::Pick { user_id: 1, index: 2 }).unwrap();
        tokio::time::sleep(Duration::from_secs(1)).await;
        tx.send(DraftCmd::Pick { user_id: 1, index: 9 }).unwrap(); // ungültig, ignoriert
        tokio::time::sleep(Duration::from_secs(25)).await;
        let DraftEnd::Done(decks) = task.await.unwrap() else { panic!("Draft muss fertig werden") };
        assert_eq!(decks[0][0], offers[0][2]);
        assert!(offers[1].contains(&decks[0][1]), "Zufallskarte aus dem Angebot");
        assert_eq!(decks[1].len(), 2, "KI hat gewählt");
    }

    #[tokio::test]
    async fn only_bots_finish_immediately() {
        let offers = make_offers(&rated(40, 5), &settings(), &mut StdRng::seed_from_u64(6)).unwrap();
        let session = Session::new(
            "t".into(),
            "Test".into(),
            vec![DraftSeat::Bot { name: "A".into() }, DraftSeat::Bot { name: "B".into() }],
            offers,
            settings(),
        );
        let (_tx, rx) = mpsc::unbounded_channel();
        let end = tokio::time::timeout(Duration::from_secs(1), session.run(rx)).await.expect("ohne Wartezeit");
        let DraftEnd::Done(decks) = end else { panic!("fertig") };
        assert!(decks.iter().all(|d| d.len() == 8));
    }

    #[tokio::test]
    async fn leaving_ends_the_draft() {
        let offers = make_offers(&rated(40, 5), &settings(), &mut StdRng::seed_from_u64(5)).unwrap();
        let session = Session::new(
            "t".into(),
            "Test".into(),
            vec![
                DraftSeat::Human { user_id: 1, name: "A".into(), avatar: String::new() },
                DraftSeat::Human { user_id: 2, name: "B".into(), avatar: String::new() },
            ],
            offers,
            settings(),
        );
        let (tx, rx) = mpsc::unbounded_channel();
        let task = tokio::spawn(session.run(rx));
        tx.send(DraftCmd::Leave { user_id: 2 }).unwrap();
        assert_eq!(task.await.unwrap(), DraftEnd::Left(2));
    }
}
