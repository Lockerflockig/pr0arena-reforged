// Server-Teil (WebSocket, GameActor, API) folgt in Phase 3 – siehe PLAN.md.
fn main() {
    let registry = pr0_arena::modes::Registry::from_config(&Default::default())
        .expect("Standard-Modi müssen gültig sein");
    for mode in registry.list() {
        println!("{} – {}", mode.id, mode.name);
    }
}
