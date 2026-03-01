//! CLI for serviceinst: cross-platform service installer.
//!
//! Usage:
//!   serviceinst install [--prefix PATH] [--config FILE]
//!   serviceinst uninstall [--prefix PATH] [--config FILE]
//!   serviceinst generate --config FILE [--prefix PATH]
//!   serviceinst validate FILE

use clap::{Parser, Subcommand};
use serviceinst::model::ServiceConfig;
use serviceinst::platforms;
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "serviceinst",
    about = "Cross-platform service installer: systemd, launchd, Windows scheduled tasks",
    version
)]
struct Cli {
    /// Enable verbose logging
    #[arg(short, long, global = true)]
    verbose: bool,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Install services from a config or prefix
    Install {
        /// Conda/pixi prefix path (defaults to $CONDA_PREFIX or $PIXI_PROJECT_ROOT)
        #[arg(long)]
        prefix: Option<String>,
        /// Specific service JSON file
        #[arg(long)]
        config: Option<PathBuf>,
    },

    /// Uninstall services
    Uninstall {
        /// Conda/pixi prefix path
        #[arg(long)]
        prefix: Option<String>,
        /// Specific service JSON file
        #[arg(long)]
        config: Option<PathBuf>,
    },

    /// Generate service files without installing (dry-run)
    Generate {
        /// Service JSON file
        #[arg(long)]
        config: PathBuf,
        /// Prefix path for placeholder resolution
        #[arg(long)]
        prefix: Option<String>,
    },

    /// Validate a service JSON file
    Validate {
        /// Path to service JSON file
        file: PathBuf,
    },
}

fn default_prefix() -> String {
    std::env::var("CONDA_PREFIX")
        .or_else(|_| std::env::var("PIXI_PROJECT_ROOT"))
        .unwrap_or_else(|_| {
            std::env::current_dir()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|_| ".".into())
        })
}

fn main() {
    let cli = Cli::parse();

    env_logger::Builder::new()
        .filter_level(if cli.verbose {
            log::LevelFilter::Debug
        } else {
            log::LevelFilter::Info
        })
        .format_timestamp(None)
        .init();

    let result = match cli.command {
        Commands::Install { prefix, config } => cmd_install(prefix, config),
        Commands::Uninstall { prefix, config } => cmd_uninstall(prefix, config),
        Commands::Generate { config, prefix } => cmd_generate(config, prefix),
        Commands::Validate { file } => cmd_validate(file),
    };

    if let Err(e) = result {
        eprintln!("Error: {e}");
        std::process::exit(1);
    }
}

fn cmd_install(
    prefix: Option<String>,
    config: Option<PathBuf>,
) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let prefix = prefix.unwrap_or_else(default_prefix);
    println!("Installing services from prefix: {prefix}");
    println!("Platform: {}", platforms::current_platform());

    let created = platforms::install_services(&prefix, config.as_deref(), None)?;
    for p in &created {
        println!("  Created: {}", p.display());
    }
    println!("Done. {} service(s) installed.", created.len());
    Ok(())
}

fn cmd_uninstall(
    prefix: Option<String>,
    config: Option<PathBuf>,
) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let prefix = prefix.unwrap_or_else(default_prefix);
    println!("Uninstalling services from prefix: {prefix}");

    platforms::uninstall_services(&prefix, config.as_deref(), None)?;
    println!("Done.");
    Ok(())
}

fn cmd_generate(
    config: PathBuf,
    prefix: Option<String>,
) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let prefix = prefix.unwrap_or_else(default_prefix);
    let svc_config = ServiceConfig::from_file(&config)?;

    println!("Platform: {}", platforms::current_platform());
    println!("Prefix: {prefix}");
    println!();

    for svc in &svc_config.services {
        let resolved = svc.resolve_placeholders(&prefix, None);
        let content = platforms::generate_one(&prefix, &resolved)?;
        println!("# {} -> generated service file", svc.name);
        println!("{content}");
    }
    Ok(())
}

fn cmd_validate(file: PathBuf) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let config = ServiceConfig::from_file(&file)?;
    println!("Valid! Found {} service(s):", config.services.len());
    for svc in &config.services {
        println!("  - {}: {}", svc.name, svc.command.join(" "));
    }
    Ok(())
}
