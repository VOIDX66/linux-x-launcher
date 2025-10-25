use serde::{Deserialize, Serialize};
use std::fmt;

/// Representa un juego instalado o configurado por el usuario
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Game {
    pub name: String,
    pub prefix_path: String,
    pub executable_path: String,
    pub runner: String, // <-- CAMPO AÑADIDO
    pub description: Option<String>,
    pub tags: Option<Vec<String>>,
}

impl Game {
    /// Crea un nuevo juego
    pub fn new(
        name: String,
        prefix_path: String,
        executable_path: String,
        runner: String, // <-- ESTA ES LA FIRMA CORRECTA (6 argumentos)
        description: Option<String>,
        tags: Option<Vec<String>>,
    ) -> Self {
        Self {
            name,
            prefix_path,
            executable_path,
            runner, // <-- ESTA ES LA FIRMA CORRECTA
            description,
            tags,
        }
    }

    /// Retorna una vista legible del juego
    pub fn display(&self) -> String {
        let tags = match &self.tags {
            Some(tags) => tags.join(", "),
            None => "sin etiquetas".to_string(),
        };

        let desc = self
            .description
            .clone()
            .unwrap_or_else(|| "sin descripción".to_string());

        format!(
            "\n🎮 {}\n⚙️ Runner: {}\n📦 Prefix: {}\n▶️ Ejecutable: {}\n📝 Descripción: {}\n🏷️ Etiquetas: {}\n",
            self.name, self.runner, self.prefix_path, self.executable_path, desc, tags
        )
    }

    /// Valida que las rutas y datos mínimos estén correctos
    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("El nombre del juego no puede estar vacío.".into());
        }

        if self.prefix_path.trim().is_empty() {
            return Err("El path del prefix no puede estar vacío.".into());
        }

        if self.executable_path.trim().is_empty() {
            return Err("El path del ejecutable no puede estar vacío.".into());
        }

        if self.runner.trim().is_empty() {
            return Err("El runner no puede estar vacío (debe ser 'system' o un nombre de Proton).".into());
        }

        Ok(())
    }
}

impl fmt::Display for Game {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.display())
    }
}