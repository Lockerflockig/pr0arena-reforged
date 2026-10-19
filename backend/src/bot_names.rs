//! Namen für KI-Gegner im Stil von OGame/pr0game.

use rand::seq::SliceRandom;

const NAMES: &[&str] = &[
    "Admiral Nebelfaust",
    "Commodore Vex",
    "Sternenfresser",
    "Deuteriumbaron",
    "Kristallkönig",
    "MetallMicha",
    "FleetSaver",
    "Mondbasis_Mo",
    "Raiderkönig",
    "Todesstern42",
    "Spiosonde",
    "Plasmapeter",
    "Ionen_Ines",
    "Gaußgustav",
    "Recyclerrudi",
    "Kolonie_Kalle",
    "Bomberbernd",
    "Zerstörer_Zoe",
    "Graviton",
    "Phalanxpaul",
    "Sprungtor",
    "Nachtraider",
    "Farmerfritz",
    "Trümmerfeld",
    "Andromeda",
    "Orion_IV",
    "Cassiopeia",
    "Kommandant Kraus",
    "Lord Lichtjahr",
    "Kapitän Komet",
    "Darth Deut",
    "Inaktiv_Ingo",
    "Saveflotte",
    "Noob_im_Orbit",
    "Raketenrolf",
    "Solarsatellit",
    "Kreuzerkarl",
    "Schlachtschiffschorsch",
    "Expo_Eddi",
    "Galaxie7",
];

/// Zufälliger Name, möglichst keiner aus `taken`
pub fn pick(taken: &[&str]) -> String {
    let mut rng = rand::thread_rng();
    let free: Vec<&str> = NAMES.iter().copied().filter(|n| !taken.contains(n)).collect();
    free.choose(&mut rng).or_else(|| NAMES.choose(&mut rng)).copied().unwrap_or("KI").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn avoids_taken_names() {
        let taken: Vec<&str> = NAMES[1..].to_vec();
        assert_eq!(pick(&taken), NAMES[0]);
    }
}
