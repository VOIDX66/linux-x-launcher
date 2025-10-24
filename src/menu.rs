use crate::config::Config;
use crate::db::{delete_game, load_games, save_game};
use crate::game::Game;
use colored::*;
use display_info::DisplayInfo;
use inquire::{Confirm, Select, Text};
use indicatif::{ProgressBar, ProgressStyle};
use rfd::FileDialog;
use std::fs;
use std::io::{self, BufRead, BufReader};
use std::path::Path; // Asegúrate que este 'use' esté presente
use std::process::{Command, Stdio};

/// Menú principal del launcher
pub fn main_menu(config: &Config) {
    loop {
        let options = vec![
            "➕ Añadir juego",
            "🎮 Biblioteca de juegos",
            "⚙️  Configuración",
            "🚪 Salir",
        ];

        match Select::new("Selecciona una opción:", options).prompt() {
            Ok(choice) => match choice {
                "➕ Añadir juego" => add_game(config),
                "🎮 Biblioteca de juegos" => show_library(config),
                "⚙️  Configuración" => config_menu(config),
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

/// Ejecuta un comando mostrando barra de progreso y leyendo stdout/stderr
fn run_with_progress(mut command: Command, message: &str) -> io::Result<()> {
    // ... (Esta función no cambia)
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;

    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();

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
        move || {
            for line in reader.lines().flatten() {
                if line.contains("Executing") || line.contains("Installing") {
                    bar.set_message(format!("🔧 {}", line.trim()));
                }
            }
        }
    });

    let err_thread = std::thread::spawn({
        let bar = bar.clone();
        move || {
            for line in err_reader.lines().flatten() {
                if line.contains("Executing") || line.contains("Installing") {
                    bar.set_message(format!("🔧 {}", line.trim()));
                }
            }
        }
    });

    let status = child.wait()?;
    reader_thread.join().ok();
    err_thread.join().ok();
    bar.finish_with_message("✅ Proceso completado.");

    if !status.success() {
        eprintln!("⚠️  Comando finalizó con errores.");
    }

    Ok(())
}

/// Configura o reutiliza un prefix base con librerías comunes
fn ensure_base_prefix(config: &Config) -> Result<(), String> {
    // ... (Esta función no cambia)
    let base_prefix = config.lxl_home.join("base_prefix");

    if base_prefix.exists() {
        println!("{}", "🧩 Prefix base ya configurado. Se reutilizará.".dimmed());
        return Ok(());
    }

    println!("{}", "🧩 Creando prefix base con librerías comunes...".cyan());
    fs::create_dir_all(&base_prefix).map_err(|e| format!("No se pudo crear base_prefix: {}", e))?;

    let libs = vec![
        // --- Fuentes ---
        "corefonts", // Esenciales
        // "allfonts", // Alternativa mucho más pesada si corefonts no basta

        // --- Runtimes C++ (Muy importantes) ---
        "vcrun2010",
        "vcrun2013",
        "vcrun2019", // Esta (o vcrun2022) suele cubrir 2015, 2017, 2019, 2022

        // --- Runtimes .NET (Para launchers y juegos que lo usan) ---
        "dotnet48", // Es grande, pero cubre 4.0, 4.5, 4.6, 4.7, etc.

        // --- Gráficos y DX ---
        "dxvk",             // DX9/10/11 -> Vulkan (Esencial)
        "d3dcompiler_47",   // Compilador de shaders
        "d3dx9",            // Componentes comunes de DirectX 9
        // "vkd3d",         // Opcional: Para DX12 -> Vulkan

        // --- Audio y Media ---
        "xact", // Audio
        "mf",   // Media Foundation (para videos/cinemáticas modernos)
        // "quartz", // Codecs de video más antiguos

        // --- Input ---
        "dinput8", // Input
    ];

    let cmd_str = format!(
        "WINEPREFIX={} winetricks -q {}",
        base_prefix.display(),
        libs.join(" ")
    );

    println!("{}", "⏳ Instalando librerías comunes (esto puede tardar unos minutos)...".cyan());

    let mut cmd = Command::new("bash");
    cmd.arg("-c").arg(cmd_str);
    
    run_with_progress(cmd, "Instalando librerías comunes...")
        .map_err(|e| format!("Error ejecutando winetricks: {}", e))?;

    println!(
        "{}",
        format!("✅ Prefix base creado exitosamente en '{}'.", base_prefix.display()).green()
    );
    Ok(())
}

/// Clona el prefix base para un nuevo juego
fn clone_base_prefix(config: &Config, game_prefix: &Path) -> io::Result<()> {
    // ... (Esta función no cambia)
    let base_prefix = config.lxl_home.join("base_prefix");

    if !base_prefix.exists() {
        println!("{}", "⚠️ Prefix base no existe, creando desde cero.".yellow());
        ensure_base_prefix(config).unwrap_or_default();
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
        eprintln!("Error al clonar prefix base con cp.");
    }

    Ok(())
}

/// Añadir un nuevo juego
fn add_game(config: &Config) {
    // ... (Esta función no cambia)
    let name = Text::new("Nombre del juego:").prompt().unwrap();
    let default_prefix = config.prefixes_dir.join(&name);

    if let Err(e) = ensure_base_prefix(config) {
        eprintln!("{}", e);
    }

    if let Err(e) = clone_base_prefix(config, &default_prefix) {
        eprintln!("Error al clonar prefix base: {}", e);
    }

    println!("📦 Prefix creado en: {}", default_prefix.display());

    let installer_mode =
        Confirm::new("¿Deseas registrar primero un instalador (.exe)?").prompt().unwrap();

    let executable_path = if installer_mode {
        let installer = select_file("Selecciona el instalador (.exe)", &["exe"]);
        if installer.is_none() {
            eprintln!("No se seleccionó instalador. Operación cancelada.");
            return;
        }

        let installer_path = installer.unwrap();

        println!("{}", "Ejecutando instalador con Wine...".cyan());

        let mut cmd = Command::new("wine");
        cmd.env("WINEPREFIX", &default_prefix)
            .arg(&installer_path);
        
        if let Err(e) = run_with_progress(cmd, "Instalando juego...") {
            eprintln!("Error al ejecutar Wine: {}", e);
        }

        println!("Selecciona ahora el ejecutable del juego ya instalado:");
        select_file("Selecciona el ejecutable del juego", &["exe"])
    } else {
        select_file("Selecciona el ejecutable principal (.exe)", &["exe"])
    };

    if executable_path.is_none() {
        eprintln!("No se seleccionó ningún ejecutable. Operación cancelada.");
        return;
    }

    let executable_path = executable_path.unwrap();

    let description = Text::new("Descripción (opcional):")
        .with_placeholder("Ej: Shooter clásico de 2007")
        .prompt_skippable()
        .unwrap();

    let tags_input = Text::new("Etiquetas (separadas por coma, opcional):")
        .with_placeholder("Ej: acción, fps, clásico")
        .prompt_skippable()
        .unwrap();

    let tags = tags_input.map(|t| {
        t.split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
    });

    let game = Game::new(
        name.clone(),
        default_prefix.display().to_string(),
        executable_path.clone(),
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
        format!("Juego '{}' agregado correctamente (prefix '{}').", name, default_prefix.display())
            .green()
    );
}

/// Biblioteca de juegos
fn show_library(config: &Config) {
    // ... (Esta función no cambia)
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
    // ... (Esta función no cambia)
    println!("\n=== ⚙️ Configuración ===");
    println!("Ruta base de LXL: {}", config.lxl_home.display());
    println!("Carpeta de prefixes: {}", config.prefixes_dir.display());
    println!("Base de datos: {}", config.games_db.display());
    println!("Carpeta de logs: {}", config.logs_dir.display());
    println!("\n(Opcional) En el futuro aquí podrás editar rutas o resetear configuración.\n");

    let _ = Confirm::new("¿Volver al menú principal?").prompt();
}

// -----------------------------------------------------------------
// --- FUNCIÓN 'game_menu' CORREGIDA ---
// -----------------------------------------------------------------

/// Acciones por juego
fn game_menu(config: &Config, game: Game) {
    loop {
        println!("\n=== 🎮 {} ===", game.name);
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
                
                // 1. OBTENER RESOLUCIÓN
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
                
                // --- ¡INICIO DE LA CORRECCIÓN! ---

                // 3. OBTENER DIRECTORIO Y NOMBRE DE ARCHIVO
                let exe_path = Path::new(&game.executable_path);
                
                // Obtenemos el directorio padre (ej: .../Plants Vs Zombies/)
                let exe_dir = match exe_path.parent() {
                    Some(dir) => dir,
                    None => {
                        eprintln!("Ruta de ejecutable inválida: {}", exe_path.display());
                        continue; // Vuelve al menú del juego
                    }
                };

                // Obtenemos solo el nombre del archivo (ej: PlantsVsZombies.exe)
                let exe_filename = match exe_path.file_name() {
                    Some(name) => name,
                    None => {
                        eprintln!("Ruta de ejecutable inválida (sin nombre): {}", exe_path.display());
                        continue; // Vuelve al menú del juego
                    }
                };

                println!("{}", format!("Lanzando en escritorio virtual {}...", resolution).cyan());
                println!("{}", format!("Logs guardados en: {}", config.logs_dir.display()).dimmed());

                // 4. CONSTRUIR Y LANZAR COMANDO (MODO CORRECTO)
                let mut cmd = Command::new("wine");
                cmd.env("WINEPREFIX", &game.prefix_path)
                   .current_dir(exe_dir) // <-- 1. Nos movemos al directorio del .exe
                   .arg("explorer")
                   .arg(desktop_arg)
                   .arg(exe_filename) // <-- 2. Pasamos solo el nombre del .exe
                   .stdout(log_file)
                   .stderr(err_log_file);

                // 5. USAR SPAWN() PARA LANZAR EN BACKGROUND
                match cmd.spawn() {
                    Ok(_) => println!("{} {} {}", "✅".green(), game.name.bold(), "iniciado.".green()),
                    Err(e) => eprintln!("{} {}", "❌ Error al lanzar el juego:".red(), e),
                }
                // --- FIN DE LA CORRECCIÓN ---
            }
            "🔧 Abrir winecfg (Configuración)" => { 
                println!("{}", format!("🔧 Abriendo winecfg para '{}'...", game.name).cyan());
                
                let status = Command::new("winecfg")
                    .env("WINEPREFIX", &game.prefix_path)
                    .stdout(Stdio::null()) 
                    .stderr(Stdio::null())
                    .status(); 

                match status {
                    Ok(_) => {
                        println!("{}", "✅ winecfg cerrado.".dimmed());
                    }
                    Err(e) => {
                        eprintln!("{}", format!("❌ Error al ejecutar winecfg: {}", e).red());
                        eprintln!("{}", "Asegúrate de que 'wine' esté instalado y en tu PATH.".dimmed());
                    }
                }
            }
            "🗑️  Eliminar juego" => {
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