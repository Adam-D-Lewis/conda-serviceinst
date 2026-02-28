"""Service definition model — parsed from JSON schema into typed dataclasses."""

from __future__ import annotations

import json
import re
import sys
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

import jsonschema

SCHEMA_PATH = Path(__file__).parent / "schemas" / "service-1.schema.json"
PLACEHOLDER_RE = re.compile(r"\{\{\s*(\w+)\s*\}\}")


def _load_schema() -> dict:
    with open(SCHEMA_PATH) as f:
        return json.load(f)


@dataclass
class LinuxOptions:
    type: str = "exec"
    after: list[str] = field(default_factory=lambda: ["network-online.target"])
    wanted_by: str = "default.target"
    extra_unit_config: dict[str, str] = field(default_factory=dict)
    extra_service_config: dict[str, str] = field(default_factory=dict)


@dataclass
class MacOSOptions:
    keep_alive: bool = True
    run_at_load: bool = True
    throttle_interval: int = 10
    extra_plist_keys: dict[str, Any] = field(default_factory=dict)


@dataclass
class WindowsOptions:
    type: str = "scheduled_task"
    trigger: str = "at_logon"
    run_level: str = "limited"


@dataclass
class ServiceDefinition:
    name: str
    command: list[str]
    description: str = ""
    working_directory: str | None = None
    activate_environment: bool = True
    scope: str = "user"
    restart_policy: str = "on-failure"
    restart_delay_seconds: int = 5
    start_on_install: bool = False
    enable_on_install: bool = True
    environment: dict[str, str] = field(default_factory=dict)
    log_to_file: bool = False
    linux: LinuxOptions = field(default_factory=LinuxOptions)
    osx: MacOSOptions = field(default_factory=MacOSOptions)
    win: WindowsOptions = field(default_factory=WindowsOptions)

    def resolve_placeholders(self, prefix: str, env_name: str = "") -> "ServiceDefinition":
        """Return a new ServiceDefinition with {{ PREFIX }} and {{ ENV_NAME }} resolved."""
        mapping = {"PREFIX": prefix, "ENV_NAME": env_name or Path(prefix).name}

        def _sub(val: str) -> str:
            return PLACEHOLDER_RE.sub(lambda m: mapping.get(m.group(1), m.group(0)), val)

        return ServiceDefinition(
            name=self.name,
            command=[_sub(c) for c in self.command],
            description=self.description,
            working_directory=_sub(self.working_directory) if self.working_directory else None,
            activate_environment=self.activate_environment,
            scope=self.scope,
            restart_policy=self.restart_policy,
            restart_delay_seconds=self.restart_delay_seconds,
            start_on_install=self.start_on_install,
            enable_on_install=self.enable_on_install,
            environment={k: _sub(v) for k, v in self.environment.items()},
            log_to_file=self.log_to_file,
            linux=self.linux,
            osx=self.osx,
            win=self.win,
        )


@dataclass
class ServiceConfig:
    """Top-level config parsed from a service JSON file."""

    schema_version: int
    package_name: str
    services: list[ServiceDefinition]


def _parse_service(data: dict) -> ServiceDefinition:
    linux_data = data.pop("linux", {})
    osx_data = data.pop("osx", {})
    win_data = data.pop("win", {})

    linux = LinuxOptions(**linux_data) if linux_data else LinuxOptions()
    osx = MacOSOptions(**{k: v for k, v in osx_data.items() if k != "extra_plist_keys"},
                       extra_plist_keys=osx_data.get("extra_plist_keys", {})) if osx_data else MacOSOptions()
    win = WindowsOptions(**win_data) if win_data else WindowsOptions()

    return ServiceDefinition(linux=linux, osx=osx, win=win, **data)


def load_service_config(path: Path, validate: bool = True) -> ServiceConfig:
    """Load and validate a service definition JSON file."""
    with open(path) as f:
        raw = json.load(f)

    if validate:
        schema = _load_schema()
        jsonschema.validate(instance=raw, schema=schema)

    services = [_parse_service(s) for s in raw["services"]]
    return ServiceConfig(
        schema_version=raw["schema_version"],
        package_name=raw.get("package_name", ""),
        services=services,
    )


def current_platform() -> str:
    if sys.platform == "linux":
        return "linux"
    elif sys.platform == "darwin":
        return "osx"
    elif sys.platform == "win32":
        return "win"
    else:
        raise RuntimeError(f"Unsupported platform: {sys.platform}")
