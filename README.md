# serviceinst

Cross-platform service installer for conda and pixi packages.

A standalone Rust binary (+ thin conda plugin) that lets packages declare
background services via JSON, automatically creating platform-native service
configurations:

| Platform | Backend | User-level | System-level |
|----------|---------|------------|--------------|
| Linux | systemd unit files | `~/.config/systemd/user/` | `/etc/systemd/system/` |
| macOS | launchd plists | `~/Library/LaunchAgents/` | `/Library/LaunchDaemons/` |
| Windows | Scheduled Tasks | Task Scheduler (limited) | Task Scheduler (highest) |

## Architecture

```
┌─────────────────────────────────────────────────┐
│  serviceinst (Rust crate + CLI binary)          │
│  Cross-platform service file generation &       │
│  lifecycle management                           │
│                                                 │
│  ┌─────────┐  ┌─────────┐  ┌────────────────┐  │
│  │ systemd  │  │ launchd │  │ Windows Tasks  │  │
│  │ backend  │  │ backend │  │ backend        │  │
│  └─────────┘  └─────────┘  └────────────────┘  │
└────────────────────┬────────────────────────────┘
                     │
          ┌──────────┼──────────┐
          │          │          │
    ┌─────┴────┐  ┌──┴───┐  ┌──┴──────────┐
    │ pixi     │  │ conda│  │ direct CLI  │
    │ tasks    │  │plugin│  │ invocation  │
    └──────────┘  └──────┘  └─────────────┘
```

- **`serviceinst`** — standalone Rust binary. No Python dependency. Works with pixi, conda, or standalone.
- **`conda-serviceinst`** — thin Python package that registers conda plugin hooks. Shells out to the `serviceinst` binary.

## Quick Start

### With pixi (recommended)

Add to your `pixi.toml`:

```toml
[tasks]
postinstall = "serviceinst install --prefix $CONDA_PREFIX"
service-uninstall = "serviceinst uninstall --prefix $CONDA_PREFIX"
service-status = "serviceinst generate --config services/my-service.json --prefix $CONDA_PREFIX"
```

### With conda

```bash
conda install serviceinst conda-serviceinst
# Now any package that ships services/*.json will auto-install services
```

### Standalone

```bash
# Validate
serviceinst validate examples/simple-worker.service.json

# Dry-run: see what would be generated
serviceinst generate --config examples/inference-server.service.json --prefix /opt/conda/envs/ml

# Install
serviceinst install --prefix $CONDA_PREFIX

# Uninstall
serviceinst uninstall --prefix $CONDA_PREFIX
```

## Service Definition Format

Place a JSON file in `$PREFIX/services/` (or anywhere, and pass `--config`):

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
      "restart_delay_seconds": 3,
      "enable_on_install": true,
      "start_on_install": true,
      "environment": {
        "MODEL_PATH": "{{ PREFIX }}/share/models/default.gguf"
      },
      "linux": {
        "service_type": "exec",
        "after": ["network-online.target"],
        "extra_service_config": { "MemoryMax": "4G" }
      },
      "osx": {
        "keep_alive": true,
        "run_at_load": true
      },
      "win": {
        "task_type": "scheduled_task",
        "trigger": "at_logon"
      }
    }
  ]
}
```

### Key Fields

| Field | Default | Description |
|-------|---------|-------------|
| `name` | required | Service identifier |
| `command` | required | argv-style command. `{{ PREFIX }}` and `{{ ENV_NAME }}` are resolved. |
| `activate_environment` | `true` | Wrap in `conda activate` / `pixi shell-hook` |
| `scope` | `"user"` | `"user"` or `"system"` level service |
| `restart_policy` | `"on_failure"` | `"no"`, `"always"`, `"on_failure"`, `"on_abnormal"` |
| `enable_on_install` | `true` | Auto-start on boot/login |
| `start_on_install` | `false` | Start immediately after install |
| `environment` | `{}` | Extra env vars |
| `linux` / `osx` / `win` | | Platform-specific overrides |

## How It Works

Same pattern as [menuinst](https://github.com/conda/menuinst) / [rattler_menuinst](https://docs.rs/rattler_menuinst):

1. Package ships declarative JSON in `$PREFIX/services/*.json`
2. `serviceinst install` (triggered by pixi task, conda plugin, or manually) reads them
3. Platform backend generates native service artifacts (systemd unit / launchd plist / schtasks XML)
4. On uninstall, services are stopped and artifacts cleaned up

The activation wrapper is smart — it tries `conda shell.bash hook` first, then falls back to `pixi shell-hook`, so the same service definition works regardless of package manager.

## Development

```bash
# Build the Rust binary
cargo build

# Run tests (22 tests across model, systemd, launchd, and Windows backends)
cargo test

# Try it
cargo run --bin serviceinst -- validate examples/simple-worker.service.json
cargo run --bin serviceinst -- generate --config examples/inference-server.service.json
```
