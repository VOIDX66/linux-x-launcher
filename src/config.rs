use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};

/// Estructura de configuración general de LXL
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub lxl_home: PathBuf,
    pub games_db: PathBuf,
    pub prefixes_dir: PathBuf,
    pub logs_dir: PathBuf,
    pub default_prefix: String,
}

impl Config {
    /// Carga la configuración desde ~/lxl/config.json
    pub fn load() -> Self {
        let home_dir = dirs::home_dir().expect("No se pudo obtener el directorio HOME");
        let config_path = home_dir.join("lxl/config.json");

        if config_path.exists() {
            let content = fs::read_to_string(&config_path)
                .expect("No se pudo leer el archivo de configuración");
            serde_json::from_str(&content).unwrap_or_else(|_| Self::default())
        } else {
            let config = Self::default();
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

    /// Retorna la configuración por defecto
    pub fn default() -> Self {
        let home_dir = dirs::home_dir().expect("No se pudo obtener el directorio HOME");
        let lxl_home = home_dir.join("lxl");

        Self {
            lxl_home: lxl_home.clone(),
            games_db: lxl_home.join("games.json"),
            prefixes_dir: lxl_home.join("prefixes"),
            logs_dir: lxl_home.join("logs"),
            default_prefix: "x64".to_string(),
        }
    }
}
