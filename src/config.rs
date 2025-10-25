use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};

/// Estructura de configuración general de LXL
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub lxl_home: PathBuf,
    pub games_db: PathBuf,
    pub prefixes_dir: PathBuf,
    pub logs_dir: PathBuf,
    pub default_prefix: String, // Asegúrate que este campo esté en tu struct
    pub runners_dir: PathBuf,
}

impl Config {
    /// Carga la configuración desde ~/lxl/config.json
    pub fn load() -> Self {
        let home_dir = dirs::home_dir().expect("No se pudo obtener el directorio HOME");
        let lxl_home = home_dir.join("lxl"); // <-- Usando ~/lxl
        let config_path = lxl_home.join("config.json");

        if config_path.exists() {
            let content = fs::read_to_string(&config_path)
                .expect("No se pudo leer el archivo de configuración");
            
            // Si falla el parseo (ej. config antigua sin runners_dir), usa default
            serde_json::from_str(&content).unwrap_or_else(|_e| {
                eprintln!("Configuración desactualizada o corrupta. Recreando valores por defecto...");
                let config = Self::default_with_path(lxl_home); // Usa la misma ruta
                config.save();
                config
            })
        } else {
            // Si no existe, crea la config por defecto en esa ruta
            let config = Self::default_with_path(lxl_home);
            config.save();
            config
        }
    }

    /// Guarda la configuración actual en ~/lxl/config.json
    pub fn save(&self) {
        let config_path = self.lxl_home.join("config.json");
        if let Err(e) = fs::create_dir_all(&self.lxl_home) {
            eprintln!("Error al crear carpeta LXL: {}", e);
        }
        let json = serde_json::to_string_pretty(self).unwrap();
        if let Err(e) = fs::write(&config_path, json) {
            eprintln!("Error al guardar configuración: {}", e);
        }
    }

    /// Retorna la configuración por defecto (usando ~/lxl)
    /// Esta función ahora también CREA los directorios.
    fn default_with_path(lxl_home: PathBuf) -> Self {
        let prefixes_dir = lxl_home.join("prefixes");
        let logs_dir = lxl_home.join("logs");
        let runners_dir = lxl_home.join("runners"); // <-- Campo añadido

        // --- Creación robusta de directorios ---
        for dir in [&prefixes_dir, &logs_dir, &runners_dir].iter() {
            if let Err(e) = fs::create_dir_all(dir) {
                eprintln!("Error al crear directorio '{}': {}", dir.display(), e);
            }
        }
        // --- Fin de la creación ---

        Self {
            lxl_home: lxl_home.clone(),
            games_db: lxl_home.join("games.json"),
            prefixes_dir,
            logs_dir,
            default_prefix: "x64".to_string(), // Re-añadido desde tu original
            runners_dir, // <-- Campo añadido
        }
    }

    /// Método 'default' público que usa la ruta estándar de ~/lxl
    pub fn _default() -> Self {
        let home_dir = dirs::home_dir().expect("No se pudo obtener el directorio HOME");
        let lxl_home = home_dir.join("lxl");
        Self::default_with_path(lxl_home)
    }
}