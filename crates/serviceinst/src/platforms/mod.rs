//! Platform-specific service backends.

pub mod linux;
pub mod macos;
pub mod windows;

use crate::model::{Result, ServiceConfig, ServiceDefinition, ServiceInstError};
use std::path::{Path, PathBuf};

/// Detect the current platform.
pub fn current_platform() -> &'static str {
    if cfg!(target_os = "linux") {
        "linux"
    } else if cfg!(target_os = "macos") {
        "osx"
    } else if cfg!(target_os = "windows") {
        "win"
    } else {
        "unknown"
    }
}

/// Build the shell command that activates a conda/pixi environment then runs the service.
pub fn activation_wrapper(prefix: &str, command: &[String]) -> String {
    let cmd_str: Vec<&str> = command.iter().map(|s| s.as_str()).collect();
    // Try conda first, fall back to pixi
    format!(
        r#"eval "$(conda shell.bash hook 2>/dev/null || pixi shell-hook -e default 2>/dev/null || true)" && conda activate {prefix} 2>/dev/null || true && exec {cmd}"#,
        prefix = prefix,
        cmd = cmd_str.join(" "),
    )
}

/// Find all `*.json` service definition files in `$prefix/services/`.
pub fn find_service_configs(prefix: &Path) -> Vec<PathBuf> {
    let svc_dir = prefix.join("services");
    if !svc_dir.is_dir() {
        return Vec::new();
    }
    let mut files: Vec<PathBuf> = std::fs::read_dir(&svc_dir)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().map(|e| e == "json").unwrap_or(false))
        .collect();
    files.sort();
    files
}

/// Install all services from configs found in `$prefix/services/`, or from a specific file.
pub fn install_services(
    prefix: &str,
    config_path: Option<&Path>,
    env_name: Option<&str>,
) -> Result<Vec<PathBuf>> {
    let configs = match config_path {
        Some(p) => vec![p.to_path_buf()],
        None => find_service_configs(Path::new(prefix)),
    };

    let mut created = Vec::new();
    for cfg_path in &configs {
        log::info!("Processing service definition: {}", cfg_path.display());
        let config = ServiceConfig::from_file(cfg_path)?;

        for svc in &config.services {
            let resolved = svc.resolve_placeholders(prefix, env_name);
            log::info!("Installing service: {}", resolved.name);

            let path = install_one(prefix, &resolved)?;
            log::info!("Created: {}", path.display());
            created.push(path);
        }
    }
    Ok(created)
}

/// Uninstall all services from configs found in `$prefix/services/`, or from a specific file.
pub fn uninstall_services(
    prefix: &str,
    config_path: Option<&Path>,
    env_name: Option<&str>,
) -> Result<()> {
    let configs = match config_path {
        Some(p) => vec![p.to_path_buf()],
        None => find_service_configs(Path::new(prefix)),
    };

    for cfg_path in &configs {
        log::info!("Removing services from: {}", cfg_path.display());
        let config = ServiceConfig::from_file(cfg_path)?;

        for svc in &config.services {
            let resolved = svc.resolve_placeholders(prefix, env_name);
            log::info!("Uninstalling service: {}", resolved.name);
            uninstall_one(&resolved)?;
        }
    }
    Ok(())
}

/// Generate the service file content for the current platform (dry-run).
pub fn generate_one(prefix: &str, service: &ServiceDefinition) -> Result<String> {
    let plat = current_platform();
    match plat {
        "linux" => Ok(linux::generate_unit(prefix, service)),
        "osx" => Ok(macos::generate_plist(prefix, service)),
        "win" => Ok(windows::generate_task_xml(prefix, service)),
        _ => Err(ServiceInstError::Platform(format!(
            "Unsupported platform: {plat}"
        ))),
    }
}

/// Install a single service on the current platform.
fn install_one(prefix: &str, service: &ServiceDefinition) -> Result<PathBuf> {
    let plat = current_platform();
    match plat {
        "linux" => linux::install(prefix, service),
        "osx" => macos::install(prefix, service),
        "win" => windows::install(prefix, service),
        _ => Err(ServiceInstError::Platform(format!(
            "Unsupported platform: {plat}"
        ))),
    }
}

/// Uninstall a single service on the current platform.
fn uninstall_one(service: &ServiceDefinition) -> Result<()> {
    let plat = current_platform();
    match plat {
        "linux" => linux::uninstall(service),
        "osx" => macos::uninstall(service),
        "win" => windows::uninstall(service),
        _ => Err(ServiceInstError::Platform(format!(
            "Unsupported platform: {plat}"
        ))),
    }
}
