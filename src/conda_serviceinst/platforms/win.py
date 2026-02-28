"""Windows scheduled task / service backend."""

from __future__ import annotations

import xml.etree.ElementTree as ET
from pathlib import Path

from conda_serviceinst.model import ServiceDefinition
from conda_serviceinst.platforms.base import ServiceBackend, logger


class WindowsTaskBackend(ServiceBackend):
    """Manages Windows Scheduled Tasks for conda services."""

    def _task_name(self, service: ServiceDefinition) -> str:
        return f"conda-serviceinst\\{service.name}"

    def _build_activation_wrapper_win(self, command: list[str]) -> tuple[str, str]:
        """Return (executable, arguments) for a conda-activated command on Windows."""
        conda_exe = Path(self.prefix).parent / "condabin" / "conda.bat"
        if not conda_exe.exists():
            conda_exe = Path(self.prefix) / "condabin" / "conda.bat"

        cmd_str = " ".join(command)
        args = f'/c "call {conda_exe} activate {self.prefix} && {cmd_str}"'
        return "cmd.exe", args

    def _generate_task_xml(self, service: ServiceDefinition) -> str:
        """Generate a Windows Task Scheduler XML definition."""
        win = service.win

        ns = "http://schemas.microsoft.com/windows/2004/02/mit/task"
        task = ET.Element("Task", version="1.2", xmlns=ns)

        # Registration info
        reg = ET.SubElement(task, "RegistrationInfo")
        desc = ET.SubElement(reg, "Description")
        desc.text = service.description or service.name

        # Triggers
        triggers = ET.SubElement(task, "Triggers")
        if win.trigger == "at_logon":
            ET.SubElement(triggers, "LogonTrigger", Enabled="true")
        elif win.trigger == "at_startup":
            ET.SubElement(triggers, "BootTrigger", Enabled="true")

        # Principal
        principals = ET.SubElement(task, "Principals")
        principal = ET.SubElement(principals, "Principal", id="Author")
        ET.SubElement(principal, "RunLevel").text = (
            "HighestAvailable" if win.run_level == "highest" else "LeastPrivilege"
        )

        # Settings
        settings = ET.SubElement(task, "Settings")
        ET.SubElement(settings, "MultipleInstancesPolicy").text = "IgnoreNew"
        ET.SubElement(settings, "DisallowStartIfOnBatteries").text = "false"
        ET.SubElement(settings, "StopIfGoingOnBatteries").text = "false"
        ET.SubElement(settings, "ExecutionTimeLimit").text = "PT0S"  # no limit

        if service.restart_policy in ("always", "on-failure"):
            restart = ET.SubElement(settings, "RestartOnFailure")
            ET.SubElement(restart, "Interval").text = f"PT{service.restart_delay_seconds}S"
            ET.SubElement(restart, "Count").text = "999"

        # Actions
        actions = ET.SubElement(task, "Actions", Context="Author")
        exe_action = ET.SubElement(actions, "Exec")

        if service.activate_environment:
            executable, args = self._build_activation_wrapper_win(service.command)
            ET.SubElement(exe_action, "Command").text = executable
            ET.SubElement(exe_action, "Arguments").text = args
        else:
            ET.SubElement(exe_action, "Command").text = service.command[0]
            if len(service.command) > 1:
                ET.SubElement(exe_action, "Arguments").text = " ".join(service.command[1:])

        if service.working_directory:
            ET.SubElement(exe_action, "WorkingDirectory").text = service.working_directory

        return ET.tostring(task, encoding="unicode", xml_declaration=True)

    def install(self, service: ServiceDefinition) -> Path:
        task_name = self._task_name(service)
        xml_content = self._generate_task_xml(service)

        # Write XML to a temp file in the prefix
        xml_dir = Path(self.prefix) / "etc" / "conda-serviceinst"
        xml_dir.mkdir(parents=True, exist_ok=True)
        xml_path = xml_dir / f"{service.name}.task.xml"
        xml_path.write_text(xml_content, encoding="utf-8")

        logger.info("Registering Windows scheduled task: %s", task_name)
        self._run(
            ["schtasks", "/Create", "/TN", task_name, "/XML", str(xml_path), "/F"],
            check=False,
        )

        if service.log_to_file:
            log_dir = Path(self.prefix) / "var" / "log" / "conda-serviceinst"
            log_dir.mkdir(parents=True, exist_ok=True)

        if service.start_on_install:
            self.start(service)

        return xml_path

    def uninstall(self, service: ServiceDefinition) -> None:
        task_name = self._task_name(service)
        logger.info("Removing Windows scheduled task: %s", task_name)

        self._run(["schtasks", "/End", "/TN", task_name], check=False)
        self._run(["schtasks", "/Delete", "/TN", task_name, "/F"], check=False)

        xml_path = Path(self.prefix) / "etc" / "conda-serviceinst" / f"{service.name}.task.xml"
        if xml_path.exists():
            xml_path.unlink()

    def enable(self, service: ServiceDefinition) -> None:
        self._run(["schtasks", "/Change", "/TN", self._task_name(service), "/ENABLE"], check=False)

    def disable(self, service: ServiceDefinition) -> None:
        self._run(["schtasks", "/Change", "/TN", self._task_name(service), "/DISABLE"], check=False)

    def start(self, service: ServiceDefinition) -> None:
        self._run(["schtasks", "/Run", "/TN", self._task_name(service)], check=False)

    def stop(self, service: ServiceDefinition) -> None:
        self._run(["schtasks", "/End", "/TN", self._task_name(service)], check=False)

    def status(self, service: ServiceDefinition) -> dict:
        task_name = self._task_name(service)
        result = self._run(
            ["schtasks", "/Query", "/TN", task_name, "/FO", "LIST", "/V"],
            check=False,
        )
        info = {"task_name": task_name}
        if result.returncode == 0:
            for line in result.stdout.splitlines():
                if ":" in line:
                    k, v = line.split(":", 1)
                    info[k.strip()] = v.strip()
        return info
