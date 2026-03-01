//! macOS launchd service backend.

use crate::model::{Result, Scope, ServiceDefinition, ServiceInstError};
use crate::platforms::activation_wrapper;
use std::path::PathBuf;
use std::process::Command;

fn plist_dir(scope: &Scope) -> PathBuf {
    match scope {
        Scope::System => PathBuf::from("/Library/LaunchDaemons"),
        Scope::User => {
            let home = std::env::var("HOME").unwrap_or_else(|_| "/Users/Shared".into());
            PathBuf::from(home).join("Library/LaunchAgents")
        }
    }
}

fn label(service: &ServiceDefinition) -> String {
    format!("org.conda.serviceinst.{}", service.name)
}

fn plist_path(service: &ServiceDefinition) -> PathBuf {
    plist_dir(&service.scope).join(format!("{}.plist", label(service)))
}

fn launchctl(args: &[&str]) -> Result<()> {
    log::info!("Running: launchctl {}", args.join(" "));
    let output = Command::new("launchctl")
        .args(args)
        .output()
        .map_err(|e| ServiceInstError::Platform(format!("launchctl: {e}")))?;
    if !output.status.success() {
        log::warn!(
            "launchctl exited {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
    }
    Ok(())
}

/// Generate plist XML content.
pub fn generate_plist(prefix: &str, service: &ServiceDefinition) -> String {
    let osx = &service.osx;
    let svc_label = label(service);

    let mut dict_entries = Vec::new();

    // Label
    dict_entries.push(format!("\t<key>Label</key>\n\t<string>{svc_label}</string>"));

    // ProgramArguments
    dict_entries.push("\t<key>ProgramArguments</key>\n\t<array>".to_string());
    if service.activate_environment {
        dict_entries.push("\t\t<string>/bin/bash</string>".to_string());
        dict_entries.push("\t\t<string>-l</string>".to_string());
        dict_entries.push("\t\t<string>-c</string>".to_string());
        let wrapper = activation_wrapper(prefix, &service.command);
        dict_entries.push(format!("\t\t<string>{wrapper}</string>"));
    } else {
        for arg in &service.command {
            dict_entries.push(format!("\t\t<string>{arg}</string>"));
        }
    }
    dict_entries.push("\t</array>".to_string());

    // WorkingDirectory
    if let Some(wd) = &service.working_directory {
        dict_entries.push(format!("\t<key>WorkingDirectory</key>\n\t<string>{wd}</string>"));
    }

    // KeepAlive
    let keep_alive_str = if osx.keep_alive { "true" } else { "false" };
    dict_entries.push(format!(
        "\t<key>KeepAlive</key>\n\t<{keep_alive_str}/>"
    ));

    // RunAtLoad
    let run_at_load_str = if osx.run_at_load { "true" } else { "false" };
    dict_entries.push(format!(
        "\t<key>RunAtLoad</key>\n\t<{run_at_load_str}/>"
    ));

    // ThrottleInterval
    dict_entries.push(format!(
        "\t<key>ThrottleInterval</key>\n\t<integer>{}</integer>",
        osx.throttle_interval
    ));

    // Environment
    if !service.environment.is_empty() {
        dict_entries.push("\t<key>EnvironmentVariables</key>\n\t<dict>".to_string());
        for (k, v) in &service.environment {
            dict_entries.push(format!("\t\t<key>{k}</key>\n\t\t<string>{v}</string>"));
        }
        dict_entries.push("\t</dict>".to_string());
    }

    // Logging
    if service.log_to_file {
        let log_dir = format!("{prefix}/var/log/serviceinst");
        dict_entries.push(format!(
            "\t<key>StandardOutPath</key>\n\t<string>{log_dir}/{}.stdout.log</string>",
            service.name
        ));
        dict_entries.push(format!(
            "\t<key>StandardErrorPath</key>\n\t<string>{log_dir}/{}.stderr.log</string>",
            service.name
        ));
    }

    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
{}
</dict>
</plist>
"#,
        dict_entries.join("\n")
    )
}

/// Install a launchd service.
pub fn install(prefix: &str, service: &ServiceDefinition) -> Result<PathBuf> {
    let content = generate_plist(prefix, service);
    let path = plist_path(service);

    log::info!("Writing launchd plist to {}", path.display());
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, &content)?;

    if service.log_to_file {
        let log_dir = PathBuf::from(prefix).join("var/log/serviceinst");
        std::fs::create_dir_all(log_dir)?;
    }

    if service.enable_on_install || service.start_on_install {
        let path_str = path.to_string_lossy().to_string();
        launchctl(&["load", "-w", &path_str])?;
    }

    Ok(path)
}

/// Uninstall a launchd service.
pub fn uninstall(service: &ServiceDefinition) -> Result<()> {
    let path = plist_path(service);
    log::info!("Removing launchd plist {}", path.display());

    if path.exists() {
        let path_str = path.to_string_lossy().to_string();
        launchctl(&["unload", "-w", &path_str])?;
        std::fs::remove_file(&path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ServiceConfig;

    #[test]
    fn test_plist_generation() {
        let svc = ServiceConfig::from_json(
            r#"{
                "schema_version": 1,
                "services": [{
                    "name": "test-svc",
                    "command": ["/opt/env/bin/python", "-m", "app"],
                    "description": "Test service",
                    "activate_environment": false
                }]
            }"#,
        )
        .unwrap()
        .services
        .into_iter()
        .next()
        .unwrap();

        let plist = generate_plist("/opt/env", &svc);
        assert!(plist.contains("<key>Label</key>"));
        assert!(plist.contains("org.conda.serviceinst.test-svc"));
        assert!(plist.contains("<key>ProgramArguments</key>"));
        assert!(plist.contains("/opt/env/bin/python"));
        assert!(plist.contains("<key>KeepAlive</key>"));
        assert!(plist.contains("<key>RunAtLoad</key>"));
    }

    #[test]
    fn test_plist_with_activation() {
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

        let plist = generate_plist("/opt/env", &svc);
        assert!(plist.contains("/bin/bash"));
        assert!(plist.contains("conda activate /opt/env"));
    }

    #[test]
    fn test_plist_environment_vars() {
        let svc = ServiceConfig::from_json(
            r#"{
                "schema_version": 1,
                "services": [{
                    "name": "env-svc",
                    "command": ["echo"],
                    "activate_environment": false,
                    "environment": {"MODEL": "/data/model.bin"}
                }]
            }"#,
        )
        .unwrap()
        .services
        .into_iter()
        .next()
        .unwrap();

        let plist = generate_plist("/opt/env", &svc);
        assert!(plist.contains("<key>EnvironmentVariables</key>"));
        assert!(plist.contains("<key>MODEL</key>"));
        assert!(plist.contains("/data/model.bin"));
    }
}
