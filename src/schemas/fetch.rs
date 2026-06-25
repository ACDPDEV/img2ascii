use serde::Deserialize;

#[derive(Deserialize)]
pub struct PokemonSprites {
    pub front_default: Option<String>,
    #[serde(rename = "front_shiny")]
    pub front_shiny: Option<String>,
}

#[derive(Deserialize)]
pub struct PokemonResponse {
    pub sprites: PokemonSprites,
}
