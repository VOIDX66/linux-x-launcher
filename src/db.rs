use crate::game::Game;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::PathBuf;
use colored::*;

/// Obtiene la ruta base del lanzador (~ /lxl)
fn get_base_path() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    let base = PathBuf::from(format!("{}/lxl", home));
    fs::create_dir_all(&base).unwrap();
    base
}

/// Obtiene la ruta del archivo de base de datos (games.json)
fn get_db_path() -> PathBuf {
    let mut path = get_base_path();
    path.push("games.json");
    path
}

/// Carga la lista completa de juegos desde games.json
pub fn load_games() -> Vec<Game> {
    let path = get_db_path();

    if !path.exists() {
        return vec![];
    }

    let mut data = String::new();
    if let Ok(mut file) = File::open(&path) {
        if file.read_to_string(&mut data).is_ok() {
            if let Ok(games) = serde_json::from_str::<Vec<Game>>(&data) {
                return games;
            }
        }
    }

    println!("Advertencia: no se pudo leer o parsear games.json, creando uno nuevo.");
    vec![]
}

/// Guarda o actualiza un juego en la base de datos
pub fn save_game(game: &Game) {
    let mut games = load_games();

    // Reemplaza el juego si ya existía
    games.retain(|g| g.name != game.name);
    games.push(game.clone());

    let data = serde_json::to_string_pretty(&games).unwrap();

    if let Ok(mut file) = File::create(get_db_path()) {
        if file.write_all(data.as_bytes()).is_err() {
            eprintln!("Error: no se pudo escribir en games.json");
        }
    }

    // Asegura que el prefix del juego exista (por ahora solo x64)
    create_prefix_folder(&game.name);
}

/// Elimina un juego de la base de datos
pub fn delete_game(name: &str) {
    let mut games = load_games();
    games.retain(|g| g.name != name);

    let data = serde_json::to_string_pretty(&games).unwrap();

    if let Ok(mut file) = File::create(get_db_path()) {
        if file.write_all(data.as_bytes()).is_err() {
            eprintln!("Error: no se pudo escribir en games.json");
        }
    }

    remove_prefix_folder(name);
}

/// Crea una carpeta de prefix para el juego dentro de ~/lxl/prefixes/
fn create_prefix_folder(game_name: &str) {
    let mut path = get_base_path();
    path.push("prefixes");
    fs::create_dir_all(&path).unwrap();

    path.push(game_name);
    if let Err(e) = fs::create_dir_all(&path) {
        eprintln!("Error al crear prefix para '{}': {}", game_name, e);
    } else {
        println!(
            "{}",
            format!("Prefix 64 bits creado para '{}'", game_name).dimmed()
        );
    }
}

/// Elimina la carpeta del prefix de un juego si existe
fn remove_prefix_folder(game_name: &str) {
    let mut path = get_base_path();
    path.push("prefixes");
    path.push(game_name);

    if path.exists() {
        if let Err(e) = fs::remove_dir_all(&path) {
            eprintln!("Error al eliminar prefix de '{}': {}", game_name, e);
        } else {
            println!(
                "{}",
                format!("Prefix de '{}' eliminado.", game_name).dimmed()
            );
        }
    }
}
