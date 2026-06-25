async fn fetch_pokemon_image(name: &str) -> Result<Img> {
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

    let bytes = client()
        .get(&sprite_url)
        .send()
        .await
        .with_context(|| format!("downloading sprite {}", sprite_url))?
        .bytes()
        .await
        .context("reading sprite bytes")?;

    image::load_from_memory(&bytes).context("decoding image")
}
