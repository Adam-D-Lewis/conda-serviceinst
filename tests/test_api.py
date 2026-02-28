"""Tests for the high-level API and service discovery."""

import json
import os
import sys
from pathlib import Path
from unittest.mock import MagicMock, patch

import pytest

from conda_serviceinst.api import find_service_definitions, install_services, uninstall_services


@pytest.fixture
def fake_prefix(tmp_path):
    """Create a fake conda prefix with a service definition."""
    prefix = tmp_path / "envs" / "test"
    svc_dir = prefix / "services"
    svc_dir.mkdir(parents=True)

    config = {
        "schema_version": 1,
        "package_name": "test-pkg",
        "services": [
            {
                "name": "test-svc",
                "command": [str(prefix / "bin" / "python"), "-m", "testapp"],
                "description": "Test service",
                "activate_environment": False,
                "scope": "user",
            }
        ],
    }
    (svc_dir / "test-pkg.json").write_text(json.dumps(config))
    return str(prefix)


class TestFindServiceDefinitions:
    def test_finds_json_files(self, fake_prefix):
        found = find_service_definitions(fake_prefix)
        assert len(found) == 1
        assert found[0].name == "test-pkg.json"

    def test_empty_prefix(self, tmp_path):
        found = find_service_definitions(str(tmp_path / "nonexistent"))
        assert found == []


@pytest.mark.skipif(sys.platform != "linux", reason="Linux-only")
class TestInstallServices:
    def test_install_from_prefix(self, fake_prefix, tmp_path):
        with patch.dict(os.environ, {"XDG_CONFIG_HOME": str(tmp_path / ".config")}):
            with patch("conda_serviceinst.platforms.linux.SystemdBackend._systemctl"):
                created = install_services(fake_prefix)

        assert len(created) == 1
        assert created[0].exists()
        content = created[0].read_text()
        assert "Description=Test service" in content

    def test_uninstall_from_prefix(self, fake_prefix, tmp_path):
        with patch.dict(os.environ, {"XDG_CONFIG_HOME": str(tmp_path / ".config")}):
            with patch("conda_serviceinst.platforms.linux.SystemdBackend._systemctl"):
                created = install_services(fake_prefix)
                assert created[0].exists()
                uninstall_services(fake_prefix)
                assert not created[0].exists()
