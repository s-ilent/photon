# Vendored forks

## egui-phosphor 0.14.0 — `vendor/egui-phosphor`

**Why.** Photon uses the Phosphor icon font through `egui_phosphor::add_to_fonts`
and its icon constants. The latest upstream release (0.14.0) declares
`egui = "0.36"`; Photon is on egui 0.37. The source is API-compatible, so the
vendored copy only raises the requirement.

**The patch.** `vendor/egui-phosphor/Cargo.toml` carries one change against the
crates.io 0.14.0 manifest: `egui = { version = "0.37", default-features = false }`.
`src/`, `res/` and the licence files are upstream 0.14.0 unchanged
(`FontData::from_static` still exists in 0.37).

**Upgrading.** When upstream publishes a release that accepts egui 0.37:
1. Bump the `egui-phosphor` requirement in the root `Cargo.toml`.
2. Delete the `egui-phosphor` entry from `[patch.crates-io]` and the
   `vendor/egui-phosphor` directory.
3. `env cargo check --release --all-targets`; confirm `cargo tree -p photon -i
   egui-phosphor` names the registry version (cargo warns if a patch is unused).
