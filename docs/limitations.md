# Limitations in railui 1.0

This page lists what railui 1.0 does not do, what is untested, and where the
release has sharp edges. Check this list before you rely on railui for real
data.

## Platform and UI

- **Linux only.** There are no macOS or Windows builds in 1.0.
- **Wayland is the tested session.** The X11 feature is enabled in the build,
  but the development machine did not have `libxkbcommon-x11`, so X11 window
  startup and input were not tested. Use Wayland if you can.
- **GPUI is pre-1.0.** railui pins `gpui =0.3.0`, `gpui_platform =0.3.0`, and
  `gpui-component =1.0.0`. GPUI API changes between versions are isolated in
  `railui-ui`, but updating GPUI is a deliberate change, not automatic.
- **No webview or browser mode.** railui is a native desktop app only.
- **Accessibility is not verified.** railui 1.0 has no screen-reader audit
  and no keyboard-only conformance pass.
- **Input method and non-Latin typing are not verified.** Text input comes
  from gpui-component, but typing with IMEs (for example Chinese or Japanese
  input methods), clipboard behavior, and focus traversal were not manually
  verified on this release.
- **Visual quality needs a human check.** Building and launching the app does
  not prove that layout, contrast, fonts, or clipping look right. If no one
  reviewed screenshots of your app, treat the visuals as unverified.
- **No date picker.** `datetime` fields are text inputs. Enter RFC 3339
  timestamps such as `2026-12-16T10:30:00Z`.
- **Very narrow windows.** The 24-column grid scales with window width. At
  very small widths, button labels use compact text and Studio top-bar titles
  and status paths truncate with ellipsis. Default window sizes are 1240×800
  for the runtime and 1400×900 for Studio.

## App model and data

- **Single user, local SQLite.** There is no server, login, user account,
  role, permission, token, sync, or multi-user conflict handling. Data lives
  in `<project>/railui.db` on one machine and is protected only by OS file
  permissions.
- **No relations.** There are no foreign keys, joins, embedded records, or
  relation fields. Every resource is a standalone table in 1.0.
- **No auth or public deployment mode.**
- **One screen per resource kind.** A resource has one `list`, one `new`, and
  one `edit` screen. Extra custom screens are not supported in 1.0.
- **Field changes are manual.** `railui generate resource` creates the first
  migration for a new resource. Adding or changing fields on an existing
  resource means editing `schema.json` and writing a migration by hand, then
  running `railui generate` and restarting the app.
- **No down migrations.** Applied migrations are immutable; make a new
  migration to correct a mistake.
- **No soft delete, trash, or undo after delete.** Delete removes the row.
  The form requires two clicks on Delete to reduce accidents.
- **Search limits.** FTS5 uses the `unicode61` tokenizer with prefix terms.
  Latin words and prefixes work. CJK text is not word-segmented: a whole CJK
  span may become one token, so substring search inside a CJK phrase can miss.
  Punctuation-only queries return no results. There are no custom ranking
  weights or fuzzy matching.
- **Paging and sort cost.** Lists are paged. Default sort is by id; with a
  search and no explicit sort, FTS rank is used. Sorting by an unindexed field
  over a large table can be slower than sorting by id or an indexed field.
- **Timestamps** are UTC ISO-8601 text with millisecond precision. The UI does
  not convert them to local time zones.

## Generated projects and building

- **Generated apps need the framework source tree.** `railui new` writes a
  path dependency on `crates/railui-runtime` inside your railui checkout. Keep
  that checkout available when you build. A crates.io release is not part of
  1.0.
- **The project folder is part of the app.** The generated `main.rs` passes
  `env!("CARGO_MANIFEST_DIR")` to the runtime. The built binary reads
  `schema.json`, `screens/`, `migrations/`, and `railui.db` from that project
  folder. Copying the binary alone to another machine does not give you a
  working app.
- **Do not create projects inside the railui checkout.** The checkout is a
  Cargo workspace for the framework crates. Create generated projects in a
  separate folder such as `/tmp/railui-shop`.
- **No installer, auto-update, or desktop menu integration.** Build output is
  a Cargo binary. Distribution packaging is a release task, not a runtime
  feature.
- **Compile time.** GPUI and gpui-component bring a large dependency tree. The
  first debug build of a project can take a while. Screen-only edits do not
  recompile Rust; changing actions or schema-related Rust does.
- **Generated models are not used by the dynamic runtime.** They are there
  for your Rust code and compile checks. Editing `schema.json` does not
  automatically connect typed models to the runtime's JSON records.

## Hot reload

- **Screens only.** Top-level `screens/*.json` files reload while the app runs.
  Changes to `schema.json`, Rust code, custom actions, migrations, or
  `Cargo.toml` need a restart. See [hot-reload.md](hot-reload.md) and the
  candidate phases in [ROADMAP.md](ROADMAP.md).
- **Content-hash polling.** About every 100 ms the runtime reads each
  `screens/*.json` file and hashes its contents. A same-size rewrite with an
  unchanged modification time is detected. Unreadable files are skipped, and a
  64-bit hash collision could in theory hide a change until the next edit.
  There are no kernel file events and no debounce. The target reload time is
  under 200 ms after a write, but exact write-to-repaint latency is not
  measured and is not guaranteed on a slow or busy machine.
- **Invalid edits keep the old screens.** A broken screen file shows an error
  banner and leaves the previous screens active. Validation covers the whole
  set, so one broken file blocks reload of every screen file. The watcher
  records the broken content and retries when the file changes again; fix the
  file to recover.
- **Non-atomic saves can flash an error.** Studio writes atomically, but an
  editor that truncates and rewrites a file can expose partial JSON before the
  final content is seen.
- **Removing the active screen** sends the app to the first resource's list
  screen, or an empty welcome page.
- **No state-preserving reload guarantees.** Form inputs are kept on reload
  where possible, but the contract covers screen definitions, not arbitrary
  in-flight state.

## Studio

- Single selection; no marquee, multi-select, groups, rotation, alignment
  guides, or arrow-key nudging. Snap is grid-only.
- No palette drag-to-canvas. Click a palette entry to add a node; drag
  existing nodes on the canvas.
- No rotation, no z-order commands (file order is z-order), no screen file
  creation, renaming, or deletion, and no schema or resource editing.
- No keyboard shortcuts in 1.0. Use the toolbar and inspector buttons for
  Save, Undo, Redo, Duplicate, and Delete.
- No close-window prompt for unsaved edits. Save before you close the window.
- Switching screens is refused while edits are dirty.
- External edits to the open file while you have unsaved edits cause a
  conflict. You must choose Overwrite or Discard; there is no automatic merge.
- One window only. No multi-user merge or simultaneous editing.
- Maximum 120 grid rows (3840 pixels). The canvas is not virtualized.
- Studio previews are static mock nodes. They do not prove the runtime's final
  rendering; check the running app.
- Studio is a separate binary. `railui studio` needs the `railui-studio` binary
  or the framework source tree for its Cargo fallback.

## Custom actions

- Actions are synchronous and run on the UI thread. Keep them short.
- `ActionContext` exposes the project folder, schema, resource name, and
  record id. It does not expose a repository handle in 1.0, so actions cannot
  run CRUD through the runtime's repository API. They can read files and the
  schema and return `ActionOutcome` values.
- Unknown custom action names pass screen validation and fail when clicked
  with an `Unknown action: <name>` banner.
- A Rust change needs an app restart; hot reload does not rebuild actions.
  Rust action hot swap is a candidate phase in [hot-reload.md](hot-reload.md),
  not a 1.0 feature.

## Performance

The 1.0 targets are cold start to window under 300 ms, idle memory under
100 MB, first search results over 100,000 rows under 50 ms, scrolling at 60 fps
minimum, save-to-visible under 30 ms, and screen reload under 200 ms. These are
goals, not guarantees.

- `railui bench` measures the data layer in a release build on temporary data.
  It does not measure typing latency, GPU presentation, or scroll frame rate.
- Debug-build timings and single informal runs are not evidence of a target
  pass.
- Real numbers depend on the machine, GPU driver, compositor, window size,
  and data shape. Record host details with any measurement you publish.
- Visual and scroll-smoothness checks need a person at a real desktop session.
  If those checks were not run, report them as unverified.

## Licensing

railui is Apache-2.0. GPUI and gpui-component are Apache-2.0; rusqlite is MIT;
bundled SQLite is public domain. Any binary distribution should include
`LICENSE`, `NOTICE`, and a license list generated from the final `Cargo.lock`.
See [licensing.md](licensing.md).
