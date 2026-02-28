"""Tests for the CLI."""

import json
import sys
from pathlib import Path
from unittest.mock import patch

import pytest


class TestCLIValidate:
    def test_validate_valid_file(self, tmp_path):
        config = {
            "schema_version": 1,
            "services": [
                {"name": "test", "command": ["echo", "hello"]},
            ],
        }
        p = tmp_path / "test.json"
        p.write_text(json.dumps(config))

        from conda_serviceinst.cli import cmd_validate

        args = type("Args", (), {"file": str(p)})()
        cmd_validate(args)  # should not raise

    def test_validate_invalid_file(self, tmp_path):
        config = {"schema_version": 1, "services": [{"name": "bad"}]}
        p = tmp_path / "bad.json"
        p.write_text(json.dumps(config))

        from conda_serviceinst.cli import cmd_validate

        args = type("Args", (), {"file": str(p)})()
        with pytest.raises(SystemExit):
            cmd_validate(args)


@pytest.mark.skipif(sys.platform != "linux", reason="Linux-only")
class TestCLIGenerate:
    def test_generate_outputs_unit(self, tmp_path, capsys):
        config = {
            "schema_version": 1,
            "services": [
                {
                    "name": "gen-test",
                    "command": ["echo", "hello"],
                    "activate_environment": False,
                }
            ],
        }
        p = tmp_path / "test.json"
        p.write_text(json.dumps(config))

        from conda_serviceinst.cli import cmd_generate

        args = type("Args", (), {"prefix": str(tmp_path), "config": str(p)})()
        cmd_generate(args)

        captured = capsys.readouterr()
        assert "[Unit]" in captured.out
        assert "[Service]" in captured.out
        assert "ExecStart=echo hello" in captured.out
