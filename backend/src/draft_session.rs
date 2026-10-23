//! Draft-Runde: alle Teilnehmer bekommen pro Runde **dasselbe Angebot** gleich starker Karten (eine Stufe)
//! und wählen geheim eine. Nach Ablauf der Zeit wählt der Server eine zufällige Karte. KI-Plätze wählen
//! sofort. Ergebnis: ein Deck je Teilnehmer (PLAN.md Abschnitt 6).
//!
//! Optional (Dev-Panel) davor eine **Sperrphase**: jeder sperrt geheim eine Booster-Serie (Set), deren Karten
//! dann nicht angeboten werden. Die Angebote entstehen erst danach.
//!
//! Eine Runde = ein Task, wie ein Spiel. Zustand geht über `Hub::send_to` an die Spieler; nach einem
//! Reconnect schickt der Hub `Resend`.

use std::collections::{BTreeMap, BTreeSet};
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
    /// Version (Seltenheit), z.B. `common_holo`; `None` = Bild der Basiskarte
    pub version: Option<String>,
    /// Rang der Seltenheit (0 = gewöhnlich), wie beim Öffnen von Packs
    pub rarity: u32,
}

impl DraftCard {
    fn from_rated(c: &RatedCard) -> Self {
        // Reihenfolge wie auf den Karten
        const ORDER: [&str; 6] = ["REP", "DIP", "AGG", "END", "TAC", "ACT"];
        let mut stats: Vec<Stat> = c.stats.iter().map(|(name, value)| Stat { name: name.clone(), value: *value }).collect();
        stats.sort_by_key(|s| ORDER.iter().position(|o| *o == s.name).unwrap_or(ORDER.len()));
        Self {
            id: c.id,
            name: c.name.clone(),
            set: c.set.clone(),
            image: c.image.clone(),
            stats,
            rating: c.rating,
            tier: c.tier,
            version: c.version.clone(),
            rarity: c.version.as_deref().and_then(crate::boosters::rank).unwrap_or(0) as u32,
        }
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

/// Booster-Serie, die man vor dem Draft sperren kann
#[derive(Debug, Clone, PartialEq, Serialize, ts_rs::TS)]
pub struct DraftBanOption {
    /// Set-Kennung, z.B. `classic`
    pub set: String,
    /// Packbild aus dem Shop (Pack nur mit diesem Set); leer = gezeichnetes Pack
    pub image: String,
    /// Karten der Serie im Pool
    pub cards: usize,
}

/// Sperre eines Spielers – sichtbar erst nach der Sperrphase
#[derive(Debug, Clone, PartialEq, Serialize, ts_rs::TS)]
pub struct DraftBan {
    pub name: String,
    /// `None` = nichts gesperrt
    pub set: Option<String>,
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
    /// Sperrphase läuft (dann ist `offer` leer und man wählt aus `ban_options`)
    pub banning: bool,
    /// Serien zum Sperren; leer = Draft ohne Sperrphase
    pub ban_options: Vec<DraftBanOption>,
    /// selbst schon entschieden (gesperrt oder bewusst keine)
    pub ban_chosen: bool,
    /// eigene Sperre
    pub my_ban: Option<String>,
    /// Sperren aller – erst nach der Sperrphase
    pub bans: Vec<DraftBan>,
    /// tatsächlich gesperrte Serien (mehrfach gesperrt zählt einmal; es bleiben immer mindestens zwei)
    pub banned: Vec<String>,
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
    /// Sperrphase vor dem Draft
    pub bans: bool,
    pub ban_time: Duration,
    /// Karten in zufälliger Seltenheit (nur Optik)
    pub rarities: bool,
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
            bans: draft["bans"].as_bool().unwrap_or(false),
            ban_time: Duration::from_secs(num("ban_seconds", 15, 5, 120) as u64),
            rarities: draft["rarities"].as_bool().unwrap_or(true),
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

/// Nach den Sperren müssen so viele Serien übrig bleiben
const MIN_SETS_LEFT: usize = 2;

/// Sperrphase: Serien zur Wahl und der ganze bewertete Pool (die Angebote entstehen erst nach den Sperren)
#[derive(Debug, Clone)]
pub struct BanSetup {
    pub options: Vec<DraftBanOption>,
    pub rated: Vec<RatedCard>,
    pub time: Duration,
}

/// Sperrphase vorbereiten: jede Serie im Pool (Karten ohne Set sind nie sperrbar), `images` = Packbild je Set.
/// `None`, wenn es zu wenige Serien gibt, um überhaupt eine zu sperren.
pub fn ban_setup(rated: Vec<RatedCard>, images: &BTreeMap<String, String>, time: Duration) -> Option<BanSetup> {
    let mut count: BTreeMap<&str, usize> = BTreeMap::new();
    for set in rated.iter().filter_map(|c| c.set.as_deref()) {
        *count.entry(set).or_default() += 1;
    }
    if count.len() <= MIN_SETS_LEFT {
        return None;
    }
    let options = count
        .into_iter()
        .map(|(set, cards)| DraftBanOption { set: set.to_string(), image: images.get(set).cloned().unwrap_or_default(), cards })
        .collect();
    Some(BanSetup { options, rated, time })
}

/// Welche Sperren gelten: meistgesperrte Serien zuerst (Gleichstand: Zufall). Eine Sperre fällt weg, wenn danach
/// weniger als zwei Serien oder zu wenige Karten für die Angebote übrig blieben.
pub fn resolve_bans(votes: &[Option<String>], rated: &[RatedCard], s: &SessionSettings, rounds: usize, rng: &mut impl Rng) -> Vec<String> {
    let mut tally: BTreeMap<&str, usize> = BTreeMap::new();
    for set in votes.iter().flatten() {
        *tally.entry(set.as_str()).or_default() += 1;
    }
    let mut order: Vec<(&str, usize)> = tally.into_iter().collect();
    order.shuffle(rng);
    order.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    let need = if s.allow_repeats { s.offer_size } else { s.offer_size * rounds };
    let mut banned: Vec<String> = Vec::new();
    for (set, _) in order {
        let left: Vec<&RatedCard> =
            rated.iter().filter(|c| c.set.as_deref().is_none_or(|x| x != set && !banned.iter().any(|b| b == x))).collect();
        let sets_left = left.iter().filter_map(|c| c.set.as_deref()).collect::<BTreeSet<_>>().len();
        if sets_left >= MIN_SETS_LEFT && left.len() >= need {
            banned.push(set.to_string());
        }
    }
    banned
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

    fn name(&self) -> &str {
        match self {
            DraftSeat::Human { name, .. } | DraftSeat::Bot { name } => name,
        }
    }
}

#[derive(Debug)]
pub enum DraftCmd {
    Pick {
        user_id: i64,
        index: usize,
    },
    /// Sperrphase: Serie sperren (`None` = keine)
    Ban {
        user_id: i64,
        set: Option<String>,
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
    /// Sperrphase (falls eingeschaltet)
    ban: Option<BanSetup>,
    banning: bool,
    /// Sperre je Platz: `None` = noch offen, `Some(None)` = keine
    ban_choice: Vec<Option<Option<String>>>,
    banned: Vec<String>,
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
            ban: None,
            banning: false,
            ban_choice: Vec::new(),
            banned: Vec::new(),
        }
    }

    /// Mit Sperrphase vor dem Draft; `offers` bleiben die Rückfalllösung, falls die Sperren nicht aufgehen
    pub fn with_bans(mut self, ban: BanSetup) -> Self {
        self.ban = Some(ban);
        self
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
        if let Some(end) = self.run_bans(&mut rx).await {
            return end;
        }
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
                    Some(DraftCmd::Ban { .. }) => {}
                    Some(DraftCmd::Resend { user_id }) => self.send_to(user_id),
                    Some(DraftCmd::Leave { user_id }) if self.leave_ends => return DraftEnd::Left(user_id),
                    Some(DraftCmd::Leave { user_id }) => {
                        if let Some(i) = self.seat_left(user_id) {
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

    /// Turnier: Platz übernimmt der Server (wählt ab dann zufällig); Index des Platzes
    fn seat_left(&mut self, user_id: i64) -> Option<usize> {
        let i = self.seats.iter().position(|s| s.user_id() == Some(user_id))?;
        self.seats[i] = DraftSeat::Bot { name: self.seats[i].name().to_string() };
        if let Some(hub) = &self.hub {
            hub.draft_left(user_id, &self.id);
        }
        Some(i)
    }

    /// Sperrphase (falls eingeschaltet): alle sperren geheim, KI sofort zufällig, wer bis zum Ende nichts wählt,
    /// sperrt nichts. Danach entstehen die Angebote aus dem Rest. `Some` = Draft vorbei (verlassen, abgebrochen).
    async fn run_bans(&mut self, rx: &mut mpsc::UnboundedReceiver<DraftCmd>) -> Option<DraftEnd> {
        let Some(ban) = &self.ban else { return None };
        self.banning = true;
        self.deadline = Instant::now() + ban.time;
        let options: Vec<String> = ban.options.iter().map(|o| o.set.clone()).collect();
        self.ban_choice = self
            .seats
            .iter()
            .map(|s| match s {
                DraftSeat::Bot { .. } => Some(options.choose(&mut rand::thread_rng()).cloned()),
                DraftSeat::Human { .. } => None,
            })
            .collect();
        self.broadcast();
        while self.ban_choice.iter().any(Option::is_none) {
            tokio::select! {
                cmd = rx.recv() => match cmd {
                    Some(DraftCmd::Ban { user_id, set }) => self.choose_ban(user_id, set),
                    Some(DraftCmd::Pick { .. }) => {}
                    Some(DraftCmd::Resend { user_id }) => self.send_to(user_id),
                    Some(DraftCmd::Leave { user_id }) if self.leave_ends => return Some(DraftEnd::Left(user_id)),
                    Some(DraftCmd::Leave { user_id }) => {
                        if let Some(i) = self.seat_left(user_id) {
                            self.ban_choice[i].get_or_insert(None);
                            self.broadcast();
                        }
                    }
                    Some(DraftCmd::Abort) | None => return Some(DraftEnd::Aborted),
                },
                _ = tokio::time::sleep_until(self.deadline) => break,
            }
        }
        self.finish_bans();
        None
    }

    /// Gültige Sperre speichern (nur einmal, nur Serien zur Wahl)
    fn choose_ban(&mut self, user_id: i64, set: Option<String>) {
        let Some(i) = self.seats.iter().position(|s| s.user_id() == Some(user_id)) else { return };
        let valid = set.as_ref().is_none_or(|set| self.ban.as_ref().is_some_and(|b| b.options.iter().any(|o| &o.set == set)));
        if self.ban_choice[i].is_some() || !valid {
            return;
        }
        self.ban_choice[i] = Some(set);
        self.broadcast();
    }

    /// Sperren auswerten und die Angebote ohne die gesperrten Serien neu ziehen
    fn finish_bans(&mut self) {
        self.banning = false;
        for c in &mut self.ban_choice {
            c.get_or_insert(None);
        }
        let Some(ban) = &self.ban else { return };
        let votes: Vec<Option<String>> = self.ban_choice.iter().map(|c| c.clone().flatten()).collect();
        let mut rng = rand::thread_rng();
        let banned = resolve_bans(&votes, &ban.rated, &self.s, self.offers.len(), &mut rng);
        if banned.is_empty() {
            return;
        }
        let pool: Vec<RatedCard> = ban.rated.iter().filter(|c| c.set.as_ref().is_none_or(|s| !banned.contains(s))).cloned().collect();
        match make_offers(&pool, &self.s, &mut rng) {
            Ok(offers) => {
                tracing::info!("Draft {}: gesperrt {}", self.id, banned.join(", "));
                self.offers = offers;
                self.banned = banned;
            }
            Err(e) => tracing::warn!("Draft {}: Sperren nicht möglich ({e}) – ohne Sperren weiter", self.id),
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
        let picking = !finished && !self.banning;
        DraftState {
            id: self.id.clone(),
            title: self.title.clone(),
            round: self.round + 1,
            rounds: self.offers.len(),
            offer: if picking { self.offers[self.round].clone() } else { Vec::new() },
            chosen: if picking { self.chosen[i] } else { None },
            remaining_ms: self.deadline.saturating_duration_since(now).as_millis() as u64,
            total_ms: match (&self.ban, self.banning) {
                (Some(ban), true) => ban.time,
                _ => self.s.pick_time,
            }
            .as_millis() as u64,
            picks: self.picks[i].clone(),
            players: self
                .seats
                .iter()
                .enumerate()
                .map(|(j, s)| {
                    let done = if self.banning { self.ban_choice[j].is_some() } else { self.chosen[j].is_some() };
                    match s {
                        DraftSeat::Human { name, avatar, .. } => {
                            DraftPlayerInfo { name: name.clone(), avatar: avatar.clone(), bot: false, done }
                        }
                        DraftSeat::Bot { name } => DraftPlayerInfo { name: name.clone(), avatar: String::new(), bot: true, done },
                    }
                })
                .collect(),
            opponents: if self.s.show_opponent_picks {
                self.seats
                    .iter()
                    .enumerate()
                    .filter(|(j, _)| *j != i)
                    .map(|(j, s)| DraftPicks { name: s.name().to_string(), picks: self.picks[j].clone() })
                    .collect()
            } else {
                Vec::new()
            },
            finished,
            banning: self.banning,
            ban_options: self.ban.as_ref().map(|b| b.options.clone()).unwrap_or_default(),
            ban_chosen: self.ban_choice.get(i).is_some_and(Option::is_some),
            my_ban: self.ban_choice.get(i).cloned().flatten().flatten(),
            bans: if self.banning {
                Vec::new()
            } else {
                self.seats
                    .iter()
                    .zip(&self.ban_choice)
                    .map(|(s, c)| DraftBan { name: s.name().to_string(), set: c.clone().flatten() })
                    .collect()
            },
            banned: self.banned.clone(),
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
                version: None,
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
            bans: false,
            ban_time: Duration::from_secs(15),
            rarities: false,
        }
    }

    /// 66 Karten: je 18 in drei Serien (a, b, c), 12 ohne Serie
    fn rated_sets() -> Vec<RatedCard> {
        let mut pool = rated(66, 5);
        for (i, c) in pool.iter_mut().enumerate() {
            c.set = ["a", "b", "c"].get(i % 11 / 3).filter(|_| i % 11 < 9).map(|s| s.to_string());
        }
        pool
    }

    #[test]
    fn ban_options_are_the_sets_in_the_pool() {
        let images = BTreeMap::from([("b".to_string(), "b.png".to_string())]);
        let setup = ban_setup(rated_sets(), &images, Duration::from_secs(9)).expect("drei Serien");
        let sets: Vec<(&str, &str)> = setup.options.iter().map(|o| (o.set.as_str(), o.image.as_str())).collect();
        assert_eq!(sets, [("a", ""), ("b", "b.png"), ("c", "")], "Karten ohne Serie sind keine Wahl");
        assert!(setup.options.iter().all(|o| o.cards > 0));
        // zwei Serien: eine sperren ließe nur eine übrig → keine Sperrphase
        let two: Vec<RatedCard> = rated_sets().into_iter().filter(|c| c.set.as_deref() != Some("c")).collect();
        assert!(ban_setup(two, &images, Duration::from_secs(9)).is_none());
    }

    #[test]
    fn bans_keep_two_sets_and_count_once() {
        let pool = rated_sets();
        let mut s = settings();
        s.allow_repeats = true;
        let mut rng = StdRng::seed_from_u64(7);
        let v = |x: &[Option<&str>]| x.iter().map(|o| o.map(str::to_string)).collect::<Vec<_>>();
        assert_eq!(resolve_bans(&v(&[Some("a"), Some("a")]), &pool, &s, 8, &mut rng), ["a"], "doppelt gesperrt zählt einmal");
        assert_eq!(resolve_bans(&v(&[None, None]), &pool, &s, 8, &mut rng), Vec::<String>::new());
        // drei verschiedene: nur zwei können gelten, die meistgesperrte zuerst
        let banned = resolve_bans(&v(&[Some("c"), Some("c"), Some("a"), Some("b")]), &pool, &s, 8, &mut rng);
        assert_eq!(banned.len(), 1, "es bleiben immer zwei Serien");
        assert_eq!(banned, ["c"]);
        // ohne Wiederholungen braucht es genug Karten: 9 Runden × 6 = 54, ohne eine Serie bleiben 48
        s.allow_repeats = false;
        s.offer_size = 6;
        assert!(resolve_bans(&v(&[Some("a")]), &pool, &s, 9, &mut rng).is_empty());
        assert_eq!(resolve_bans(&v(&[Some("a")]), &pool, &s, 8, &mut rng), ["a"], "48 reichen für 8 Runden");
    }

    #[tokio::test(start_paused = true)]
    async fn ban_phase_removes_set_from_offers() {
        let pool = rated_sets();
        let s = settings();
        let offers = make_offers(&pool, &s, &mut StdRng::seed_from_u64(8)).unwrap();
        let setup = ban_setup(pool.clone(), &BTreeMap::new(), Duration::from_secs(10)).unwrap();
        let session = Session::new(
            "t".into(),
            "Test".into(),
            vec![
                DraftSeat::Human { user_id: 1, name: "A".into(), avatar: String::new() },
                DraftSeat::Human { user_id: 2, name: "B".into(), avatar: String::new() },
            ],
            offers,
            s,
        )
        .with_bans(setup);
        let (tx, rx) = mpsc::unbounded_channel();
        let task = tokio::spawn(session.run(rx));
        tx.send(DraftCmd::Pick { user_id: 1, index: 0 }).unwrap(); // in der Sperrphase ignoriert
        tx.send(DraftCmd::Ban { user_id: 1, set: Some("x".into()) }).unwrap(); // keine Wahl, ignoriert
        tx.send(DraftCmd::Ban { user_id: 1, set: Some("b".into()) }).unwrap();
        tx.send(DraftCmd::Ban { user_id: 1, set: Some("a".into()) }).unwrap(); // schon entschieden
        // B entscheidet nicht → nach 10 s keine Sperre; dann wählt niemand → Zufall je Runde
        tokio::time::sleep(Duration::from_secs(10 + 8 * 21)).await;
        let DraftEnd::Done(decks) = task.await.unwrap() else { panic!("Draft muss fertig werden") };
        for deck in &decks {
            assert_eq!(deck.len(), 8);
            assert!(deck.iter().all(|c| c.set.as_deref() != Some("b")), "gesperrte Serie kommt nicht vor");
        }
    }

    #[test]
    fn bans_are_secret_until_the_phase_ends() {
        let pool = rated_sets();
        let offers = make_offers(&pool, &settings(), &mut StdRng::seed_from_u64(10)).unwrap();
        let mut session = Session::new(
            "t".into(),
            "Test".into(),
            vec![
                DraftSeat::Human { user_id: 1, name: "A".into(), avatar: String::new() },
                DraftSeat::Human { user_id: 2, name: "B".into(), avatar: String::new() },
            ],
            offers,
            settings(),
        )
        .with_bans(ban_setup(pool, &BTreeMap::new(), Duration::from_secs(15)).unwrap());
        session.banning = true;
        session.ban_choice = vec![None, None];
        session.choose_ban(1, Some("a".into()));
        let mine = session.state(0, false);
        assert!(mine.banning && mine.ban_chosen && mine.offer.is_empty());
        assert_eq!((mine.my_ban.as_deref(), mine.ban_options.len(), mine.total_ms), (Some("a"), 3, 15_000));
        assert!(mine.bans.is_empty(), "geheim, solange die Phase läuft");
        let other = session.state(1, false);
        assert!(!other.ban_chosen && other.my_ban.is_none());
        assert_eq!(other.players.iter().map(|p| p.done).collect::<Vec<_>>(), [true, false]);
        session.finish_bans();
        let after = session.state(1, false);
        assert!(!after.banning && after.offer.len() == 3 && after.ban_chosen);
        assert_eq!(after.banned, ["a"]);
        assert_eq!(after.bans, [DraftBan { name: "A".into(), set: Some("a".into()) }, DraftBan { name: "B".into(), set: None }]);
        assert!(session.offers.iter().flatten().all(|c| c.set.as_deref() != Some("a")), "Angebote neu ohne die Serie");
    }

    #[tokio::test]
    async fn bots_ban_immediately() {
        let pool = rated_sets();
        let offers = make_offers(&pool, &settings(), &mut StdRng::seed_from_u64(9)).unwrap();
        let setup = ban_setup(pool, &BTreeMap::new(), Duration::from_secs(60)).unwrap();
        let session = Session::new(
            "t".into(),
            "Test".into(),
            vec![DraftSeat::Bot { name: "A".into() }, DraftSeat::Bot { name: "B".into() }],
            offers,
            settings(),
        )
        .with_bans(setup);
        let (_tx, rx) = mpsc::unbounded_channel();
        let end = tokio::time::timeout(Duration::from_secs(1), session.run(rx)).await.expect("ohne Wartezeit");
        assert!(matches!(end, DraftEnd::Done(_)));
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
