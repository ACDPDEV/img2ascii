use anyhow::{Context, Result};
use reqwest::Client;

use crate::schemas::Img;

fn client() -> Client {
    Client::builder()
        .user_agent("img2ascii/0.1")
        .build()
        .expect("http client")
}

pub async fn fetch_image(url: &str) -> Result<Img> {
    let bytes = client()
        .get(url)
        .send()
        .await
        .with_context(|| format!("fetching {}", url))?
        .bytes()
        .await
        .context("reading response bytes")?;

    image::load_from_memory(&bytes).context("decoding image")
}

pub async fn fetch_pokemon_sprite(name: &str) -> Result<Img> {
    use crate::schemas::PokemonResponse;

    let url = format!("https://pokeapi.co/api/v2/pokemon/{}", name.to_lowercase());
    let resp = client()
        .get(&url)
        .send()
        .await
        .with_context(|| format!("fetching {}", url))?
        .json::<PokemonResponse>()
        .await
        .with_context(|| "parsing pokemon response")?;

    let sprite_url = resp
        .sprites
        .front_default
        .or(resp.sprites.front_shiny)
        .context("pokemon has no sprite")?;

    fetch_image(&sprite_url).await
}
