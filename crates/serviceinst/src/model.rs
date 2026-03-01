//! Service definition model — deserialized from JSON config files.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum ServiceInstError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON parse error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Validation error: {0}")]
    Validation(String),
    #[error("Platform error: {0}")]
    Platform(String),
    #[error("Command failed: {cmd} (exit code {code:?}): {stderr}")]
    CommandFailed {
        cmd: String,
        code: Option<i32>,
        stderr: String,
    },
}

pub type Result<T> = std::result::Result<T, ServiceInstError>;

// ── Top-level config ──────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceConfig {
    pub schema_version: u32,
    #[serde(default)]
    pub package_name: String,
    pub services: Vec<ServiceDefinition>,
}

impl ServiceConfig {
    /// Load from a JSON file path.
    pub fn from_file(path: &Path) -> Result<Self> {
        let content = std::fs::read_to_string(path)?;
        let config: Self = serde_json::from_str(&content)?;
        config.validate()?;
        Ok(config)
    }

    /// Load from a JSON string.
    pub fn from_json(json: &str) -> Result<Self> {
        let config: Self = serde_json::from_str(json)?;
        config.validate()?;
        Ok(config)
    }

    fn validate(&self) -> Result<()> {
        if self.schema_version != 1 {
            return Err(ServiceInstError::Validation(format!(
                "Unsupported schema_version: {}",
                self.schema_version
            )));
        }
        if self.services.is_empty() {
            return Err(ServiceInstError::Validation(
                "At least one service is required".into(),
            ));
        }
        for svc in &self.services {
            svc.validate()?;
        }
        Ok(())
    }
}

// ── Service definition ────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceDefinition {
    pub name: String,
    pub command: Vec<String>,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub working_directory: Option<String>,
    #[serde(default = "default_true")]
    pub activate_environment: bool,
    #[serde(default = "default_scope")]
    pub scope: Scope,
    #[serde(default = "default_restart_policy")]
    pub restart_policy: RestartPolicy,
    #[serde(default = "default_restart_delay")]
    pub restart_delay_seconds: u32,
    #[serde(default)]
    pub start_on_install: bool,
    #[serde(default = "default_true")]
    pub enable_on_install: bool,
    #[serde(default)]
    pub environment: HashMap<String, String>,
    #[serde(default)]
    pub log_to_file: bool,
    #[serde(default)]
    pub linux: LinuxOptions,
    #[serde(default)]
    pub osx: MacOSOptions,
    #[serde(default)]
    pub win: WindowsOptions,
}

impl ServiceDefinition {
    fn validate(&self) -> Result<()> {
        if self.name.is_empty() {
            return Err(ServiceInstError::Validation(
                "Service name cannot be empty".into(),
            ));
        }
        // Must start with letter, contain only alphanum, dots, hyphens, underscores
        let first = self.name.chars().next().unwrap();
        if !first.is_ascii_alphabetic() {
            return Err(ServiceInstError::Validation(format!(
                "Service name must start with a letter: '{}'",
                self.name
            )));
        }
        if !self
            .name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_')
        {
            return Err(ServiceInstError::Validation(format!(
                "Service name contains invalid characters: '{}'",
                self.name
            )));
        }
        if self.command.is_empty() {
            return Err(ServiceInstError::Validation(
                "Service command cannot be empty".into(),
            ));
        }
        Ok(())
    }

    /// Resolve `{{ PREFIX }}` and `{{ ENV_NAME }}` placeholders in all string fields.
    pub fn resolve_placeholders(&self, prefix: &str, env_name: Option<&str>) -> Self {
        let inferred_env = env_name
            .map(|s| s.to_string())
            .unwrap_or_else(|| {
                Path::new(prefix)
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default()
            });

        let sub = |s: &str| -> String {
            s.replace("{{ PREFIX }}", prefix)
                .replace("{{PREFIX}}", prefix)
                .replace("{{ ENV_NAME }}", &inferred_env)
                .replace("{{ENV_NAME}}", &inferred_env)
        };

        ServiceDefinition {
            name: self.name.clone(),
            command: self.command.iter().map(|c| sub(c)).collect(),
            description: self.description.clone(),
            working_directory: self.working_directory.as_ref().map(|w| sub(w)),
            activate_environment: self.activate_environment,
            scope: self.scope.clone(),
            restart_policy: self.restart_policy.clone(),
            restart_delay_seconds: self.restart_delay_seconds,
            start_on_install: self.start_on_install,
            enable_on_install: self.enable_on_install,
            environment: self.environment.iter().map(|(k, v)| (k.clone(), sub(v))).collect(),
            log_to_file: self.log_to_file,
            linux: self.linux.clone(),
            osx: self.osx.clone(),
            win: self.win.clone(),
        }
    }
}

// ── Platform-specific options ─────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    User,
    System,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum RestartPolicy {
    No,
    Always,
    OnFailure,
    OnAbnormal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LinuxOptions {
    #[serde(default = "default_service_type")]
    pub service_type: String,
    #[serde(default = "default_after")]
    pub after: Vec<String>,
    #[serde(default = "default_wanted_by")]
    pub wanted_by: String,
    #[serde(default)]
    pub extra_unit_config: HashMap<String, String>,
    #[serde(default)]
    pub extra_service_config: HashMap<String, String>,
}

impl Default for LinuxOptions {
    fn default() -> Self {
        Self {
            service_type: "exec".into(),
            after: vec!["network-online.target".into()],
            wanted_by: "default.target".into(),
            extra_unit_config: HashMap::new(),
            extra_service_config: HashMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MacOSOptions {
    #[serde(default = "default_true")]
    pub keep_alive: bool,
    #[serde(default = "default_true")]
    pub run_at_load: bool,
    #[serde(default = "default_throttle")]
    pub throttle_interval: u32,
    #[serde(default)]
    pub extra_plist_keys: HashMap<String, serde_json::Value>,
}

impl Default for MacOSOptions {
    fn default() -> Self {
        Self {
            keep_alive: true,
            run_at_load: true,
            throttle_interval: 10,
            extra_plist_keys: HashMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowsOptions {
    #[serde(default = "default_win_type")]
    pub task_type: String,
    #[serde(default = "default_trigger")]
    pub trigger: String,
    #[serde(default = "default_run_level")]
    pub run_level: String,
}

impl Default for WindowsOptions {
    fn default() -> Self {
        Self {
            task_type: "scheduled_task".into(),
            trigger: "at_logon".into(),
            run_level: "limited".into(),
        }
    }
}

// ── Defaults ──────────────────────────────────────────────────

fn default_true() -> bool {
    true
}
fn default_scope() -> Scope {
    Scope::User
}
fn default_restart_policy() -> RestartPolicy {
    RestartPolicy::OnFailure
}
fn default_restart_delay() -> u32 {
    5
}
fn default_service_type() -> String {
    "exec".into()
}
fn default_after() -> Vec<String> {
    vec!["network-online.target".into()]
}
fn default_wanted_by() -> String {
    "default.target".into()
}
fn default_throttle() -> u32 {
    10
}
fn default_win_type() -> String {
    "scheduled_task".into()
}
fn default_trigger() -> String {
    "at_logon".into()
}
fn default_run_level() -> String {
    "limited".into()
}

// ── Tests ─────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_minimal_config() {
        let json = r#"{
            "schema_version": 1,
            "services": [{
                "name": "test-svc",
                "command": ["echo", "hello"]
            }]
        }"#;
        let config = ServiceConfig::from_json(json).unwrap();
        assert_eq!(config.services.len(), 1);
        assert_eq!(config.services[0].name, "test-svc");
        assert!(config.services[0].activate_environment);
        assert_eq!(config.services[0].scope, Scope::User);
        assert_eq!(config.services[0].restart_policy, RestartPolicy::OnFailure);
    }

    #[test]
    fn test_parse_full_config() {
        let json = r#"{
            "schema_version": 1,
            "package_name": "my-pkg",
            "services": [{
                "name": "my-worker",
                "command": ["{{ PREFIX }}/bin/python", "-m", "worker"],
                "description": "My worker",
                "working_directory": "{{ PREFIX }}",
                "activate_environment": true,
                "scope": "user",
                "restart_policy": "always",
                "restart_delay_seconds": 10,
                "start_on_install": true,
                "enable_on_install": true,
                "environment": {"FOO": "{{ PREFIX }}/data"},
                "log_to_file": true,
                "linux": {
                    "service_type": "exec",
                    "after": ["network-online.target"],
                    "wanted_by": "default.target",
                    "extra_service_config": {"MemoryMax": "4G"}
                },
                "osx": {
                    "keep_alive": true,
                    "run_at_load": false,
                    "throttle_interval": 30
                },
                "win": {
                    "task_type": "scheduled_task",
                    "trigger": "at_logon"
                }
            }]
        }"#;
        let config = ServiceConfig::from_json(json).unwrap();
        let svc = &config.services[0];
        assert_eq!(svc.restart_delay_seconds, 10);
        assert_eq!(svc.restart_policy, RestartPolicy::Always);
        assert!(svc.start_on_install);
        assert_eq!(svc.linux.extra_service_config.get("MemoryMax").unwrap(), "4G");
        assert!(!svc.osx.run_at_load);
        assert_eq!(svc.osx.throttle_interval, 30);
    }

    #[test]
    fn test_resolve_placeholders() {
        let json = r#"{
            "schema_version": 1,
            "services": [{
                "name": "test",
                "command": ["{{ PREFIX }}/bin/python", "-m", "app"],
                "working_directory": "{{ PREFIX }}/data",
                "environment": {"DATA": "{{ PREFIX }}/var", "NAME": "{{ ENV_NAME }}"}
            }]
        }"#;
        let config = ServiceConfig::from_json(json).unwrap();
        let resolved = config.services[0].resolve_placeholders("/opt/conda/envs/ml", Some("ml"));

        assert_eq!(resolved.command, vec!["/opt/conda/envs/ml/bin/python", "-m", "app"]);
        assert_eq!(resolved.working_directory.unwrap(), "/opt/conda/envs/ml/data");
        assert_eq!(resolved.environment.get("DATA").unwrap(), "/opt/conda/envs/ml/var");
        assert_eq!(resolved.environment.get("NAME").unwrap(), "ml");
    }

    #[test]
    fn test_resolve_infers_env_name() {
        let json = r#"{
            "schema_version": 1,
            "services": [{
                "name": "test",
                "command": ["echo", "{{ ENV_NAME }}"]
            }]
        }"#;
        let config = ServiceConfig::from_json(json).unwrap();
        let resolved = config.services[0].resolve_placeholders("/opt/conda/envs/myenv", None);
        assert_eq!(resolved.command[1], "myenv");
    }

    #[test]
    fn test_invalid_name_rejected() {
        let json = r#"{
            "schema_version": 1,
            "services": [{"name": "123bad", "command": ["echo"]}]
        }"#;
        let result = ServiceConfig::from_json(json);
        assert!(result.is_err());
    }

    #[test]
    fn test_empty_command_rejected() {
        let json = r#"{
            "schema_version": 1,
            "services": [{"name": "test", "command": []}]
        }"#;
        let result = ServiceConfig::from_json(json);
        assert!(result.is_err());
    }

    #[test]
    fn test_bad_schema_version() {
        let json = r#"{"schema_version": 99, "services": [{"name": "x", "command": ["y"]}]}"#;
        let result = ServiceConfig::from_json(json);
        assert!(result.is_err());
    }

    #[test]
    fn test_multi_service_config() {
        let json = r#"{
            "schema_version": 1,
            "services": [
                {"name": "api", "command": ["gunicorn", "app"]},
                {"name": "worker", "command": ["celery", "worker"]}
            ]
        }"#;
        let config = ServiceConfig::from_json(json).unwrap();
        assert_eq!(config.services.len(), 2);
        assert_eq!(config.services[0].name, "api");
        assert_eq!(config.services[1].name, "worker");
    }
}
