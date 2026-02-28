"""Tests for Linux systemd backend — unit file generation."""

import os
import sys
from pathlib import Path
from unittest.mock import patch

import pytest

from conda_serviceinst.model import LinuxOptions, ServiceDefinition

# Skip entire module on non-Linux (but tests are still valid for CI)
pytestmark = pytest.mark.skipif(sys.platform != "linux", reason="Linux-only tests")


@pytest.fixture
def backend(tmp_path):
    from conda_serviceinst.platforms.linux import SystemdBackend

    prefix = str(tmp_path / "envs" / "test")
    os.makedirs(prefix, exist_ok=True)
    return SystemdBackend(prefix=prefix, env_name="test")


@pytest.fixture
def simple_service():
    return ServiceDefinition(
        name="test-worker",
        command=["/opt/conda/envs/test/bin/python", "-m", "worker"],
        description="Test worker",
        activate_environment=False,
        scope="user",
        restart_policy="on-failure",
        restart_delay_seconds=5,
    )


@pytest.fixture
def activated_service():
    return ServiceDefinition(
        name="activated-svc",
        command=["/opt/conda/envs/test/bin/python", "-m", "app"],
        description="Activated service",
        activate_environment=True,
        scope="user",
    )


class TestSystemdUnitGeneration:
    def test_basic_unit(self, backend, simple_service):
        unit = backend._generate_unit(simple_service)

        assert "[Unit]" in unit
        assert "Description=Test worker" in unit
        assert "[Service]" in unit
        assert "ExecStart=/opt/conda/envs/test/bin/python -m worker" in unit
        assert "Restart=on-failure" in unit
        assert "RestartSec=5" in unit
        assert "[Install]" in unit
        assert "WantedBy=default.target" in unit

    def test_activated_unit(self, backend, activated_service):
        unit = backend._generate_unit(activated_service)
        assert "conda shell.bash hook" in unit
        assert "conda activate" in unit
        assert "/bin/bash -lc" in unit

    def test_after_dependencies(self, backend):
        svc = ServiceDefinition(
            name="net-svc",
            command=["echo"],
            activate_environment=False,
            linux=LinuxOptions(after=["network-online.target", "postgresql.service"]),
        )
        unit = backend._generate_unit(svc)
        assert "After=network-online.target postgresql.service" in unit

    def test_environment_vars(self, backend):
        svc = ServiceDefinition(
            name="env-svc",
            command=["echo"],
            activate_environment=False,
            environment={"FOO": "bar", "BAZ": "qux"},
        )
        unit = backend._generate_unit(svc)
        assert "Environment=FOO=bar" in unit
        assert "Environment=BAZ=qux" in unit

    def test_extra_service_config(self, backend):
        svc = ServiceDefinition(
            name="extra-svc",
            command=["echo"],
            activate_environment=False,
            linux=LinuxOptions(extra_service_config={"MemoryMax": "2G", "Nice": "10"}),
        )
        unit = backend._generate_unit(svc)
        assert "MemoryMax=2G" in unit
        assert "Nice=10" in unit

    def test_log_to_file(self, backend):
        svc = ServiceDefinition(
            name="log-svc",
            command=["echo"],
            activate_environment=False,
            log_to_file=True,
        )
        unit = backend._generate_unit(svc)
        assert "StandardOutput=append:" in unit
        assert "log-svc.stdout.log" in unit
        assert "StandardError=append:" in unit

    def test_working_directory(self, backend):
        svc = ServiceDefinition(
            name="wd-svc",
            command=["echo"],
            activate_environment=False,
            working_directory="/opt/data",
        )
        unit = backend._generate_unit(svc)
        assert "WorkingDirectory=/opt/data" in unit

    def test_service_type(self, backend):
        svc = ServiceDefinition(
            name="oneshot-svc",
            command=["echo"],
            activate_environment=False,
            linux=LinuxOptions(type="oneshot"),
        )
        unit = backend._generate_unit(svc)
        assert "Type=oneshot" in unit


class TestSystemdInstallUninstall:
    def test_install_creates_unit_file(self, backend, simple_service, tmp_path):
        """Test that install writes the unit file (with mocked systemctl)."""
        user_unit_dir = tmp_path / ".config" / "systemd" / "user"

        with patch.dict(os.environ, {"XDG_CONFIG_HOME": str(tmp_path / ".config")}):
            with patch.object(backend, "_systemctl"):
                path = backend.install(simple_service)

        assert path.exists()
        content = path.read_text()
        assert "Description=Test worker" in content
        assert path.parent == user_unit_dir

    def test_uninstall_removes_unit_file(self, backend, simple_service, tmp_path):
        with patch.dict(os.environ, {"XDG_CONFIG_HOME": str(tmp_path / ".config")}):
            with patch.object(backend, "_systemctl"):
                path = backend.install(simple_service)
                assert path.exists()
                backend.uninstall(simple_service)
                assert not path.exists()
