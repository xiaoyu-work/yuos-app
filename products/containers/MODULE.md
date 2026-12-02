# Containers Product

Own the `container-manager` App's fourteen MCP tools.

| Path | Responsibility |
| --- | --- |
| `apps/container-manager/app.json` | Runtime choices, namespace condition, confirmation and observe/control scopes |
| `apps/container-manager/main.py` | Direct `docker`/`podman`/`nerdctl` CLI calls as the user |
| `apps/container-manager/server.py` | Direct SDK MCP handlers |
| `package.json` | Product-owned staging and test inputs |

`podman` runs rootless as the user, `docker` uses the user's Docker socket
access and `containerd` uses `nerdctl --namespace`. `podman-root` needs root
and runs through `pkexec podman` (polkit `org.freedesktop.policykit.exec`).
Removal requires explicit confirmation. Runtime errors are returned unchanged.

```bash
python3 tools/stage.py containers --root build/containers-stage
```