//! Passwort-Prüfungen und -Hashes (Argon2) begrenzen: jede braucht rund 19 MiB Speicher. Ohne Grenze
//! liefen bis zu 512 gleichzeitig (Tokios Blocking-Threads) – eine Flut von Anmeldeversuchen könnte den
//! Server samt laufender Spiele mit Speichermangel abstürzen lassen. Deshalb höchstens `SLOTS` zugleich;
//! wer länger als `WAIT` warten müsste, bekommt „gerade viel los“.

use std::sync::OnceLock;
use std::time::Duration;

use tokio::sync::Semaphore;

/// Gleichzeitige Argon2-Berechnungen (≈ 4 × 19 MiB)
const SLOTS: usize = 4;
/// So lange darf eine Anfrage auf einen freien Platz warten
const WAIT: Duration = Duration::from_secs(3);

fn permits() -> &'static Semaphore {
    static P: OnceLock<Semaphore> = OnceLock::new();
    P.get_or_init(|| Semaphore::new(SLOTS))
}

#[derive(Debug, PartialEq, Eq)]
pub enum HashError {
    /// alle Plätze belegt (zu viele Anmeldungen gleichzeitig)
    Busy,
    /// Berechnung abgestürzt
    Failed,
}

/// `work` (Argon2) in einem Blocking-Thread ausführen, sobald ein Platz frei ist
pub async fn run<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T, HashError> {
    let permit = tokio::time::timeout(WAIT, permits().acquire()).await.map_err(|_| HashError::Busy)?.map_err(|_| HashError::Busy)?;
    let result = tokio::task::spawn_blocking(work).await.map_err(|_| HashError::Failed);
    drop(permit);
    result
}

/// Fehlertext für Spieler und Dev-Panel
pub fn busy_message() -> &'static str {
    "Gerade sehr viele Anmeldungen – bitte gleich nochmal versuchen"
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[tokio::test]
    async fn at_most_slots_run_at_once() {
        let running = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        let tasks: Vec<_> = (0..12)
            .map(|_| {
                let (running, peak) = (running.clone(), peak.clone());
                tokio::spawn(run(move || {
                    let now = running.fetch_add(1, Ordering::SeqCst) + 1;
                    peak.fetch_max(now, Ordering::SeqCst);
                    std::thread::sleep(Duration::from_millis(30));
                    running.fetch_sub(1, Ordering::SeqCst);
                }))
            })
            .collect();
        for t in tasks {
            assert_eq!(t.await.unwrap(), Ok(()));
        }
        assert!(peak.load(Ordering::SeqCst) <= SLOTS, "höchstens {SLOTS} gleichzeitig");
    }
}
