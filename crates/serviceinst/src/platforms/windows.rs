//! Windows Scheduled Task backend.

use crate::model::{RestartPolicy, Result, ServiceDefinition, ServiceInstError};
use std::path::PathBuf;
use std::process::Command;

fn task_name(service: &ServiceDefinition) -> String {
    format!("conda-serviceinst\\{}", service.name)
}

fn schtasks(args: &[&str]) -> Result<()> {
    log::info!("Running: schtasks {}", args.join(" "));
    let output = Command::new("schtasks")
        .args(args)
        .output()
        .map_err(|e| ServiceInstError::Platform(format!("schtasks: {e}")))?;
    if !output.status.success() {
        log::warn!(
            "schtasks exited {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
    }
    Ok(())
}

/// Generate Windows Task Scheduler XML.
pub fn generate_task_xml(prefix: &str, service: &ServiceDefinition) -> String {
    let win = &service.win;

    let description = if service.description.is_empty() {
        &service.name
    } else {
        &service.description
    };

    // Trigger
    let trigger_xml = match win.trigger.as_str() {
        "at_startup" => "    <BootTrigger Enabled=\"true\" />",
        "on_demand" => "",
        _ => "    <LogonTrigger Enabled=\"true\" />", // at_logon default
    };

    let run_level = if win.run_level == "highest" {
        "HighestAvailable"
    } else {
        "LeastPrivilege"
    };

    // Restart settings
    let restart_xml = match service.restart_policy {
        RestartPolicy::Always | RestartPolicy::OnFailure => format!(
            r#"    <RestartOnFailure>
      <Interval>PT{}S</Interval>
      <Count>999</Count>
    </RestartOnFailure>"#,
            service.restart_delay_seconds
        ),
        _ => String::new(),
    };

    // Command
    let (cmd_exe, cmd_args) = if service.activate_environment {
        let conda_bat = format!("{prefix}\\..\\condabin\\conda.bat");
        let inner_cmd = service.command.join(" ");
        (
            "cmd.exe".to_string(),
            format!("/c \"call {conda_bat} activate {prefix} && {inner_cmd}\""),
        )
    } else {
        (
            service.command[0].clone(),
            service.command[1..].join(" "),
        )
    };

    let working_dir = service
        .working_directory
        .as_ref()
        .map(|wd| format!("      <WorkingDirectory>{wd}</WorkingDirectory>"))
        .unwrap_or_default();

    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>{description}</Description>
  </RegistrationInfo>
  <Triggers>
{trigger_xml}
  </Triggers>
  <Principals>
    <Principal id="Author">
      <RunLevel>{run_level}</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
{restart_xml}
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{cmd_exe}</Command>
      <Arguments>{cmd_args}</Arguments>
{working_dir}
    </Exec>
  </Actions>
</Task>
"#
    )
}

/// Install a Windows scheduled task.
pub fn install(prefix: &str, service: &ServiceDefinition) -> Result<PathBuf> {
    let xml_content = generate_task_xml(prefix, service);

    let xml_dir = PathBuf::from(prefix).join("etc/serviceinst");
    std::fs::create_dir_all(&xml_dir)?;
    let xml_path = xml_dir.join(format!("{}.task.xml", service.name));
    std::fs::write(&xml_path, &xml_content)?;

    let name = task_name(service);
    let xml_str = xml_path.to_string_lossy().to_string();
    log::info!("Registering Windows scheduled task: {name}");
    schtasks(&["/Create", "/TN", &name, "/XML", &xml_str, "/F"])?;

    if service.log_to_file {
        let log_dir = PathBuf::from(prefix).join("var/log/serviceinst");
        std::fs::create_dir_all(log_dir)?;
    }

    if service.start_on_install {
        schtasks(&["/Run", "/TN", &name])?;
    }

    Ok(xml_path)
}

/// Uninstall a Windows scheduled task.
pub fn uninstall(service: &ServiceDefinition) -> Result<()> {
    let name = task_name(service);
    log::info!("Removing Windows scheduled task: {name}");

    schtasks(&["/End", "/TN", &name])?;
    schtasks(&["/Delete", "/TN", &name, "/F"])?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ServiceConfig;

    #[test]
    fn test_task_xml_generation() {
        let svc = ServiceConfig::from_json(
            r#"{
                "schema_version": 1,
                "services": [{
                    "name": "test-svc",
                    "command": ["C:\\env\\python.exe", "-m", "app"],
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

        let xml = generate_task_xml("C:\\env", &svc);
        assert!(xml.contains("<Description>Test service</Description>"));
        assert!(xml.contains("<Command>C:\\env\\python.exe</Command>"));
        assert!(xml.contains("<Arguments>-m app</Arguments>"));
        assert!(xml.contains("<RunLevel>LeastPrivilege</RunLevel>"));
        assert!(xml.contains("LogonTrigger"));
    }

    #[test]
    fn test_task_xml_with_activation() {
        let svc = ServiceConfig::from_json(
            r#"{
                "schema_version": 1,
                "services": [{
                    "name": "act-svc",
                    "command": ["python", "-m", "app"],
                    "activate_environment": true
                }]
            }"#,
        )
        .unwrap()
        .services
        .into_iter()
        .next()
        .unwrap();

        let xml = generate_task_xml("C:\\env", &svc);
        assert!(xml.contains("<Command>cmd.exe</Command>"));
        assert!(xml.contains("conda.bat"));
        assert!(xml.contains("activate"));
    }

    #[test]
    fn test_task_xml_boot_trigger() {
        let svc = ServiceConfig::from_json(
            r#"{
                "schema_version": 1,
                "services": [{
                    "name": "boot-svc",
                    "command": ["echo"],
                    "activate_environment": false,
                    "win": {"trigger": "at_startup"}
                }]
            }"#,
        )
        .unwrap()
        .services
        .into_iter()
        .next()
        .unwrap();

        let xml = generate_task_xml("C:\\env", &svc);
        assert!(xml.contains("BootTrigger"));
        assert!(!xml.contains("LogonTrigger"));
    }

    #[test]
    fn test_task_xml_restart_policy() {
        let svc = ServiceConfig::from_json(
            r#"{
                "schema_version": 1,
                "services": [{
                    "name": "restart-svc",
                    "command": ["echo"],
                    "activate_environment": false,
                    "restart_policy": "always",
                    "restart_delay_seconds": 15
                }]
            }"#,
        )
        .unwrap()
        .services
        .into_iter()
        .next()
        .unwrap();

        let xml = generate_task_xml("C:\\env", &svc);
        assert!(xml.contains("<RestartOnFailure>"));
        assert!(xml.contains("PT15S"));
    }
}
