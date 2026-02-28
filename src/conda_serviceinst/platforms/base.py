"""Base class for platform-specific service backends."""

from __future__ import annotations

import logging
import subprocess
from abc import ABC, abstractmethod
from pathlib import Path

from conda_serviceinst.model import ServiceDefinition

logger = logging.getLogger("conda_serviceinst")


class ServiceBackend(ABC):
    """Abstract base for platform-specific service installation."""

    def __init__(self, prefix: str, env_name: str = ""):
        self.prefix = prefix
        self.env_name = env_name or Path(prefix).name

    @abstractmethod
    def install(self, service: ServiceDefinition) -> Path:
        """Install (write) the service config file. Returns path to created file."""

    @abstractmethod
    def uninstall(self, service: ServiceDefinition) -> None:
        """Remove the service config and disable/stop it."""

    @abstractmethod
    def enable(self, service: ServiceDefinition) -> None:
        """Enable the service to start on boot/login."""

    @abstractmethod
    def disable(self, service: ServiceDefinition) -> None:
        """Disable the service from starting on boot/login."""

    @abstractmethod
    def start(self, service: ServiceDefinition) -> None:
        """Start the service now."""

    @abstractmethod
    def stop(self, service: ServiceDefinition) -> None:
        """Stop the service now."""

    @abstractmethod
    def status(self, service: ServiceDefinition) -> dict:
        """Return service status info."""

    def _build_activation_wrapper(self, command: list[str]) -> str:
        """Build a shell command that activates the conda env then runs the service command."""
        conda_exe = Path(self.prefix).parent.parent / "condabin" / "conda"
        # Fallback: try well-known paths
        if not conda_exe.exists():
            conda_exe = Path(self.prefix).parent / "condabin" / "conda"
        if not conda_exe.exists():
            conda_exe = Path("conda")  # hope it's on PATH

        cmd_str = " ".join(command)
        return (
            f'eval "$({conda_exe} shell.bash hook)" && '
            f"conda activate {self.prefix} && "
            f"exec {cmd_str}"
        )

    def _run(self, cmd: list[str], check: bool = True, **kwargs) -> subprocess.CompletedProcess:
        logger.info("Running: %s", " ".join(cmd))
        return subprocess.run(cmd, capture_output=True, text=True, check=check, **kwargs)
