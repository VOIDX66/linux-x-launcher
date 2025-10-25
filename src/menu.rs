// --- IMPORTS INTERNOS ---
use crate::config::Config;
use crate::db::{delete_game, load_games, save_game};
use crate::game::Game;

// --- IMPORTS ESTÁNDAR (std) ---
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, BufWriter};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex}; // Para la depuración de run_with_progress

// --- IMPORTS DE CRATES EXTERNOS ---
use colored::*;
use display_info::DisplayInfo;
use flate2::read::GzDecoder;
use indicatif::{ProgressBar, ProgressStyle};
use inquire::{Confirm, Select, Text};
use reqwest::blocking::Client;
use rfd::FileDialog;
use serde::Deserialize;
use tar::Archive;

// -----------------------------------------------------------------
// --- MENÚS PRINCIPALES ---
// -----------------------------------------------------------------

/// Menú principal del launcher
pub fn main_menu(config: &Config) {
    loop {
        let options = vec![
            "➕ Añadir juego",
            "🎮 Biblioteca de juegos",
            "⚙️ Gestionar Runners",
            "⚙️ Configuración",
            "🚪 Salir",
        ];

        match Select::new("Selecciona una opción:", options).prompt() {
            Ok(choice) => match choice {
                "➕ Añadir juego" => add_game(config),
                "🎮 Biblioteca de juegos" => show_library(config),
                "⚙️ Gestionar Runners" => manage_runners(config),
                "⚙️ Configuración" => config_menu(config),
                "🚪 Salir" => {
                    println!("{}", "Saliendo de LXL...".dimmed());
                    break;
                }
                _ => {}
            },
            Err(_) => break,
        }
    }
}

/// Biblioteca de juegos
fn show_library(config: &Config) {
    let games = load_games();
    if games.is_empty() {
        println!("{}", "No hay juegos en la biblioteca.".yellow());
        return;
    }

    let options: Vec<&str> = games
        .iter()
        .map(|g| g.name.as_str())
        .chain(std::iter::once("Volver"))
        .collect();

    if let Ok(choice) = Select::new("Selecciona un juego o 'Volver':", options).prompt() {
        if choice != "Volver" {
            if let Some(game) = games.iter().find(|g| g.name == choice) {
                game_menu(config, game.clone());
            }
        }
    }
}

/// Configuración global
fn config_menu(config: &Config) {
    println!("\n=== ⚙️ Configuración ===");
    println!("Ruta base de LXL: {}", config.lxl_home.display());
    println!("Carpeta de prefixes: {}", config.prefixes_dir.display());
    println!("Base de datos: {}", config.games_db.display());
    println!("Carpeta de logs: {}", config.logs_dir.display());
    println!("Carpeta de runners: {}", config.runners_dir.display());
    println!("\n(Opcional) En el futuro aquí podrás editar rutas o resetear configuración.\n");

    let _ = Confirm::new("¿Volver al menú principal?").prompt();
}

// -----------------------------------------------------------------
// --- LÓGICA DEL JUEGO (AÑADIR Y MENÚ) ---
// -----------------------------------------------------------------

/// Añadir un nuevo juego
fn add_game(config: &Config) {
    // --- 0. Nombre del juego ---
    let name = match Text::new("Nombre del juego:").prompt() {
        Ok(n) if !n.trim().is_empty() => n,
        _ => {
            eprintln!("No se proporcionó un nombre válido. Operación cancelada.");
            return;
        }
    };

    let default_prefix = config.prefixes_dir.join(&name);

    // --- 1. SELECCIÓN DE RUNNER ---
    let mut runners = vec!["system".to_string()]; // Wine del sistema

    if let Ok(entries) = fs::read_dir(&config.runners_dir) {
        let proton_runners: Vec<String> = entries
            .filter_map(|e| e.ok())
            .filter(|e| e.path().is_dir())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        runners.extend(proton_runners);
    }

    let runner_choice = Select::new("Selecciona un runner (ejecutor):", runners)
        .prompt()
        .unwrap_or_else(|_| "system".to_string()); // String directo

    // --- 2. CREACIÓN DE PREFIX ---
    if runner_choice == "system" {
        println!("{}", "Usando Wine del sistema. Clonando prefix base...".cyan());
        if let Err(e) = ensure_base_prefix(config) {
            eprintln!("{}", e);
        }
        if let Err(e) = clone_base_prefix(config, &default_prefix) {
            eprintln!("Error al clonar prefix base: {}", e);
            fs::create_dir_all(&default_prefix).unwrap_or_default();
        }
    } else {
        println!("{}", format!("Usando {}. Creando carpeta de prefix...", runner_choice).cyan());
        if let Err(e) = fs::create_dir_all(&default_prefix) { // <-- Crea la carpeta principal
            eprintln!("Error al crear carpeta de prefix: {}", e);
            return;
        }
        // --- CORRECCIÓN: Crear subcarpeta 'pfx' manualmente ---
        let pfx_path = default_prefix.join("pfx");
        if let Err(e) = fs::create_dir_all(&pfx_path) { // <-- Crea la subcarpeta pfx
             eprintln!("Error al crear subcarpeta pfx: {}", e);
             // No retornamos, Proton podría recuperarse, pero informamos.
        }
        // --- FIN DE LA CORRECCIÓN ---
    }
    println!("📦 Prefix ubicado en: {}", default_prefix.display());

    // --- 3. INSTALADOR (Opcional) ---
    let installer_mode = Confirm::new("¿Deseas registrar primero un instalador (.exe)?")
        .prompt()
        .unwrap_or(false);

    let executable_path = if installer_mode {
        let installer = select_file("Selecciona el instalador (.exe)", &["exe"]);
        if installer.is_none() {
            eprintln!("No se seleccionó instalador. Operación cancelada.");
            return;
        }
        let installer_path = installer.unwrap();

        println!("{}", format!("Ejecutando instalador con {}...", runner_choice).cyan());

        let mut cmd: Command;
        if runner_choice == "system" {
            cmd = Command::new("wine");
            cmd.env("WINEPREFIX", &default_prefix)
                .arg(&installer_path);
        } else {
            // --- CORRECCIÓN DE PROTON (Llamar con python3 + runinprefix + .current_dir) ---
            let runner_dir = config.runners_dir.join(&runner_choice);
            let proton_script = runner_dir.join("proton");
            if !proton_script.exists() {
                eprintln!("{} Runner no encontrado en: {}", "❌".red(), proton_script.display());
                return;
            }
            cmd = Command::new("python3");     // Usar python3
            cmd.arg(proton_script)             // Pasar script como arg
                .arg("runinprefix")            // <-- USAR runinprefix PARA INSTALADORES
                .arg(&installer_path)
                .env("STEAM_COMPAT_DATA_PATH", &default_prefix)
                .env("STEAM_COMPAT_CLIENT_INSTALL_PATH", ".")
                .current_dir(&default_prefix); // <-- Moverse al dir del prefix
        }

        if let Err(e) = run_with_progress(cmd, "Instalando juego...") {
            // run_with_progress ahora imprime los logs de error
            eprintln!("Error al ejecutar instalador: {}. Revisa los logs de error de Proton arriba.", e);
            // Considerar si se debe 'return' aquí o permitir seleccionar el .exe igualmente
        }

        // Selección del ejecutable tras la instalación (incluso si falló, para posible depuración)
        select_file("Selecciona el ejecutable del juego", &["exe"])
    } else {
        // Selección directa si no hay instalador
        select_file("Selecciona el ejecutable principal (.exe)", &["exe"])
    };

    let executable_path = match executable_path {
        Some(p) => p,
        None => {
            eprintln!("No se seleccionó ningún ejecutable. Operación cancelada.");
            return;
        }
    };

    // --- 4. DESCRIPCIÓN Y ETIQUETAS ---
    let description = Text::new("Descripción (opcional):")
        .with_placeholder("Ej: Shooter clásico de 2007")
        .prompt_skippable()
        .unwrap_or(None); // Option<String>

    let tags_input = Text::new("Etiquetas (separadas por coma, opcional):")
        .with_placeholder("Ej: acción, fps, clásico")
        .prompt_skippable()
        .unwrap_or(None);

    let tags = tags_input.map(|t| {
        t.split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
    });

    // --- 5. CREAR Y GUARDAR JUEGO ---
    let game = Game::new(
        name.clone(),
        default_prefix.display().to_string(),
        executable_path.clone(),
        runner_choice, // String directo
        description,
        tags,
    );

    if let Err(err) = game.validate() {
        eprintln!("Error: {}", err);
        return;
    }

    save_game(&game);
    println!(
        "{}",
        format!("Juego '{}' agregado correctamente (prefix '{}').", name, default_prefix.display()).green()
    );
}

/// Acciones por juego
fn game_menu(config: &Config, game: Game) {
    loop {
        // Mostramos el runner que está usando el juego
        println!("\n=== 🎮 {} (Usando: {}) ===", game.name.bold(), game.runner.dimmed());
        let options = vec![
            "▶️  Jugar",
            "🔧 Abrir winecfg (Configuración)",
            "🗑️  Eliminar juego",
            "⬅️  Volver",
        ];

        let choice = match Select::new("Acciones disponibles:", options).prompt() {
            Ok(choice) => choice,
            Err(_) => break,
        };

        match choice {
            "▶️  Jugar" => {
                println!("Preparando '{}'...", game.name);

                // 1. OBTENER RESOLUCIÓN (Solo para Wine System)
                let resolution = get_screen_resolution();
                let desktop_arg = format!("/desktop=LXL,{}", resolution);

                // 2. CONFIGURAR LOGS
                let log_name = game.name.replace(' ', "_").to_lowercase();
                let log_path = config.logs_dir.join(format!("{}.log", log_name));
                let err_log_path = config.logs_dir.join(format!("{}.err.log", log_name));

                let log_file = match fs::File::create(&log_path) {
                    Ok(file) => Stdio::from(file),
                    Err(e) => {
                        eprintln!("No se pudo crear log ({}): {}", log_path.display(), e);
                        Stdio::null()
                    }
                };

                let err_log_file = match fs::File::create(&err_log_path) {
                    Ok(file) => Stdio::from(file),
                    Err(e) => {
                        eprintln!("No se pudo crear log de error ({}): {}", err_log_path.display(), e);
                        Stdio::null()
                    }
                };

                // 3. OBTENER DIRECTORIO (Sigue siendo útil para CWD)
                let exe_path = Path::new(&game.executable_path);

                let exe_dir = match exe_path.parent() {
                    Some(dir) => dir,
                    None => {
                        eprintln!("Ruta de ejecutable inválida: {}", exe_path.display());
                        continue; // Vuelve al menú del juego
                    }
                };

                println!("{}", format!("Logs guardados en: {}", config.logs_dir.display().to_string().dimmed()));

                // --- 4. LÓGICA DE EJECUCIÓN (Dependiente del runner) ---
                let mut cmd: Command;

                if game.runner == "system" {
                    // --- LÓGICA ANTIGUA (WINE DEL SISTEMA) ---
                    println!("{}", format!("Lanzando con Wine (System) en escritorio virtual {}...", resolution).cyan());

                    let exe_filename = match exe_path.file_name() {
                        Some(name) => name,
                        None => {
                            eprintln!("Ruta de ejecutable inválida (sin nombre): {}", exe_path.display());
                            continue;
                        }
                    };

                    cmd = Command::new("wine");
                    cmd.env("WINEPREFIX", &game.prefix_path)
                       .current_dir(exe_dir)
                       .arg("explorer")
                       .arg(desktop_arg)
                       .arg(exe_filename);

                } else {
                    // --- LÓGICA NUEVA (PROTON) ---
                    let runner_dir = config.runners_dir.join(&game.runner);
                    let proton_script = runner_dir.join("proton");

                    if !proton_script.exists() {
                        eprintln!("{} Runner no encontrado en: {}", "❌".red(), proton_script.display());
                        continue;
                    }

                    println!("{}", format!("Lanzando con {}...", game.runner).cyan());

                    cmd = Command::new("python3");
                    cmd.arg(proton_script)           // Script de Proton-GE
                    .arg("run")                   // Modo ejecución
                    .arg(&game.executable_path)   // Ruta completa al ejecutable del juego
                    .env("STEAM_COMPAT_DATA_PATH", &game.prefix_path)        // Prefix del juego
                    .env("STEAM_COMPAT_CLIENT_INSTALL_PATH", ".")           // Ruta del cliente Steam (dummy)
                    .env("SteamAppId", "0")
                    .current_dir(exe_dir);         // <-- ASEGÚRATE DE QUE ESTA LÍNEA ESTÉ PRESENTE
                }

                // 5. LANZAR COMANDO (común a ambas lógicas)
                cmd.stdout(log_file)
                   .stderr(err_log_file);

                match cmd.spawn() {
                    Ok(_) => println!("{} {} {}", "✅".green(), game.name.bold(), "iniciado.".green()),
                    Err(e) => eprintln!("{} {}", "❌ Error al lanzar el juego:".red(), e),
                }
            }
            "🔧 Abrir winecfg (Configuración)" => {
                println!("{}", format!("🔧 Abriendo winecfg para '{}'...", game.name).cyan());

                let mut cmd: Command;

                if game.runner == "system" {
                    cmd = Command::new("winecfg");
                } else {
                    let runner_dir = config.runners_dir.join(&game.runner);
                    let wine_path = runner_dir.join("bin/wine");

                    if !wine_path.exists() {
                         eprintln!("{} 'wine' del runner no encontrado en: {}", "❌".red(), wine_path.display());
                         continue;
                    }
                    cmd = Command::new(wine_path);
                    cmd.arg("winecfg");
                }

                let status = cmd.env("WINEPREFIX", &game.prefix_path)
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();

                match status {
                    Ok(_) => {
                        println!("{}", "✅ winecfg cerrado.".dimmed());
                    }
                    Err(e) => {
                        eprintln!("{}", format!("❌ Error al ejecutar winecfg: {}", e).red());
                        eprintln!("{}", "Asegúrate de que 'wine' (o el runner) esté instalado y sea accesible.".dimmed());
                    }
                }
            }
            "🗑️  Eliminar juego" => {
                let confirm_delete_prefix = Confirm::new(&format!(
                    "¿Deseas eliminar también la carpeta del prefix? ({})",
                    game.prefix_path
                ))
                .with_default(true)
                .prompt();

                if let Ok(true) = confirm_delete_prefix {
                    println!("{}", "Eliminando carpeta del prefix...".dimmed());
                    if let Err(e) = fs::remove_dir_all(&game.prefix_path) {
                        eprintln!(
                            "{}",
                            format!("Error al eliminar el prefix (puedes borrarlo manualmente): {}", e).red()
                        );
                    }
                }

                delete_game(&game.name);
                println!("{}", format!("Juego '{}' eliminado.", game.name).red());
                break;
            }
            "⬅️  Volver" => {
                break;
            }
            _ => {}
        }
    }
}

// -----------------------------------------------------------------
// --- GESTIÓN DE RUNNERS (LÓGICA COMPLETA Y CORREGIDA) ---
// -----------------------------------------------------------------

// Structs para parsear la respuesta de la API de GitHub
#[derive(Deserialize, Debug)]
struct GithubRelease {
    assets: Vec<GithubAsset>,
    tag_name: String,
}
#[derive(Deserialize, Debug)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
}

/// Menú para gestionar runners (Descargar/Eliminar)
fn manage_runners(config: &Config) {
    loop {
        println!("\n=== ⚙️ Gestionar Runners ===");
        list_installed_runners(config);

        let options = vec![
            "📥 Descargar última versión de Proton-GE",
            "🗑️ Eliminar un runner",
            "⬅️ Volver",
        ];

        match Select::new("Acciones de runners:", options).prompt() {
            Ok(choice) => match choice {
                "📥 Descargar última versión de Proton-GE" => {
                    if let Err(e) = download_latest_proton_ge(config) {
                        eprintln!("{} {}", "❌ Error en la descarga:".red(), e);
                    }
                }
                "🗑️ Eliminar un runner" => {
                    if let Err(e) = delete_runner(config) {
                         eprintln!("{} {}", "❌ Error al eliminar:".red(), e);
                    }
                }
                "⬅️ Volver" => break,
                _ => {}
            },
            Err(_) => break,
        }
    }
}

/// Muestra los runners actualmente instalados
fn list_installed_runners(config: &Config) {
    println!("Runners instalados en: {}", config.runners_dir.display().to_string().dimmed());
    match fs::read_dir(&config.runners_dir) {
        Ok(entries) => {
            let mut count = 0;
            for entry in entries.flatten() {
                if entry.path().is_dir() {
                    println!("  - {}", entry.file_name().to_string_lossy());
                    count += 1;
                }
            }
            if count == 0 {
                println!("  (Ninguno)");
            }
        },
        Err(e) => {
            eprintln!("  (No se pudo leer la carpeta de runners: {})", e);
        }
    }
    println!(); // Espacio extra
}

/// Lógica para eliminar un runner existente
fn delete_runner(config: &Config) -> Result<(), String> {
    let runners = match fs::read_dir(&config.runners_dir) {
        Ok(entries) => {
            let mut runners_list = Vec::new();
            for entry in entries.flatten() {
                if entry.path().is_dir() {
                    runners_list.push(entry.file_name().to_string_lossy().into_owned());
                }
            }
            runners_list
        },
        Err(e) => return Err(format!("No se pudo leer la carpeta de runners: {}", e)),
    };

    if runners.is_empty() {
        println!("{}", "No hay runners instalados para eliminar.".yellow());
        return Ok(());
    }

    let runner_to_delete = Select::new("Selecciona un runner para eliminar:", runners)
        .prompt()
        .map_err(|e| format!("Selección cancelada: {}", e))?;

    let confirm = Confirm::new(&format!("¿Seguro que quieres eliminar '{}'?", runner_to_delete))
        .with_default(false)
        .prompt()
        .map_err(|e| format!("Confirmación cancelada: {}", e))?;

    if confirm {
        let path_to_delete = config.runners_dir.join(&runner_to_delete);
        println!("{}", format!("Eliminando {}...", path_to_delete.display()).dimmed());
        fs::remove_dir_all(&path_to_delete)
            .map_err(|e| format!("No se pudo eliminar el directorio: {}", e))?;
        println!("{}", "✅ Runner eliminado correctamente.".green());
    } else {
        println!("Operación cancelada.");
    }

    Ok(())
}


/// Descarga y descomprime la última versión de Proton-GE
fn download_latest_proton_ge(config: &Config) -> Result<(), String> {
    const API_URL: &str = "https://api.github.com/repos/GloriousEggroll/proton-ge-custom/releases/latest";

    println!("{}", "Buscando última versión de Proton-GE...".cyan());

    // 1. Crear cliente HTTP
    let client = Client::builder()
        .user_agent("LXL-Launcher") // La API de GitHub requiere un User-Agent
        .build()
        .map_err(|e| format!("Error creando cliente HTTP: {}", e))?;

    // 2. Llamar a la API de GitHub
    let release = client.get(API_URL)
        .send()
        .map_err(|e| format!("Error llamando a la API de GitHub: {}", e))?
        .json::<GithubRelease>()
        .map_err(|e| format!("Error parseando respuesta JSON: {}", e))?;

    // 3. Encontrar el asset .tar.gz
    let asset = release.assets
        .iter()
        .find(|a| a.name.ends_with(".tar.gz"))
        .ok_or("No se encontró ningún archivo .tar.gz en la última release")?;

    println!("Versión encontrada: {}", release.tag_name.green());

    // 4. Comprobar si ya existe
    let destination_dir_name = release.tag_name;
    let destination_path = config.runners_dir.join(&destination_dir_name);

    if destination_path.exists() {
        return Err(format!("El runner '{}' ya está instalado.", destination_dir_name));
    }

    // 5. Confirmar descarga
    let confirm = Confirm::new(&format!("¿Descargar '{}'?", asset.name))
        .with_default(true)
        .prompt()
        .map_err(|_| "Descarga cancelada por el usuario.".to_string())?;

    if !confirm {
        return Err("Descarga cancelada por el usuario.".to_string());
    }

    // 6. Descargar el archivo
    println!("{}", format!("Descargando desde {}...", asset.browser_download_url).dimmed());
    let mut response = client.get(&asset.browser_download_url)
        .send()
        .map_err(|e| format!("Error iniciando descarga: {}", e))?;

    let total_size = response.content_length().unwrap_or(0);
    let pb = ProgressBar::new(total_size);
    pb.set_style(ProgressStyle::default_bar()
        .template("{msg}\n{spinner:.green} [{elapsed_precise}] [{bar:40.cyan/blue}] {bytes}/{total_bytes} ({eta})")
        .unwrap()
        .progress_chars("=>-"));
    pb.set_message(format!("Descargando {}", asset.name));

    // Guardar en un archivo temporal
    let temp_file_path = config.runners_dir.join(&asset.name);
    let mut temp_file = BufWriter::new(File::create(&temp_file_path)
        .map_err(|e| format!("No se pudo crear archivo temporal: {}", e))?);

    // Envolver la respuesta en la barra de progreso
    let mut download_stream = pb.wrap_read(&mut response);
    io::copy(&mut download_stream, &mut temp_file)
        .map_err(|e| format!("Error guardando archivo: {}", e))?;

    pb.finish_with_message("✅ Descarga completada.");

    // 7. Descomprimir
    println!("{}", "Descomprimiendo runner (esto puede tardar un momento)...".cyan());
    let bar = ProgressBar::new_spinner();
    bar.set_message("Extrayendo archivos...");
    bar.enable_steady_tick(std::time::Duration::from_millis(100));

    let file = File::open(&temp_file_path).map_err(|e| format!("Error abriendo .tar.gz: {}", e))?;
    let reader = BufReader::new(file);
    let tar = GzDecoder::new(reader); // Decodifica .gz
    let mut archive = Archive::new(tar); // Lee .tar

    // --- LÓGICA DE DESCOMPRESIÓN CORREGIDA ---
    fs::create_dir_all(&destination_path)
        .map_err(|e| format!("No se pudo crear el directorio de destino: {}", e))?;

    for entry in archive.entries().map_err(|e| format!("Error leyendo entradas del tar: {}", e))? {
        let mut entry = entry.map_err(|e| format!("Error en entrada de tar: {}", e))?;
        
        let path = match entry.path() {
            Ok(p) => p,
            Err(e) => {
                eprintln!("Omitiendo entrada de tar con ruta inválida: {}", e);
                continue;
            }
        };

        let stripped_path = match path.components().next() {
            Some(first_component) => {
                match path.strip_prefix(first_component) {
                    Ok(p) => p,
                    Err(_) => &path,
                }
            },
            None => &path,
        };

        if stripped_path.as_os_str().is_empty() {
            continue;
        }

        let final_path = destination_path.join(stripped_path);
        
        if let Some(parent) = final_path.parent() {
            if !parent.exists() {
                fs::create_dir_all(parent).map_err(|e| format!("No se pudo crear subdirectorio: {}", e))?;
            }
        }
        
        if !entry.header().entry_type().is_dir() {
            if let Err(e) = entry.unpack(&final_path) {
                 eprintln!("Error al desempaquetar archivo {:?}: {}", final_path, e);
            }
        }
    }
    // --- FIN DE LA CORRECCIÓN DE DESCOMPRESIÓN ---

    bar.finish_with_message("✅ Runner descomprimido.");

    // 8. Limpieza
    fs::remove_file(&temp_file_path)
        .map_err(|e| format!("Error eliminando archivo temporal .tar.gz: {}", e))?;

    println!("{}", format!("Runner {} instalado correctamente.", destination_dir_name).green());
    Ok(())
}


// -----------------------------------------------------------------
// --- FUNCIONES DE UTILIDAD (Helpers) ---
// -----------------------------------------------------------------

/// Selector gráfico de archivo
fn select_file(prompt: &str, filter: &[&str]) -> Option<String> {
    FileDialog::new()
        .add_filter("Archivos válidos", filter)
        .set_title(prompt)
        .pick_file()
        .map(|p| p.display().to_string())
}

/// Obtiene la resolución de la pantalla principal
fn get_screen_resolution() -> String {
    if let Ok(displays) = DisplayInfo::all() {
        if let Some(display) = displays.iter().find(|d| d.is_primary) {
            return format!("{}x{}", display.width, display.height);
        }
        if let Some(display) = displays.first() {
            return format!("{}x{}", display.width, display.height);
        }
    }
    "1920x1080".to_string()
}

/// Ejecuta un comando mostrando barra de progreso y capturando logs para depuración
fn run_with_progress(mut command: Command, message: &str) -> io::Result<()> {
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;

    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();

    // --- Captura de logs para depuración ---
    let stdout_lines = Arc::new(Mutex::new(Vec::<String>::new()));
    let stderr_lines = Arc::new(Mutex::new(Vec::<String>::new()));
    
    let reader = BufReader::new(stdout);
    let err_reader = BufReader::new(stderr);

    let bar = ProgressBar::new_spinner();
    bar.set_style(
        ProgressStyle::with_template("{spinner:.green} {msg}")
            .unwrap()
            .tick_strings(&["⠋", "⠙", "⠸", "⠴", "⠦", "⠇"]),
    );
    bar.set_message(message.to_string());
    bar.enable_steady_tick(std::time::Duration::from_millis(120));

    let reader_thread = std::thread::spawn({
        let bar = bar.clone();
        let lines = stdout_lines.clone(); 
        move || {
            for line_result in reader.lines() { 
                if let Ok(line) = line_result {
                    if line.contains("Executing") || line.contains("Installing") {
                        bar.set_message(format!("🔧 {}", line.trim()));
                    }
                    lines.lock().unwrap().push(line); // Guardar línea
                }
            }
        }
    });

    let err_thread = std::thread::spawn({
        let bar = bar.clone();
        let lines = stderr_lines.clone(); 
        move || {
            for line_result in err_reader.lines() { 
                if let Ok(line) = line_result {
                    if line.contains("Executing") || line.contains("Installing") {
                        bar.set_message(format!("🔧 {}", line.trim()));
                    }
                    lines.lock().unwrap().push(line); // Guardar línea
                }
            }
        }
    });

    let status = child.wait()?;
    reader_thread.join().ok();
    err_thread.join().ok();
    bar.finish_with_message("✅ Proceso completado.");

    // --- Imprimir logs si el comando falla ---
    if !status.success() {
        eprintln!("{}\n", "⚠️  Comando finalizó con errores.".red().bold());

        let errs = stderr_lines.lock().unwrap();
        if !errs.is_empty() {
            eprintln!("{}", "--- Últimos mensajes de error (stderr): ---".yellow());
            errs.iter().rev().take(20).rev().for_each(|line| {
                eprintln!("{}", line.dimmed());
            });
            eprintln!("-------------------------------------------");
        
        } else {
            let outs = stdout_lines.lock().unwrap();
             if !outs.is_empty() {
                eprintln!("{}", "--- Últimos mensajes de salida (stdout): ---".yellow());
                outs.iter().rev().take(20).rev().for_each(|line| {
                    eprintln!("{}", line.dimmed());
                });
                eprintln!("--------------------------------------------");
            } else {
                 eprintln!("{}", "(No se capturó ninguna salida de log)".dimmed());
            }
        }
    }
    
    // Devolvemos Ok solo si el status fue exitoso,
    // sino, devolvemos un error para que la lógica de 'add_game' pueda manejarlo.
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::new(io::ErrorKind::Other, "El subproceso falló"))
    }
}

/// Configura o reutiliza un prefix base con librerías comunes (SOLO PARA WINE SYSTEM)
fn ensure_base_prefix(config: &Config) -> Result<(), String> {
    let base_prefix = config.lxl_home.join("base_prefix");

    if base_prefix.exists() {
        println!("{}", "🧩 Prefix base ya configurado. Se reutilizará.".dimmed());
        return Ok(());
    }

    println!("{}", "🧩 Creando prefix base (para Wine System) con librerías comunes...".cyan());
    fs::create_dir_all(&base_prefix).map_err(|e| format!("No se pudo crear base_prefix: {}", e))?;

    let libs = vec![
        "corefonts",
        "vcrun2010",
        "vcrun2013",
        "vcrun2019",
        "dotnet48",
        "dxvk",
        "d3dcompiler_47",
        "d3dx9",
        "xact",
        "mf",
        "dinput8",
    ];

    let cmd_str = format!(
        "WINEPREFIX={} winetricks -q {}",
        base_prefix.display(),
        libs.join(" ")
    );

    println!("{}", "⏳ Instalando librerías comunes (esto puede tardar unos minutos)...".cyan());

    let mut cmd = Command::new("bash");
    cmd.arg("-c").arg(cmd_str);
    
    // Usamos run_with_progress, que ahora devolverá un Error si winetricks falla
    run_with_progress(cmd, "Instalando librerías comunes...")
        .map_err(|e| format!("Error ejecutando winetricks: {}", e))?;

    println!(
        "{}",
        format!("✅ Prefix base creado exitosamente en '{}'.", base_prefix.display()).green()
    );
    Ok(())
}

/// Clona el prefix base para un nuevo juego (SOLO PARA WINE SYSTEM)
fn clone_base_prefix(config: &Config, game_prefix: &Path) -> io::Result<()> {
    let base_prefix = config.lxl_home.join("base_prefix");

    if !base_prefix.exists() {
        println!("{}", "⚠️ Prefix base no existe, creando desde cero.".yellow());
        // Usamos ? para propagar el error si ensure_base_prefix falla
        ensure_base_prefix(config).map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;
    }

    println!("{}", "🌀 Clonando prefix base...".cyan());
    fs::create_dir_all(game_prefix)?;

    let bar = ProgressBar::new_spinner();
    bar.set_style(
        ProgressStyle::with_template("{spinner:.cyan} {msg}")
            .unwrap()
            .tick_strings(&["⠋", "⠙", "⠸", "ⴀ", "⠦", "⠇"]),
    );
    bar.set_message("Copiando datos del prefix base...");
    bar.enable_steady_tick(std::time::Duration::from_millis(100));

    let status = Command::new("cp")
        .args(["-a", base_prefix.to_str().unwrap(), game_prefix.to_str().unwrap()])
        .status()?;

    bar.finish_with_message("✅ Prefix clonado.");
    if !status.success() {
        // Devolvemos un error si cp falla
        return Err(io::Error::new(io::ErrorKind::Other, "Error al clonar prefix base con cp"));
    }

    Ok(())
}