use serde::Deserialize;
#[derive(Debug, Deserialize)]
pub struct ProtoCard {
    pub base_card_id: i32,
    pub card_name: String,
    pub id: i32,
    pub image_url: String,
}
#[derive(Debug, Deserialize)]
struct Deck {
    data: Vec<ProtoCard>,
}
pub async fn get_deck (_id: i32, _key: &str) -> Vec<ProtoCard> {
    //let url = format!("https://tcg.pr0data.com/api/getdeckcards?deck_id={}", id);
    let url = "https://tcg.pr0data.com/api/getdeckcards?deck_id=2";
    let client = reqwest::Client::new();

    let response = client
        .get(url)
        .header("X-API-Key", "user_def456")
        .send()
        .await
        .unwrap();

    let parsed: Deck = response.json().await.unwrap();
    let cards: Vec<ProtoCard> = parsed.data;

    cards
}