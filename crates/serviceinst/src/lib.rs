//! # serviceinst
//!
//! Cross-platform service installer. Generates and manages:
//! - **Linux**: systemd user/system unit files
//! - **macOS**: launchd plist files (LaunchAgents / LaunchDaemons)
//! - **Windows**: Scheduled Tasks via schtasks
//!
//! Designed to be used standalone (via the `serviceinst` CLI), as a pixi task,
//! or integrated into the rattler/conda ecosystem.

pub mod model;
pub mod platforms;

pub use model::{ServiceConfig, ServiceDefinition};
pub use platforms::install_services;
pub use platforms::uninstall_services;
