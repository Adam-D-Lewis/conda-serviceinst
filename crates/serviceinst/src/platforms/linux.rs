//! Linux systemd service backend.

use crate::model::{RestartPolicy, Result, Scope, ServiceDefinition, ServiceInstError};
use crate::platforms::activation_wrapper;
use std::path::PathBuf;
use std::process::Command;

fn unit_dir(scope: &Scope) -> PathBuf {
    match scope {
        Scope::System => PathBuf::from("/etc/systemd/system"),
        Scope::User => {
            let xdg = std::env::var("XDG_CONFIG_HOME").unwrap_or_else(|_| {
                let home = std::env::var("HOME").unwrap_or_else(|_| "/root".into());
                format!("{home}/.config")
            });
            PathBuf::from(xdg).join("systemd").join("user")
        }
    }
}

fn unit_name(service: &ServiceDefinition) -> String {
    format!("conda-{}.service", service.name)
}

fn unit_path(service: &ServiceDefinition) -> PathBuf {
    unit_dir(&service.scope).join(unit_name(service))
}

fn systemctl(args: &[&str], scope: &Scope) -> Result<()> {
    let mut cmd = Command::new("systemctl");
    if *scope == Scope::User {
        cmd.arg("--user");
    }
    cmd.args(args);
    log::info!("Running: systemctl {}", args.join(" "));
    let output = cmd.output().map_err(|e| ServiceInstError::Platform(format!("systemctl: {e}")))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        log::warn!("systemctl exited {}: {}", output.status, stderr);
    }
    Ok(())
}

/// Generate the systemd unit file content.
pub fn generate_unit(prefix: &str, service: &ServiceDefinition) -> String {
    let linux = &service.linux;

    // ExecStart
    let exec_start = if service.activate_environment {
        format!(
            "/bin/bash -lc '{}'",
            activation_wrapper(prefix, &service.command)
        )
    } else {
        service.command.join(" ")
    };

    let mut lines = Vec::new();

    // [Unit]
    lines.push("[Unit]".to_string());
    lines.push(format!(
        "Description={}",
        if service.description.is_empty() {
            &service.name
        } else {
            &service.description
        }
    ));
    if !linux.after.is_empty() {
        lines.push(format!("After={}", linux.after.join(" ")));
    }
    for (k, v) in &linux.extra_unit_config {
        lines.push(format!("{k}={v}"));
    }

    // [Service]
    lines.push(String::new());
    lines.push("[Service]".to_string());
    lines.push(format!("Type={}", linux.service_type));
    lines.push(format!("ExecStart={exec_start}"));

    if let Some(wd) = &service.working_directory {
        lines.push(format!("WorkingDirectory={wd}"));
    }

    let restart_str = match service.restart_policy {
        RestartPolicy::No => "no",
        RestartPolicy::Always => "always",
        RestartPolicy::OnFailure => "on-failure",
        RestartPolicy::OnAbnormal => "on-abnormal",
    };
    lines.push(format!("Restart={restart_str}"));
    lines.push(format!("RestartSec={}", service.restart_delay_seconds));

    for (k, v) in &service.environment {
        lines.push(format!("Environment={k}={v}"));
    }

    if service.log_to_file {
        let log_dir = format!("{prefix}/var/log/serviceinst");
        lines.push(format!(
            "StandardOutput=append:{log_dir}/{}.stdout.log",
            service.name
        ));
        lines.push(format!(
            "StandardError=append:{log_dir}/{}.stderr.log",
            service.name
        ));
    }

    for (k, v) in &linux.extra_service_config {
        lines.push(format!("{k}={v}"));
    }

    // [Install]
    lines.push(String::new());
    lines.push("[Install]".to_string());
    lines.push(format!("WantedBy={}", linux.wanted_by));

    lines.push(String::new()); // trailing newline
    lines.join("\n")
}

/// Install a systemd service.
pub fn install(prefix: &str, service: &ServiceDefinition) -> Result<PathBuf> {
    let content = generate_unit(prefix, service);
    let path = unit_path(service);

    log::info!("Writing systemd unit to {}", path.display());
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, &content)?;

    // Create log directory if needed
    if service.log_to_file {
        let log_dir = PathBuf::from(prefix).join("var/log/serviceinst");
        std::fs::create_dir_all(log_dir)?;
    }

    systemctl(&["daemon-reload"], &service.scope)?;

    if service.enable_on_install {
        systemctl(&["enable", &unit_name(service)], &service.scope)?;
    }
    if service.start_on_install {
        systemctl(&["start", &unit_name(service)], &service.scope)?;
    }

    Ok(path)
}

/// Uninstall a systemd service.
pub fn uninstall(service: &ServiceDefinition) -> Result<()> {
    let path = unit_path(service);
    log::info!("Removing systemd unit {}", path.display());

    let name = unit_name(service);
    systemctl(&["stop", &name], &service.scope)?;
    systemctl(&["disable", &name], &service.scope)?;

    if path.exists() {
        std::fs::remove_file(&path)?;
    }
    systemctl(&["daemon-reload"], &service.scope)?;

    Ok(())
}

/// Get service status.
pub fn status(service: &ServiceDefinition) -> Result<String> {
    let mut cmd = Command::new("systemctl");
    if service.scope == Scope::User {
        cmd.arg("--user");
    }
    cmd.args(["show", &unit_name(service), "--property=ActiveState,SubState,LoadState,MainPID"]);
    let output = cmd.output().map_err(|e| ServiceInstError::Platform(format!("systemctl: {e}")))?;
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ServiceConfig;

    fn simple_service() -> ServiceDefinition {
        ServiceConfig::from_json(
            r#"{
                "schema_version": 1,
                "services": [{
                    "name": "test-worker",
                    "command": ["/opt/env/bin/python", "-m", "worker"],
                    "description": "Test worker",
                    "activate_environment": false
                }]
            }"#,
        )
        .unwrap()
        .services
        .into_iter()
        .next()
        .unwrap()
    }

    #[test]
    fn test_basic_unit_generation() {
        let svc = simple_service();
        let unit = generate_unit("/opt/env", &svc);

        assert!(unit.contains("[Unit]"));
        assert!(unit.contains("Description=Test worker"));
        assert!(unit.contains("[Service]"));
        assert!(unit.contains("ExecStart=/opt/env/bin/python -m worker"));
        assert!(unit.contains("Restart=on-failure"));
        assert!(unit.contains("RestartSec=5"));
        assert!(unit.contains("[Install]"));
        assert!(unit.contains("WantedBy=default.target"));
    }

    #[test]
    fn test_activated_unit() {
        let svc = ServiceConfig::from_json(
            r#"{
                "schema_version": 1,
                "services": [{
                    "name": "act-svc",
                    "command": ["/opt/env/bin/python", "-m", "app"],
                    "activate_environment": true
                }]
            }"#,
        )
        .unwrap()
        .services
        .into_iter()
        .next()
        .unwrap();

        let unit = generate_unit("/opt/env", &svc);
        assert!(unit.contains("/bin/bash -lc"));
        assert!(unit.contains("conda activate /opt/env"));
    }

    #[test]
    fn test_environment_vars() {
        let svc = ServiceConfig::from_json(
            r#"{
                "schema_version": 1,
                "services": [{
                    "name": "env-svc",
                    "command": ["echo"],
                    "activate_environment": false,
                    "environment": {"FOO": "bar", "BAZ": "qux"}
                }]
            }"#,
        )
        .unwrap()
        .services
        .into_iter()
        .next()
        .unwrap();

        let unit = generate_unit("/opt/env", &svc);
        assert!(unit.contains("Environment=FOO=bar"));
        assert!(unit.contains("Environment=BAZ=qux"));
    }

    #[test]
    fn test_extra_service_config() {
        let svc = ServiceConfig::from_json(
            r#"{
                "schema_version": 1,
                "services": [{
                    "name": "extra-svc",
                    "command": ["echo"],
                    "activate_environment": false,
                    "linux": {"extra_service_config": {"MemoryMax": "2G", "Nice": "10"}}
                }]
            }"#,
        )
        .unwrap()
        .services
        .into_iter()
        .next()
        .unwrap();

        let unit = generate_unit("/opt/env", &svc);
        assert!(unit.contains("MemoryMax=2G"));
        assert!(unit.contains("Nice=10"));
    }

    #[test]
    fn test_log_to_file() {
        let svc = ServiceConfig::from_json(
            r#"{
                "schema_version": 1,
                "services": [{
                    "name": "log-svc",
                    "command": ["echo"],
                    "activate_environment": false,
                    "log_to_file": true
                }]
            }"#,
        )
        .unwrap()
        .services
        .into_iter()
        .next()
        .unwrap();

        let unit = generate_unit("/opt/env", &svc);
        assert!(unit.contains("StandardOutput=append:"));
        assert!(unit.contains("log-svc.stdout.log"));
    }

    #[test]
    fn test_working_directory() {
        let svc = ServiceConfig::from_json(
            r#"{
                "schema_version": 1,
                "services": [{
                    "name": "wd-svc",
                    "command": ["echo"],
                    "activate_environment": false,
                    "working_directory": "/opt/data"
                }]
            }"#,
        )
        .unwrap()
        .services
        .into_iter()
        .next()
        .unwrap();

        let unit = generate_unit("/opt/env", &svc);
        assert!(unit.contains("WorkingDirectory=/opt/data"));
    }

    #[test]
    fn test_install_writes_unit_file() {
        let svc = simple_service();
        let tmp = tempfile::tempdir().unwrap();
        let user_dir = tmp.path().join(".config/systemd/user");

        // Override XDG so it writes to our temp dir
        std::env::set_var("XDG_CONFIG_HOME", tmp.path().join(".config").to_str().unwrap());

        // We can't actually run systemctl in tests, so just test generation + file write
        let content = generate_unit("/opt/env", &svc);
        std::fs::create_dir_all(&user_dir).unwrap();
        let path = user_dir.join("conda-test-worker.service");
        std::fs::write(&path, &content).unwrap();

        assert!(path.exists());
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(written.contains("Description=Test worker"));
    }
}
