"""CLI for manually managing conda-serviceinst services.

Usage:
    python -m conda_serviceinst install [--prefix PATH] [--config FILE]
    python -m conda_serviceinst uninstall [--prefix PATH] [--config FILE]
    python -m conda_serviceinst status [--prefix PATH] [--config FILE]
    python -m conda_serviceinst validate FILE
"""

from __future__ import annotations

import argparse
import json
import logging
import sys
from pathlib import Path


def _get_default_prefix() -> str:
    """Try to detect the active conda prefix."""
    import os
    return os.environ.get("CONDA_PREFIX", sys.prefix)


def cmd_install(args):
    from conda_serviceinst.api import install_services

    prefix = args.prefix or _get_default_prefix()
    config = Path(args.config) if args.config else None
    print(f"Installing services from prefix: {prefix}")

    created = install_services(prefix, config_path=config)
    for p in created:
        print(f"  Created: {p}")
    print(f"Done. {len(created)} service(s) installed.")


def cmd_uninstall(args):
    from conda_serviceinst.api import uninstall_services

    prefix = args.prefix or _get_default_prefix()
    config = Path(args.config) if args.config else None
    print(f"Uninstalling services from prefix: {prefix}")

    uninstall_services(prefix, config_path=config)
    print("Done.")


def cmd_status(args):
    from conda_serviceinst.api import service_status

    prefix = args.prefix or _get_default_prefix()
    config = Path(args.config) if args.config else None

    results = service_status(prefix, config_path=config)
    if not results:
        print("No services found.")
        return

    for info in results:
        print(f"\n--- {info.get('name', 'unknown')} ---")
        for k, v in info.items():
            if k != "name":
                print(f"  {k}: {v}")


def cmd_validate(args):
    from conda_serviceinst.model import load_service_config

    path = Path(args.file)
    try:
        config = load_service_config(path, validate=True)
        print(f"Valid! Found {len(config.services)} service(s):")
        for svc in config.services:
            print(f"  - {svc.name}: {' '.join(svc.command)}")
    except Exception as e:
        print(f"Validation failed: {e}", file=sys.stderr)
        sys.exit(1)


def cmd_generate(args):
    """Generate platform service files without installing/enabling them."""
    from conda_serviceinst.api import get_backend
    from conda_serviceinst.model import current_platform, load_service_config

    prefix = args.prefix or _get_default_prefix()
    config = load_service_config(Path(args.config), validate=True)
    backend = get_backend(prefix)
    plat = current_platform()

    print(f"Platform: {plat}")
    print(f"Prefix: {prefix}")
    print()

    for svc in config.services:
        resolved = svc.resolve_placeholders(prefix)
        if plat == "linux":
            from conda_serviceinst.platforms.linux import SystemdBackend
            content = backend._generate_unit(resolved)
            print(f"# {svc.name} -> systemd unit file")
            print(content)
        elif plat == "osx":
            import plistlib
            from conda_serviceinst.platforms.osx import LaunchdBackend
            plist_data = backend._generate_plist(resolved)
            print(f"# {svc.name} -> launchd plist")
            print(plistlib.dumps(plist_data).decode())
        elif plat == "win":
            from conda_serviceinst.platforms.win import WindowsTaskBackend
            xml_content = backend._generate_task_xml(resolved)
            print(f"# {svc.name} -> Windows task XML")
            print(xml_content)


def main():
    parser = argparse.ArgumentParser(
        prog="conda-serviceinst",
        description="Manage cross-platform services for conda packages",
    )
    parser.add_argument("-v", "--verbose", action="store_true")
    sub = parser.add_subparsers(dest="command", required=True)

    # install
    p_install = sub.add_parser("install", help="Install services")
    p_install.add_argument("--prefix", help="Conda prefix path")
    p_install.add_argument("--config", help="Specific service JSON file")

    # uninstall
    p_uninstall = sub.add_parser("uninstall", help="Uninstall services")
    p_uninstall.add_argument("--prefix", help="Conda prefix path")
    p_uninstall.add_argument("--config", help="Specific service JSON file")

    # status
    p_status = sub.add_parser("status", help="Show service status")
    p_status.add_argument("--prefix", help="Conda prefix path")
    p_status.add_argument("--config", help="Specific service JSON file")

    # validate
    p_validate = sub.add_parser("validate", help="Validate a service JSON file")
    p_validate.add_argument("file", help="Path to service JSON file")

    # generate (dry-run)
    p_generate = sub.add_parser("generate", help="Generate service files (dry-run)")
    p_generate.add_argument("--prefix", help="Conda prefix path")
    p_generate.add_argument("--config", required=True, help="Service JSON file")

    args = parser.parse_args()

    if args.verbose:
        logging.basicConfig(level=logging.DEBUG)
    else:
        logging.basicConfig(level=logging.INFO)

    commands = {
        "install": cmd_install,
        "uninstall": cmd_uninstall,
        "status": cmd_status,
        "validate": cmd_validate,
        "generate": cmd_generate,
    }
    commands[args.command](args)


if __name__ == "__main__":
    main()
