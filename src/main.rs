mod config;
mod db;
mod game;
mod menu;

use crate::config::Config;
use std::fs;
use std::process::Command;
use colored::*;

/// Verifica si Vulkan está disponible en el sistema host.
/// Esto es crucial para que DXVK (juegos 3D) funcione.
fn check_vulkan_support() {
    println!("{}", "🔎 Verificando compatibilidad de Vulkan...".dimmed());

    // 1. Verificamos si 'vulkaninfo' está instalado.
    // Usamos 'which' para no mostrar errores feos si no existe.
    let which_status = Command::new("which")
        .arg("vulkaninfo")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();

    // Si 'which' falla, 'vulkaninfo' no está.
    if !which_status.map_or(false, |s| s.success()) {
        println!("{}", "AVISO: 'vulkaninfo' no encontrado.".yellow());
        // En Arch, vulkaninfo está en 'vulkan-tools'
        println!("{}", "Para diagnosticar problemas 3D, considera instalar 'sudo pacman -S vulkan-tools'.\n".dimmed());
        return; // No es un error fatal, simplemente no podemos verificar.
    }

    // 2. Si 'vulkaninfo' existe, lo ejecutamos.
    let vk_status = Command::new("vulkaninfo")
        .stdout(std::process::Stdio::null()) // No queremos sus miles de líneas
        .stderr(std::process::Stdio::null()) // Solo nos importa si falla
        .status();

    if vk_status.map_or(false, |s| s.success()) {
        println!("{}", "✅ Soporte de Vulkan (DXVK) detectado.".green());
    } else {
        // ¡FALLÓ! Aquí es donde estaba tu problema.
        println!("{}", "==========================================================".red());
        println!("{}", "⚠️  ¡ADVERTENCIA! ¡PROBLEMAS DE RENDIMIENTO DETECTADOS! ⚠️".red().bold());
        println!("{}", "==========================================================".red());
        println!("El comando 'vulkaninfo' falló. Esto significa que Vulkan (DXVK) no funcionará.");
        println!("Los juegos 3D (y algunos 2D) funcionarán EXTREMADAMENTE LENTOS.");
        println!("\nPara solucionarlo, instala los drivers de Vulkan de 32 y 64 bits para tu GPU (requiere 'multilib'):");
        println!("  - 🐧 AMD:     sudo pacman -S vulkan-radeon lib32-vulkan-radeon");
        println!("  - 🐧 Intel:   sudo pacman -S vulkan-intel lib32-vulkan-intel");
        println!("  - 🐧 NVIDIA:  sudo pacman -S nvidia-utils lib32-nvidia-utils");
        println!("(Y asegúrate de tener 'vulkan-icd-loader' y 'lib32-vulkan-icd-loader')");
        println!("{}", "==========================================================".red());
        println!("\nPresiona Enter para continuar (el launcher funcionará, pero se recomienda arreglar esto)...");
        let mut _input = String::new();
        std::io::stdin().read_line(&mut _input).unwrap_or_default(); // Espera al usuario
    }
}

fn main() {
    // 0️⃣ ¡NUEVO! Verificar el entorno antes de hacer nada
    check_vulkan_support();

    // 1️⃣ Cargar o crear configuración global
    let config = Config::load();

    // 2️⃣ Asegurar que las carpetas base existan
    fs::create_dir_all(&config.lxl_home).unwrap();
    fs::create_dir_all(&config.prefixes_dir).unwrap();
    fs::create_dir_all(&config.logs_dir).unwrap();

    // 3️⃣ Ejecutar el menú principal pasando la configuración
    menu::main_menu(&config);
}