# ByteCraft

ByteCraft is a local desktop application for converting, compressing, and organizing files on Windows and Linux. The [master specification](ByteCraft_Codex_Master_Spec.md) and [project plan](docs/project-plan.md) describe the v0.1 scope and development status.

## Desktop development

Install the Node and Rust versions declared in `.nvmrc` and `rust-toolchain.toml`. Install the [Tauri prerequisites for your platform](https://v2.tauri.app/start/prerequisites/).

```sh
cd apps/desktop
npm ci
npm run tauri -- dev
```

Run `npm run build` followed by `npm test` to verify the static export. Use `npm run tauri -- build --no-bundle` to build a native executable. The initial shell verifies the connection to the Rust core by displaying its version. File processing arrives in later feature branches.
