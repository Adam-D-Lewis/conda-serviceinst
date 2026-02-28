# conda-serviceinst

Declarative cross-platform service installation for conda packages.

A conda plugin that lets packages declare background services (daemons) via JSON,
automatically creating the appropriate platform-native service configuration:

| Platform | Backend | User-level | System-level |
|----------|---------|------------|--------------|
| Linux | systemd unit files | `~/.config/systemd/user/` | `/etc/systemd/system/` |
| macOS | launchd plists | `~/Library/LaunchAgents/` | `/Library/LaunchDaemons/` |
| Windows | Scheduled Tasks | Task Scheduler (limited) | Task Scheduler (highest) |

## Quick Start

### 1. Add a service definition to your conda package

Place a JSON file in `$PREFIX/services/` during package build:

```json
{
  "schema_version": 1,
  "package_name": "my-inference-server",
  "services": [
    {
      "name": "inference-api",
      "description": "Local ML inference HTTP server",
      "command": ["{{ PREFIX }}/bin/python", "-m", "uvicorn", "app:main", "--port", "8080"],
      "activate_environment": true,
      "scope": "user",
      "restart_policy": "on-failure",
      "enable_on_install": true,
      "start_on_install": true
    }
  ]
}
```

### 2. Install the package

```bash
conda install my-inference-server
# conda-serviceinst automatically detects the service definition
# and creates a systemd user unit / launchd agent / Windows scheduled task
```

### 3. Manual management

```bash
# Validate a service definition
python -m conda_serviceinst validate examples/simple-worker.service.json

# Generate service files (dry-run)
python -m conda_serviceinst generate --config examples/simple-worker.service.json

# Install/uninstall manually
python -m conda_serviceinst install --prefix $CONDA_PREFIX
python -m conda_serviceinst uninstall --prefix $CONDA_PREFIX

# Check status
python -m conda_serviceinst status --prefix $CONDA_PREFIX
```

## How It Works

This follows the same architectural pattern as [menuinst](https://github.com/conda/menuinst):

1. **Package ships declarative JSON** in `$PREFIX/services/*.json`
2. **Conda plugin detects** the files at install/remove time
3. **Platform backend generates** native service artifacts
4. **On uninstall**, services are stopped and artifacts cleaned up

The key difference from menuinst is that services have richer lifecycle management
(start/stop/enable/disable/restart) and require conda environment activation wrapping
so the service process runs with the correct PATH and dependencies.

## Schema

See `src/conda_serviceinst/schemas/service-1.schema.json` for the full JSON schema.

Key fields:
- `name` — service identifier
- `command` — argv-style command, supports `{{ PREFIX }}` and `{{ ENV_NAME }}` placeholders
- `activate_environment` — wrap command in `conda activate` (default: true)
- `scope` — `"user"` or `"system"` level service
- `restart_policy` — `"no"`, `"always"`, `"on-failure"`, `"on-abnormal"`
- `linux` / `osx` / `win` — platform-specific overrides

## Development

```bash
pip install -e ".[dev]"
pytest
```
