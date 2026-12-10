# ByteCraft project instructions

Read [the master specification](ByteCraft_Codex_Master_Spec.md) and [the project plan](docs/project-plan.md) at the start of implementation work. The specification governs the frozen 70-tool scope. The plan records approved direction and proposed decisions. Update the plan when the owner approves a material change.

- Use one branch named `BYCR-<number>` per feature, starting at `BYCR-1` and incrementing without reuse. Check local and available remote branches before assigning a number. Start from the reviewed integration branch and retain the configured Git identity.
- Keep processing local and CPU-capable. Expose typed Rust operations through Tauri and keep core processing independent of the desktop shell.
- Treat inputs as untrusted. Use bounded execution, cancellable jobs, explicit output collision policy, validated temporary outputs, and safe publication. Preserve originals by default.
- Run the relevant Rust and frontend checks and report actual outcomes. Use real files and verify output. Record platform-specific gaps explicitly.
- Obtain owner review of the architecture and dependency proposals before starting implementation. Keep the 70 tool IDs stable after adoption.
