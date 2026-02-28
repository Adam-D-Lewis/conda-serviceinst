"""Conda plugin hooks for automatic service installation/removal.

This registers conda-serviceinst as a conda plugin so that when packages
containing service definitions (in $PREFIX/services/*.json) are installed
or removed, the corresponding platform services are automatically managed.
"""

from __future__ import annotations

import logging
from pathlib import Path

logger = logging.getLogger("conda_serviceinst")

try:
    from conda.plugins import CondaPostCommand, CondaPreCommand, hookimpl
    HAS_CONDA_PLUGINS = True
except ImportError:
    HAS_CONDA_PLUGINS = False

    # Provide no-op decorator when conda plugin system isn't available
    def hookimpl(f):
        return f


def _get_prefix_from_context() -> str | None:
    """Extract the target prefix from conda's context."""
    try:
        from conda.base.context import context
        return context.target_prefix or context.root_prefix
    except Exception:
        return None


def _handle_post_install():
    """Called after conda install/create/update to install any new services."""
    prefix = _get_prefix_from_context()
    if not prefix:
        logger.debug("Could not determine conda prefix, skipping service install")
        return

    svc_dir = Path(prefix) / "services"
    if not svc_dir.is_dir():
        return

    json_files = list(svc_dir.glob("*.json"))
    if not json_files:
        return

    logger.info("conda-serviceinst: Found %d service definition(s)", len(json_files))

    from conda_serviceinst.api import install_services

    try:
        created = install_services(prefix)
        for p in created:
            logger.info("conda-serviceinst: Installed service -> %s", p)
    except Exception as exc:
        logger.warning("conda-serviceinst: Error installing services: %s", exc)


def _handle_pre_uninstall():
    """Called before conda remove to uninstall services."""
    prefix = _get_prefix_from_context()
    if not prefix:
        return

    svc_dir = Path(prefix) / "services"
    if not svc_dir.is_dir():
        return

    json_files = list(svc_dir.glob("*.json"))
    if not json_files:
        return

    logger.info("conda-serviceinst: Removing %d service definition(s)", len(json_files))

    from conda_serviceinst.api import uninstall_services

    try:
        uninstall_services(prefix)
    except Exception as exc:
        logger.warning("conda-serviceinst: Error removing services: %s", exc)


if HAS_CONDA_PLUGINS:
    @hookimpl
    def conda_post_commands():
        yield CondaPostCommand(
            name="serviceinst-post-install",
            action=_handle_post_install,
            run_for={"install", "create", "update"},
        )

    @hookimpl
    def conda_pre_commands():
        yield CondaPreCommand(
            name="serviceinst-pre-uninstall",
            action=_handle_pre_uninstall,
            run_for={"remove", "uninstall"},
        )
