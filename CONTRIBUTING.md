# Contributing to 2nd Brain

Thank you for contributing to **2nd Brain**.

## Development Workflow

1. Fork or branch from `main`.
2. Keep changes focused and well-scoped.
3. Add or update unit/integration tests for every behavioral change.
4. Run all verification checks before opening a pull request:
   ```bash
   npx tsc --noEmit
   npm test -- --run
   npm run build
   cd src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
   ```
5. Ensure no user data, secrets, or OS-specific absolute paths are committed.

## Coding Conventions

- **Rust:** Follow `rustfmt` defaults and keep `clippy --all-targets -- -D warnings` clean. Prefer explicit error propagation over silent fallbacks.
- **TypeScript / React:** Strict TypeScript (`tsc --noEmit`), typed IPC wrappers in `src/api/ipc.ts`, and Vitest tests under `src/__tests__/`.
- **Safety:** Preserve path containment, symlink rejection, vault-epoch validation, and non-destructive deletion safeguards.
