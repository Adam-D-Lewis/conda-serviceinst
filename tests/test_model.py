"""Tests for the service definition model and schema validation."""

import json
from pathlib import Path

import pytest

from conda_serviceinst.model import (
    LinuxOptions,
    MacOSOptions,
    ServiceDefinition,
    WindowsOptions,
    load_service_config,
)

EXAMPLES_DIR = Path(__file__).parent.parent / "examples"


def _minimal_config():
    return {
        "schema_version": 1,
        "services": [
            {
                "name": "test-svc",
                "command": ["{{ PREFIX }}/bin/python", "-m", "myapp"],
            }
        ],
    }


class TestServiceDefinition:
    def test_resolve_placeholders(self):
        svc = ServiceDefinition(
            name="test",
            command=["{{ PREFIX }}/bin/python", "-m", "app"],
            working_directory="{{ PREFIX }}/data",
            environment={"DATA": "{{ PREFIX }}/var", "NAME": "{{ ENV_NAME }}"},
        )
        resolved = svc.resolve_placeholders("/opt/conda/envs/myenv", "myenv")

        assert resolved.command == ["/opt/conda/envs/myenv/bin/python", "-m", "app"]
        assert resolved.working_directory == "/opt/conda/envs/myenv/data"
        assert resolved.environment["DATA"] == "/opt/conda/envs/myenv/var"
        assert resolved.environment["NAME"] == "myenv"

    def test_resolve_placeholders_env_name_from_prefix(self):
        svc = ServiceDefinition(
            name="test",
            command=["echo", "{{ ENV_NAME }}"],
        )
        resolved = svc.resolve_placeholders("/opt/conda/envs/myenv")
        assert resolved.command == ["echo", "myenv"]

    def test_defaults(self):
        svc = ServiceDefinition(name="x", command=["echo"])
        assert svc.activate_environment is True
        assert svc.scope == "user"
        assert svc.restart_policy == "on-failure"
        assert svc.restart_delay_seconds == 5
        assert svc.start_on_install is False
        assert svc.enable_on_install is True
        assert svc.log_to_file is False


class TestLoadServiceConfig:
    def test_load_simple_worker(self):
        config = load_service_config(EXAMPLES_DIR / "simple-worker.service.json")
        assert config.schema_version == 1
        assert config.package_name == "my-worker-package"
        assert len(config.services) == 1
        svc = config.services[0]
        assert svc.name == "my-worker"
        assert svc.restart_delay_seconds == 10
        assert svc.linux.after == ["network-online.target"]
        assert svc.osx.throttle_interval == 30
        assert svc.win.trigger == "at_logon"

    def test_load_multi_service(self):
        config = load_service_config(EXAMPLES_DIR / "multi-service.service.json")
        assert len(config.services) == 2
        names = [s.name for s in config.services]
        assert "my-platform-api" in names
        assert "my-platform-worker" in names

    def test_load_inference_server(self):
        config = load_service_config(EXAMPLES_DIR / "inference-server.service.json")
        svc = config.services[0]
        assert svc.name == "inference-api"
        assert svc.restart_policy == "always"
        assert svc.linux.extra_service_config["MemoryMax"] == "4G"

    def test_invalid_schema_raises(self, tmp_path):
        bad = {"schema_version": 1, "services": [{"name": "bad"}]}  # missing command
        p = tmp_path / "bad.json"
        p.write_text(json.dumps(bad))
        with pytest.raises(Exception):
            load_service_config(p, validate=True)

    def test_invalid_name_pattern(self, tmp_path):
        bad = {
            "schema_version": 1,
            "services": [{"name": "123-bad-start", "command": ["echo"]}],
        }
        p = tmp_path / "bad.json"
        p.write_text(json.dumps(bad))
        with pytest.raises(Exception):
            load_service_config(p, validate=True)

    def test_skip_validation(self, tmp_path):
        """When validate=False, even bad data loads."""
        data = {
            "schema_version": 1,
            "services": [{"name": "test", "command": ["echo", "hi"]}],
        }
        p = tmp_path / "ok.json"
        p.write_text(json.dumps(data))
        config = load_service_config(p, validate=False)
        assert len(config.services) == 1
