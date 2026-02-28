"""High-level API for installing/uninstalling services from conda packages."""

from __future__ import annotations

import logging
from pathlib import Path

from conda_serviceinst.model import (
    ServiceConfig,
    ServiceDefinition,
    current_platform,
    load_service_config,
)

logger = logging.getLogger("conda_serviceinst")

# Well-known directory inside a conda prefix where service definitions live
SERVICE_DEF_DIR = "services"


def get_backend(prefix: str, env_name: str = ""):
    """Return the appropriate ServiceBackend for the current platform."""
    plat = current_platform()
    if plat == "linux":
        from conda_serviceinst.platforms.linux import SystemdBackend
        return SystemdBackend(prefix, env_name)
    elif plat == "osx":
        from conda_serviceinst.platforms.osx import LaunchdBackend
        return LaunchdBackend(prefix, env_name)
    elif plat == "win":
        from conda_serviceinst.platforms.win import WindowsTaskBackend
        return WindowsTaskBackend(prefix, env_name)
    raise RuntimeError(f"No backend for platform: {plat}")


def find_service_definitions(prefix: str) -> list[Path]:
    """Find all service definition JSON files in a conda prefix."""
    svc_dir = Path(prefix) / SERVICE_DEF_DIR
    if not svc_dir.is_dir():
        return []
    return sorted(svc_dir.glob("*.json"))


def install_services(prefix: str, config_path: Path | None = None, env_name: str = "") -> list[Path]:
    """Install all services defined in a config file (or all configs in prefix).

    Returns list of paths to generated service files.
    """
    backend = get_backend(prefix, env_name)
    created: list[Path] = []

    if config_path:
        configs = [config_path]
    else:
        configs = find_service_definitions(prefix)

    for cfg_path in configs:
        logger.info("Processing service definition: %s", cfg_path)
        config = load_service_config(cfg_path)

        for svc in config.services:
            resolved = svc.resolve_placeholders(prefix, env_name)
            logger.info("Installing service: %s", resolved.name)
            path = backend.install(resolved)
            created.append(path)
            logger.info("Created: %s", path)

    return created


def uninstall_services(prefix: str, config_path: Path | None = None, env_name: str = "") -> None:
    """Uninstall all services defined in a config file (or all configs in prefix)."""
    backend = get_backend(prefix, env_name)

    if config_path:
        configs = [config_path]
    else:
        configs = find_service_definitions(prefix)

    for cfg_path in configs:
        logger.info("Processing service definition for removal: %s", cfg_path)
        config = load_service_config(cfg_path)

        for svc in config.services:
            resolved = svc.resolve_placeholders(prefix, env_name)
            logger.info("Uninstalling service: %s", resolved.name)
            backend.uninstall(resolved)


def service_status(prefix: str, config_path: Path | None = None, env_name: str = "") -> list[dict]:
    """Get status of all services."""
    backend = get_backend(prefix, env_name)
    results = []

    if config_path:
        configs = [config_path]
    else:
        configs = find_service_definitions(prefix)

    for cfg_path in configs:
        config = load_service_config(cfg_path)
        for svc in config.services:
            resolved = svc.resolve_placeholders(prefix, env_name)
            info = backend.status(resolved)
            info["name"] = resolved.name
            info["config_file"] = str(cfg_path)
            results.append(info)

    return results
