use anyhow::{Context, Result};
use image::{DynamicImage, GenericImageView, imageops::FilterType};
use reqwest::Client;
use serde::Deserialize;
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, BufWriter, Write};

type Img = DynamicImage;

#[derive(Deserialize)]
struct PokemonSprites {
    front_default: Option<String>,
    #[serde(rename = "front_shiny")]
    front_shiny: Option<String>,
}

#[derive(Deserialize)]
struct PokemonResponse {
    sprites: PokemonSprites,
}

fn client() -> Client {
    Client::builder()
        .user_agent("poke-ascii/0.1")
        .build()
        .expect("http client")
}

/// ============================================================================
/// PASO 1: Obtención de la imagen
/// ============================================================================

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

/// ============================================================================
/// PASO 2: Redimensión
/// ============================================================================

fn resize_image(img: Img, max_w: u32, max_h: u32) -> Img {
    img.resize(max_w, max_h, FilterType::Nearest)
}

/// ============================================================================
/// PASO 3: Imagen -> filas de "runs" (top_rgb, bottom_rgb, repeticiones)
/// ============================================================================
/// Cada carácter ▀ (223 en CP437) representa 2 píxeles verticales:
/// top = foreground, bottom = background. Sin cuantizar: RGB real (truecolor).
/// Se agrupan columnas consecutivas con el mismo par de colores.
type Rgb = (u8, u8, u8);
type Run = (Rgb, Rgb, u32); // (top, bottom, count)

fn image_to_color_runs(img: Img) -> Vec<Vec<Run>> {
    let (w, h) = img.dimensions();
    let rgba = img.to_rgba8();

    let mut rows: Vec<Vec<Run>> = Vec::with_capacity((h as usize + 1) / 2);

    for y in (0..h).step_by(2) {
        let mut row_runs: Vec<Run> = Vec::new();
        for x in 0..w {
            let tp = rgba.get_pixel(x, y);
            let top: Rgb = (tp[0], tp[1], tp[2]);

            // Si no hay fila inferior (alto impar), bottom = top (relleno sólido)
            let bottom: Rgb = if y + 1 < h {
                let bp = rgba.get_pixel(x, y + 1);
                (bp[0], bp[1], bp[2])
            } else {
                top
            };

            match row_runs.last_mut() {
                Some((t, b, count)) if *t == top && *b == bottom => {
                    *count += 1;
                }
                _ => row_runs.push((top, bottom, 1)),
            }
        }
        rows.push(row_runs);
    }

    rows
}

/// ============================================================================
/// PASO 4: Vista previa en la terminal de desarrollo (ANSI truecolor, solo dev)
/// ============================================================================

fn print_ascii(rows: &[Vec<Run>]) {
    for row in rows {
        let mut line = String::new();
        for &((tr, tg, tb), (br, bg, bb), count) in row {
            line.push_str(&format!(
                "\x1b[38;2;{};{};{}m\x1b[48;2;{};{};{}m",
                tr, tg, tb, br, bg, bb
            ));
            for _ in 0..count {
                line.push('▀');
            }
        }
        line.push_str("\x1b[0m");
        println!("{}", line);
    }
}

/// ============================================================================
/// PASO 4.1: Generar el .h con variables individuales FG1, FG2... BG1, BG2...
/// ============================================================================
/// Declaradas dentro de la función (locales), para que no haya conflicto si
/// se incluyen varios .h (pikachu.h, charmander.h, etc.) en el mismo archivo.

fn create_file(name: &str, rows: &[Vec<Run>]) -> std::io::Result<()> {
    // 1. Recopilar paleta única de colores (en orden de primera aparición)
    let mut palette: Vec<Rgb> = Vec::new();
    let mut color_index: HashMap<Rgb, usize> = HashMap::new();

    for row in rows {
        for &(top, bottom, _) in row {
            for c in [top, bottom] {
                if !color_index.contains_key(&c) {
                    color_index.insert(c, palette.len());
                    palette.push(c);
                }
            }
        }
    }

    let archivo = File::create(format!("{}.h", name))?;
    let mut writer = BufWriter::new(archivo);

    writeln!(writer, "#pragma once")?;
    writeln!(writer, "#include <iostream>")?;
    writeln!(writer, "#include <string>")?;
    writeln!(writer, "#include <windows.h>")?;
    writeln!(writer, "using namespace std;")?;
    writeln!(writer, "")?;

    writeln!(writer, "void {}_enable_truecolor() {{", name)?;
    writeln!(writer, "    SetConsoleOutputCP(437);")?;
    writeln!(writer, "    HANDLE hOut = GetStdHandle(STD_OUTPUT_HANDLE);")?;
    writeln!(writer, "    DWORD mode = 0;")?;
    writeln!(writer, "    GetConsoleMode(hOut, &mode);")?;
    writeln!(
        writer,
        "    SetConsoleMode(hOut, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING);"
    )?;
    writeln!(writer, "}}")?;
    writeln!(writer, "")?;
    writeln!(
        writer,
        "string repeat_pixel(int count, char c = (char)223) {{"
    )?;
    writeln!(writer, "    string result;")?;
    writeln!(writer, "    for (int i = 0; i < count; i++) {{")?;
    writeln!(writer, "        result += c;")?;
    writeln!(writer, "    }}")?;
    writeln!(writer, "    return result;")?;
    writeln!(writer, "}}")?;
    writeln!(writer, "")?;

    writeln!(writer, "void {}() {{", name)?;
    writeln!(writer, "    {}_enable_truecolor();", name)?;
    writeln!(writer, "")?;

    // 2. Declarar una variable por color: FG1, FG2... y BG1, BG2...
    for (i, (r, g, b)) in palette.iter().enumerate() {
        writeln!(
            writer,
            "    const string FG{} = \"\\033[38;2;{};{};{}m\";",
            i + 1,
            r,
            g,
            b
        )?;
    }
    writeln!(writer, "")?;
    for (i, (r, g, b)) in palette.iter().enumerate() {
        writeln!(
            writer,
            "    const string BG{} = \"\\033[48;2;{};{};{}m\";",
            i + 1,
            r,
            g,
            b
        )?;
    }
    writeln!(writer, "")?;

    // 3. Dibujar usando las variables por nombre
    for row in rows {
        for &(top, bottom, count) in row {
            let top_n = color_index[&top] + 1;
            let bottom_n = color_index[&bottom] + 1;
            write!(
                writer,
                "    cout << FG{} << BG{} << repeat_pixel({});",
                top_n, bottom_n, count
            )?;
        }
        writeln!(writer, "    cout << \"\\033[0m\" << endl;")?;
    }

    writeln!(writer, "}}")?;
    Ok(())
}

/// ============================================================================
/// MAIN
/// ============================================================================

#[tokio::main]
async fn main() -> Result<()> {
    let mut name = String::new();
    println!("Ingrese el nombre del Pokémon:");
    io::stdin().read_line(&mut name).ok();
    name = name.trim().to_lowercase();

    println!("Buscando sprite de {}...", name);

    let img = fetch_pokemon_image(&name).await?;
    let resized = resize_image(img, 55, 55);

    let rows = image_to_color_runs(resized);

    create_file(name.as_str(), &rows)?;
    print_ascii(&rows);

    println!("Creando fichero C++");

    Ok(())
}
