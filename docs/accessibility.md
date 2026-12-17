# Accessibility and keyboard-only audit

Date: 2026-12-17. Scope: railui 1.0 Linux/Wayland UI plus the new Studio keyboard shortcuts and unsaved-edit recovery. This is an audit of the current tree, not a conformance certification.

## Method and labels

- **Method (verified):** Read `crates/railui-ui/src/{theme,widgets,lib}.rs`, `crates/railui-runtime/src/app.rs`, `crates/railui-studio/src/{app,state,canvas,panels}.rs`, `crates/railui-studio/tests/shortcuts.rs`, `docs/studio.md`, and `docs/limitations.md`; computed WCAG contrast ratios from `Theme::DARK` hex values; ran `cargo test -p railui-studio --test shortcuts` (6 passed, 0 failed, exit 0).
- **Not performed (unverified):** screen-reader/AT-SPI testing, WCAG conformance audit, IME/non-Latin typing, clipboard tests, live tab/focus traversal, high-DPI/font-scaling tests, or human usability testing.
- Labels: **verified** = read in cited code/test or computed from constants; **estimate** = inferred from layout values or common platform behavior; **unverified** = not tested here or depends on GPUI/gpui-component internals not inspected.

## At a glance

- **verified:** Studio has keyboard shortcuts for Save, Undo, Redo, Delete, and Escape with input-focus protection.
- **verified:** Runtime text fields come from gpui-component, but navigation, sorting, row opening, boolean toggles, and screen action buttons are pointer-only in railui's custom code. Custom controls are styled `div`s with click/pointer handlers; no focus handles, keyboard activation, ARIA/accessibility roles, or live-region APIs were found in custom source.
- **estimate:** A keyboard-only user cannot complete the core runtime CRUD flow and cannot do Studio layout editing beyond save/undo/redo/delete/escape.

## What exists today

### Studio shortcuts

`docs/studio.md` **Keyboard shortcuts** section and `crates/railui-studio/src/state.rs` (`StudioShortcut`, `resolve_shortcut`) implement and document:

| Keys | Action | Input-focused behavior |
|---|---|---|
| `Ctrl+S` | Save screen | Still handled while a text input is focused |
| `Ctrl+Z` | Undo | Ignored while a text input is focused |
| `Ctrl+Shift+Z`, `Ctrl+Y` | Redo | Ignored while a text input is focused |
| `Delete`, `Backspace` | Delete selected node | Ignored while a text input is focused |
| `Escape` | Cancel active drag (keep selection), else clear selection | Ignored while a text input is focused |

- **verified:** `StudioApp` installs an app-level keystroke interceptor (`crates/railui-studio/src/app.rs`: `install_shortcut_listener`, `on_keystroke`, `perform_shortcut`) and checks focused text inputs with `window.has_focused_input(cx)` plus `inspector_input_focused`. Handled shortcuts stop propagation; unhandled keys pass through.
- **verified:** `crates/railui-studio/tests/shortcuts.rs` covers Ctrl+S with and without input focus, Undo/Redo, Delete/Backspace/Escape, focus blocking, Alt-modified keys, and unrelated/plain keys (6 tests pass).
- **verified (live X11 smoke):** `python3 scripts/studio_smoke.py` runs Studio as an X11 client under Xwayland and exercises Delete, Ctrl+Z, Ctrl+Shift+Z, Ctrl+S, the dirty-close prompt interrupted with Escape, and clean close. It does not cover focus transitions between inspector inputs and canvas or text-input native Undo/Redo while focused; those remain **unverified**.

### Runtime and Studio controls, color, and contrast

- **verified:** Runtime forms, textareas, and search use gpui-component `Input`/`Textarea` with visible labels/placeholders (`crates/railui-runtime/src/app.rs`: `render_field_node`, `render_node`). No Enter-to-save, Escape-to-back, or other runtime key handler exists. Basic typing is expected from the widget; Tab order and focus visibility are **unverified**.
- **verified:** Runtime sidebar entries, **New/Save/Delete/Back** and custom-action buttons, table sort headers, rows, and boolean checkboxes use `.on_click` only. `railui-ui`'s `button` helper is a styled `div` with `.on_click`, no focus handle, tab index, or keyboard activation (`crates/railui-ui/src/widgets.rs`).
- **verified:** Studio toolbar buttons, screen/palette/layer entries, **Use default columns**, **Duplicate**, **Delete**, and conflict **Overwrite**/**Discard** are click-only elements. The canvas uses pointer down/move/up/up-out handlers; there is no arrow-key move/resize or keyboard node selection.
- **verified:** Runtime errors, validation messages, reload/schema notices are visible text in banners or inline field text (`error_banner`, `notice_banner`, `render_field_node`, `render`). Studio diagnostics/status are text too. Custom controls have no explicit focus styling (`.hover` only); gpui-component focus rings and tab behavior are **unverified**.
- **verified:** Custom colors come from `Theme::DARK` (`crates/railui-ui/src/theme.rs`). Ratios below are **verified computations** (WCAG relative luminance) from those hex values; rendered contrast (gpui-component inputs, hover states, transparency) is **unverified**.

| Pair | Hex values | Ratio |
|---|---|---:|
| `text` on `bg` / `panel` / `surface` | `#f1f5f9` on `#0f172a` / `#111827` / `#1e293b` | 16.30 / 16.19 / 13.35 |
| `muted` on `bg` / `panel` / `surface` | `#94a3b8` on `#0f172a` / `#111827` / `#1e293b` | 6.96 / 6.92 / 5.71 |
| `accent` on `bg` / `panel` / `surface` | `#38bdf8` on `#0f172a` / `#111827` / `#1e293b` | 8.33 / 8.28 / 6.83 |
| `accent_text` on `accent` / `danger` | `#08131f` on `#38bdf8` / `#f87171` | 8.73 / 6.76 |
| `danger` on `surface` / `bg` | `#f87171` on `#1e293b` / `#0f172a` | 5.29 / 6.45 |
| `success` on `surface` / `bg` | `#4ade80` on `#1e293b` / `#0f172a` | 8.40 / 10.25 |
| `border` on `bg` / `surface` | `#334155` on `#0f172a` / `#1e293b` | 1.72 / 1.41 |

- **verified:** All computed text pairs meet 4.5:1 for normal text. `border` is below 3:1 (**estimate:** weak boundary where a border is the only visible edge, such as secondary buttons and inputs). Indicators are not color-only in custom widgets: Studio's pill says `Saved`/`Unsaved`; banners and diagnostics contain text; the checkbox shows a check mark and `Yes`/`No`; sort headers append `^`/`v`; validation marks the field label and error text. Selection outline/handles (`crates/railui-studio/src/canvas.rs`) are accent shapes with no non-color cue, though the selected layer row and inspector also change (**estimate:** selection depends on visible color change).
- **verified:** Hover uses color changes; drag ghost is translucent accent (`rgba((accent << 8) | 0x2e)`, low alpha). No animation system was found in custom widgets; gpui-component motion internals are **unverified**. Only the dark theme is defined (`railui-ui::init` forces gpui-component dark); no light/high-contrast/system theme option exists. Font scaling, zoom, and high-DPI behavior are **unverified**.

## Gaps found, prioritized

### P0 — blockers for keyboard-only use

1. **Runtime is not operable by keyboard alone (verified).** A keyboard user cannot reach or activate sidebar resources, **New/Save/Delete/Back** or custom-action buttons, sort columns, open rows, toggle booleans, or confirm delete. No keyboard submit, cancel/back, or result-navigation path exists in `crates/railui-runtime/src/app.rs`.
2. **Studio keyboard-only editing is incomplete (verified).** Shortcuts cover Save/Undo/Redo/Delete/Escape only. No shortcuts exist for Duplicate, Prev/Next screen, Reload, Discard/Overwrite, adding a component, or selecting/moving/resizing nodes; the canvas is pointer-driven, and toolbar and panel controls are not focusable in railui's UI code.
3. **No accessible semantics or screen-reader path found (verified absence in custom source; GPUI exposure unverified).** No ARIA/role/label, accessibility-node, focus-handle, or live-region APIs appear in `railui-ui`, `railui-runtime`, or `railui-studio` source. Banners, notices, validation errors, and status messages are visual text only.

### P1 — usability and low-vision issues

4. **Focus visibility and tab order:** unknown for gpui-component inputs (**unverified**) and absent for custom controls (**verified**: no focus styling). Tab order, scroll-into-view, focus trapping, and keyboard dismissal were not tested.
5. **Low-contrast non-text boundaries and drag state (verified values; estimate impact):** `border` is 1.41:1 against `surface` and 1.72:1 against `bg`; drag ghost accent at alpha `0x2e` over `surface` is much lower than opaque accent. gpui-component input borders/placeholders were not measured.
6. **Small targets and compact text (verified constants; estimate usability):** Studio resize handles use a 10-pixel hit radius (`STUDIO_HANDLE_HIT_PX`), about a 20×20 px target, below the common 24×24 px minimum. Runtime rows are 34 px high; buttons use `text_xs` with tight padding, so height is **estimated** near or below 24 px. There is no larger-target mode.
7. **Unsaved-edit safety (verified after the recovery work landed):** Studio now writes automatic recovery snapshots under `.railui/recovery/` while dirty, restores them on open, and interrupts close with **Save & Close**, **Discard & Close**, and **Cancel** (`Escape` cancels the prompt). The prompt buttons themselves are still pointer-only, and snapshots refresh about every 300 ms, so the newest edits before a hard crash can be lost. See `docs/studio.md`.
8. **Error recovery is pointer-oriented (verified):** runtime validation banners and per-field errors are visible, but focus is not moved to the first error and there is no keyboard shortcut to retry, go back, or dismiss delete confirmation. Studio diagnostics are text lists; Save is reachable via Ctrl+S, but fixing a diagnostic may require selecting a node by pointer.
9. **IME and internationalization checks are unverified:** IME composition, non-Latin input, clipboard shortcuts, and focus traversal are listed as unverified in `docs/limitations.md` and were not exercised here. `datetime` fields are plain text inputs with an RFC 3339 hint, not a date picker (`docs/limitations.md`).

### P2 — platform and assistive-technology work

10. **No audit of GPUI/OS accessibility integration (unverified):** whether GPUI 0.3.0 on Wayland exposes an accessibility tree, and whether gpui-component inputs support screen readers, IME, or high-contrast themes, needs a separate investigation and a real desktop/AT-SPI test setup.

## Recommended work, in priority order

- **P0:** Make `railui-ui`'s button and clickable-row primitives focusable, keyboard-activatable (Enter/Space), and visibly focused; add runtime keyboard paths/focus order for sidebar, list, form submit/back, boolean toggles, and delete confirmation. Add Studio keyboard paths for screen switching, Duplicate, Reload/Discard, selecting nodes/layers, and component insertion; document new shortcuts.
- **P0/P1:** Add semantic roles, names, states, and live announcements for banners/status/validation if GPUI supports them; otherwise record screen reader support as unavailable rather than implied.
- **P1:** Raise `border` contrast for controls/panels; add an explicit focus ring token; enlarge resize-handle and compact-button targets; focus the first validation error; make close-prompt choices keyboard-activatable; add arrow-key move/resize and a keyboard-only test script; verify IME, clipboard, and Tab order on Wayland and X11. Evaluate high-contrast/system themes and font/DPI scaling with gpui-component.
- **P2:** Investigate AccessKit/AT-SPI support in pinned GPUI 0.3.0 and gpui-component, then run a screen-reader test (for example Orca on Linux/Wayland) with keyboard-only scenarios. Keep the `docs/limitations.md` accessibility warning until then.

## Verification record

- **Ran:** `cargo test -p railui-studio --test shortcuts` — 6 passed, 0 failed, exit 0; `python3 scripts/studio_smoke.py` — passed live X11 key-input checks for Delete, Ctrl+Z, Ctrl+Shift+Z, Ctrl+S, Escape on the dirty-close prompt, and clean close; Python WCAG contrast calculation over `Theme::DARK` hex values.
- **Read:** `crates/railui-ui/src/{theme,widgets,lib}.rs`, `crates/railui-runtime/src/app.rs`, `crates/railui-studio/src/{app,state,canvas,panels}.rs`, `crates/railui-studio/tests/shortcuts.rs`, `scripts/studio_smoke.py`, `docs/studio.md`, `docs/limitations.md`.
- **Searched:** custom UI source for ARIA/role/accessibility APIs, focus handles, tab indices, key handlers, and `KeyBinding`; none were found outside Studio's keystroke interceptor.
- **Not run:** screen reader/AT-SPI, IME, clipboard, focus traversal, high-DPI, X11-vs-Wayland accessibility comparison, or human usability testing. The live Studio smoke uses X11 under Xwayland only; Wayland-native key routing and text-input-native undo/redo while focused remain unverified.

See [studio.md](studio.md), [limitations.md](limitations.md), [visual-review.md](visual-review.md), and [ROADMAP.md](ROADMAP.md).
