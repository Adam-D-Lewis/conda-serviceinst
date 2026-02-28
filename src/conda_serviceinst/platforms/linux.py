"""Linux systemd service backend."""

from __future__ import annotations

import os
import textwrap
from pathlib import Path

from conda_serviceinst.model import ServiceDefinition
from conda_serviceinst.platforms.base import ServiceBackend, logger


class SystemdBackend(ServiceBackend):
    """Generates and manages systemd unit files."""

    def _unit_dir(self, scope: str) -> Path:
        if scope == "system":
            return Path("/etc/systemd/system")
        # User units
        xdg = os.environ.get("XDG_CONFIG_HOME", str(Path.home() / ".config"))
        return Path(xdg) / "systemd" / "user"

    def _unit_name(self, service: ServiceDefinition) -> str:
        return f"conda-{service.name}.service"

    def _unit_path(self, service: ServiceDefinition) -> Path:
        return self._unit_dir(service.scope) / self._unit_name(service)

    def _systemctl(self, *args: str, scope: str) -> None:
        cmd = ["systemctl"]
        if scope == "user":
            cmd.append("--user")
        cmd.extend(args)
        self._run(cmd, check=False)

    def _generate_unit(self, service: ServiceDefinition) -> str:
        linux = service.linux

        # Build ExecStart
        if service.activate_environment:
            exec_start = f"/bin/bash -lc '{self._build_activation_wrapper(service.command)}'"
        else:
            exec_start = " ".join(service.command)

        # [Unit] section
        unit_lines = [
            "[Unit]",
            f"Description={service.description or service.name}",
        ]
        if linux.after:
            unit_lines.append(f"After={' '.join(linux.after)}")
        for k, v in linux.extra_unit_config.items():
            unit_lines.append(f"{k}={v}")

        # [Service] section
        svc_lines = [
            "",
            "[Service]",
            f"Type={linux.type}",
            f"ExecStart={exec_start}",
        ]
        if service.working_directory:
            svc_lines.append(f"WorkingDirectory={service.working_directory}")

        restart_map = {
            "no": "no",
            "always": "always",
            "on-failure": "on-failure",
            "on-abnormal": "on-abnormal",
        }
        svc_lines.append(f"Restart={restart_map.get(service.restart_policy, 'on-failure')}")
        svc_lines.append(f"RestartSec={service.restart_delay_seconds}")

        # Environment variables
        for k, v in service.environment.items():
            svc_lines.append(f"Environment={k}={v}")

        # Logging
        if service.log_to_file:
            log_dir = Path(self.prefix) / "var" / "log" / "conda-serviceinst"
            svc_lines.append(f"StandardOutput=append:{log_dir / service.name}.stdout.log")
            svc_lines.append(f"StandardError=append:{log_dir / service.name}.stderr.log")

        for k, v in linux.extra_service_config.items():
            svc_lines.append(f"{k}={v}")

        # [Install] section
        install_lines = [
            "",
            "[Install]",
            f"WantedBy={linux.wanted_by}",
        ]

        return "\n".join(unit_lines + svc_lines + install_lines) + "\n"

    def install(self, service: ServiceDefinition) -> Path:
        unit_content = self._generate_unit(service)
        unit_path = self._unit_path(service)

        logger.info("Writing systemd unit to %s", unit_path)
        unit_path.parent.mkdir(parents=True, exist_ok=True)
        unit_path.write_text(unit_content)

        # Create log directory if needed
        if service.log_to_file:
            log_dir = Path(self.prefix) / "var" / "log" / "conda-serviceinst"
            log_dir.mkdir(parents=True, exist_ok=True)

        # Reload systemd so it picks up the new unit
        self._systemctl("daemon-reload", scope=service.scope)

        if service.enable_on_install:
            self.enable(service)
        if service.start_on_install:
            self.start(service)

        return unit_path

    def uninstall(self, service: ServiceDefinition) -> None:
        unit_path = self._unit_path(service)
        logger.info("Removing systemd unit %s", unit_path)

        self.stop(service)
        self.disable(service)

        if unit_path.exists():
            unit_path.unlink()
        self._systemctl("daemon-reload", scope=service.scope)

    def enable(self, service: ServiceDefinition) -> None:
        self._systemctl("enable", self._unit_name(service), scope=service.scope)

    def disable(self, service: ServiceDefinition) -> None:
        self._systemctl("disable", self._unit_name(service), scope=service.scope)

    def start(self, service: ServiceDefinition) -> None:
        self._systemctl("start", self._unit_name(service), scope=service.scope)

    def stop(self, service: ServiceDefinition) -> None:
        self._systemctl("stop", self._unit_name(service), scope=service.scope)

    def status(self, service: ServiceDefinition) -> dict:
        result = self._run(
            ["systemctl", *(["--user"] if service.scope == "user" else []),
             "show", self._unit_name(service),
             "--property=ActiveState,SubState,LoadState,MainPID"],
            check=False,
        )
        info = {}
        if result.returncode == 0:
            for line in result.stdout.strip().splitlines():
                if "=" in line:
                    k, v = line.split("=", 1)
                    info[k] = v
        info["unit_file"] = str(self._unit_path(service))
        return info
