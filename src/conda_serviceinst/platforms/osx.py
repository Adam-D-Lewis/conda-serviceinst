"""macOS launchd service backend."""

from __future__ import annotations

import plistlib
from pathlib import Path

from conda_serviceinst.model import ServiceDefinition
from conda_serviceinst.platforms.base import ServiceBackend, logger


class LaunchdBackend(ServiceBackend):
    """Generates and manages launchd plist files."""

    def _plist_dir(self, scope: str) -> Path:
        if scope == "system":
            return Path("/Library/LaunchDaemons")
        return Path.home() / "Library" / "LaunchAgents"

    def _label(self, service: ServiceDefinition) -> str:
        return f"org.conda.serviceinst.{service.name}"

    def _plist_path(self, service: ServiceDefinition) -> Path:
        return self._plist_dir(service.scope) / f"{self._label(service)}.plist"

    def _launchctl(self, *args: str) -> None:
        self._run(["launchctl", *args], check=False)

    def _generate_plist(self, service: ServiceDefinition) -> dict:
        osx = service.osx
        label = self._label(service)

        plist: dict = {
            "Label": label,
        }

        if service.description:
            # launchd doesn't have a Description key, but we can add a comment
            pass

        # Build program arguments
        if service.activate_environment:
            plist["ProgramArguments"] = [
                "/bin/bash", "-l", "-c",
                self._build_activation_wrapper(service.command),
            ]
        else:
            plist["ProgramArguments"] = service.command

        if service.working_directory:
            plist["WorkingDirectory"] = service.working_directory

        plist["KeepAlive"] = osx.keep_alive
        plist["RunAtLoad"] = osx.run_at_load
        plist["ThrottleInterval"] = osx.throttle_interval

        # Environment
        if service.environment:
            plist["EnvironmentVariables"] = dict(service.environment)

        # Logging
        if service.log_to_file:
            log_dir = Path(self.prefix) / "var" / "log" / "conda-serviceinst"
            plist["StandardOutPath"] = str(log_dir / f"{service.name}.stdout.log")
            plist["StandardErrorPath"] = str(log_dir / f"{service.name}.stderr.log")

        # Extra keys
        for k, v in osx.extra_plist_keys.items():
            plist[k] = v

        return plist

    def install(self, service: ServiceDefinition) -> Path:
        plist_data = self._generate_plist(service)
        plist_path = self._plist_path(service)

        logger.info("Writing launchd plist to %s", plist_path)
        plist_path.parent.mkdir(parents=True, exist_ok=True)

        with open(plist_path, "wb") as f:
            plistlib.dump(plist_data, f)

        if service.log_to_file:
            log_dir = Path(self.prefix) / "var" / "log" / "conda-serviceinst"
            log_dir.mkdir(parents=True, exist_ok=True)

        if service.enable_on_install or service.start_on_install:
            self._launchctl("load", "-w", str(plist_path))

        return plist_path

    def uninstall(self, service: ServiceDefinition) -> None:
        plist_path = self._plist_path(service)
        logger.info("Removing launchd plist %s", plist_path)

        if plist_path.exists():
            self._launchctl("unload", "-w", str(plist_path))
            plist_path.unlink()

    def enable(self, service: ServiceDefinition) -> None:
        self._launchctl("load", "-w", str(self._plist_path(service)))

    def disable(self, service: ServiceDefinition) -> None:
        self._launchctl("unload", "-w", str(self._plist_path(service)))

    def start(self, service: ServiceDefinition) -> None:
        self._launchctl("start", self._label(service))

    def stop(self, service: ServiceDefinition) -> None:
        self._launchctl("stop", self._label(service))

    def status(self, service: ServiceDefinition) -> dict:
        label = self._label(service)
        result = self._run(["launchctl", "list"], check=False)
        info = {"label": label, "plist": str(self._plist_path(service))}
        if result.returncode == 0:
            for line in result.stdout.splitlines():
                if label in line:
                    parts = line.split()
                    info["pid"] = parts[0] if parts[0] != "-" else None
                    info["last_exit_status"] = parts[1] if len(parts) > 1 else None
                    info["running"] = parts[0] != "-"
                    break
            else:
                info["running"] = False
                info["loaded"] = False
        return info
