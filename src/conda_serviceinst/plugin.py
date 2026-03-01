"""Conda plugin hooks for automatic service installation/removal.

Thin wrapper: shells out to the `serviceinst` Rust binary for actual work.
This keeps the conda plugin lightweight — all the cross-platform logic lives
in the standalone serviceinst crate, which pixi users also use directly.
"""

from __future__ import annotations

import logging
import shutil
import subprocess
from pathlib import Path

logger = logging.getLogger("conda_serviceinst")

try:
    from conda.plugins import CondaPostCommand, CondaPreCommand, hookimpl
    HAS_CONDA_PLUGINS = True
except ImportError:
    HAS_CONDA_PLUGINS = False

    def hookimpl(f):
        return f


def _get_prefix_from_context() -> str | None:
    try:
        from conda.base.context import context
        return context.target_prefix or context.root_prefix
    except Exception:
        return None


def _find_serviceinst() -> str | None:
    """Find the serviceinst binary."""
    # Check if it's on PATH
    path = shutil.which("serviceinst")
    if path:
        return path
    # Check common conda locations
    prefix = _get_prefix_from_context()
    if prefix:
        for candidate in [
            Path(prefix) / "bin" / "serviceinst",
            Path(prefix) / "Scripts" / "serviceinst.exe",
        ]:
            if candidate.exists():
                return str(candidate)
    return None


def _run_serviceinst(args: list[str]) -> None:
    binary = _find_serviceinst()
    if not binary:
        logger.debug("serviceinst binary not found, skipping")
        return
    cmd = [binary] + args
    logger.info("conda-serviceinst: Running %s", " ".join(cmd))
    try:
        result = subprocess.run(cmd, capture_output=True, text=True)
        if result.stdout:
            logger.info(result.stdout.rstrip())
        if result.returncode != 0 and result.stderr:
            logger.warning("conda-serviceinst: %s", result.stderr.rstrip())
    except Exception as exc:
        logger.warning("conda-serviceinst: Failed to run serviceinst: %s", exc)


def _handle_post_install():
    """Called after conda install/create/update."""
    prefix = _get_prefix_from_context()
    if not prefix:
        return

    svc_dir = Path(prefix) / "services"
    if not svc_dir.is_dir() or not list(svc_dir.glob("*.json")):
        return

    logger.info("conda-serviceinst: Found service definitions in %s", svc_dir)
    _run_serviceinst(["install", "--prefix", prefix])


def _handle_pre_uninstall():
    """Called before conda remove/uninstall."""
    prefix = _get_prefix_from_context()
    if not prefix:
        return

    svc_dir = Path(prefix) / "services"
    if not svc_dir.is_dir() or not list(svc_dir.glob("*.json")):
        return

    logger.info("conda-serviceinst: Removing services from %s", svc_dir)
    _run_serviceinst(["uninstall", "--prefix", prefix])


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
