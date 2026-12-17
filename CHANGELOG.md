# Changelog

All notable changes to railui are documented here. The project follows a
simple `MAJOR.MINOR.PATCH` scheme during its early life.

## 1.0.0 — 2026-12-16

First release. Linux/Wayland native desktop framework for single-user CRUD
apps, built with Rust and GPUI 0.3.0.

### Added

- `railui-core`: schema and resource model, validation, screen document and
  node types, 24×32 grid geometry, clamping and move/resize rules, JSON file
  loaders, and atomic writes.
- `railui-data`: bundled SQLite storage, checksummed SQL migrations, CRUD,
  field validation, unique checks, FTS5 search with triggers, sorting, paging,
  and a 100,000-row benchmark.
- `railui-codegen`: project scaffolding, resource generator, default list/new/
  edit screens, migration DDL, and typed Rust models.
- `railui-ui`: pinned GPUI wrapper, dark theme, grid-to-pixel math, buttons,
  banners, gpui-component text inputs, and a static preview renderer.
- `railui-runtime`: native app shell with sidebar, search/sort/paged list
  table, create/edit forms, built-in and custom Rust actions, error banners,
  and live `screens/*.json` reload with error fallback.
- `railui-studio`: separate freeform screen builder with palette, draggable
  grid-snapped nodes, resize handles, layers, inspector, undo/redo, atomic save,
  and external-change conflict handling.
- `railui-cli`: `new`, `generate resource`, `generate`, `dev`, `studio`,
  `migrate`, `build`, `doctor`, and `bench`, with documented exit codes.
- `examples/shop`: generated Posts example project in the workspace.
- Documentation set: README, quickstart, CLI/schema/screen/studio/actions/
  architecture/limitations/licensing guides, canonical roadmap, performance
  and visual-review reports, and release instructions.
- Release tooling: `scripts/smoke_ui.sh`, `scripts/gen_third_party_notices.py`,
  and `scripts/release.sh`; release tarball layout with framework crates,
  template project, docs, notices, and SHA-256 checksum.

### Changed and fixed during close-out

- Studio documentation now describes the actual button-driven interaction;
  keyboard shortcuts are documented as not present in 1.0.
- `docs/cli.md` now shows the real positional Studio fallback invocation, and
  `docs/schema-format.md` shows the correct `field:type:default=<json>` syntax
  and current generated-model header.
- `railui doctor` is now read-only: it does not create `railui.db` or apply
  migrations, reports pending migrations as a failure, and tells the user to
  run `railui migrate`.
- Studio refreshes the inspector after a clean external screen reload instead
  of dropping the inspector controls.
- Shared button sizing is more compact so runtime form buttons and Studio
  toolbar buttons keep full labels at narrow tiled window widths; Studio
  top-bar titles and status paths truncate with ellipsis.
- Added a runtime CRUD state-flow test covering list, new/edit forms,
  validation, save, delete, custom actions, and valid/invalid screen reload.
- Removed unused `thiserror` from `railui-codegen`, unused CLI scaffolding,
  and unused Studio drag-preview fields; `cargo check --workspace
  --all-targets` is warning-free.
- Generated Rust models include `#[allow(dead_code)]` so generated projects
  build without unused-struct warnings.

### Follow-up, 2026-12-17

- `ScreenWatcher` now fingerprints `screens/*.json` by 64-bit FNV-1a content
  hash instead of modification time and length, so same-size rewrites with an
  unchanged modification time are detected. Added
  `watch::tests::detects_same_size_rewrite_with_unchanged_mtime`; the workspace
  suite is now 82 tests, 0 failed.
- `RAILUI_TRACE=1` now also prints `railui: screen reload attempt took N ms`
  for each detected change. This measures the reload work, not write-to-repaint
  latency.
- Added [docs/hot-reload.md](docs/hot-reload.md): 1.0 behavior, limits,
  Iron-informed design notes, and a dedicated roadmap category.
- Upgraded the generated project README template and
  [examples/shop/README.md](examples/shop/README.md) with run commands, project
  files, live reload behavior, and framework links.
- Published the source repository at <https://github.com/Bindles/railui> and the
  1.0.0 GitHub release with the Linux tarball and checksum. Crates are not
  published to crates.io.
- Added GitHub Actions CI (`.github/workflows/ci.yml`) running formatting, an
  all-targets check, and the workspace tests on Linux. Added core
  tests for the shipped `examples/shop` project, atomic writes, and loader
  error paths; the workspace suite is now 85 tests.

### Known limitations

See [docs/limitations.md](docs/limitations.md) and
[docs/performance.md](docs/performance.md). In short: Linux only, Wayland
tested and X11 untested; no relations, auth, multi-user, sync, or crates.io
publishing; generated apps keep a path dependency on the framework source
tree and keep project files at the build-time `CARGO_MANIFEST_DIR`; Studio has
no keyboard shortcuts; accessibility and IME behavior are unverified; idle
memory (~187 MB RSS; PSS varied ~98–112 MB across runs) misses the 100 MB
target on RSS and is borderline on PSS; scroll frame rate, full UI save
latency, and exact reload latency are not measured.
