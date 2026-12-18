# Visual review — railui 1.0.0

Reviewed by: Buffy (coding agent) on 2026-12-16, from screenshots captured on
the Wayland/Hyprland test desktop with `grim`. This is an agent screenshot
review, not a human usability study.

Screenshots are kept in `docs/screenshots/`. On 2026-12-17 the original
full-desktop captures were cropped to the app window so unrelated desktop
windows are not shown. The `runtime-new`, `runtime-edit`, and `studio-reload`
images came from a narrow tiled window (517×524); the others are 1039×524.

| File | Source | What it shows |
|---|---|---|
| `runtime-full.png` | Release smoke/temp posts fixture, seeded with 6 rows | Runtime list screen with sidebar, search, New Post button, table |
| `runtime-new.png` | Release smoke, `RAILUI_START_SCREEN=posts.new` | New Post form with empty title, body, published checkbox, Save/Back |
| `runtime-edit.png` | Release smoke, seeded row, `RAILUI_START_SCREEN=posts.edit` | Edit Post form with loaded values, Save/Delete/Back |
| `studio-full.png` | Temp copy of studio demo fixture | Studio builder with toolbar, screens, components, canvas, inspector, status bar |
| `studio-reload.png` | Studio after an external edit to the open screen | Studio reloaded the file and kept the inspector title input updated |
| `runtime-reload.png` | Live reload check | Runtime after title change with green reload banner |
| `runtime-reload-error.png` | Live reload check | Runtime after invalid JSON with red error banner and old screen kept |

## What was reviewed

- **Runtime list (`runtime-full.png`)**: The dark theme is readable. The
  sidebar shows `Posts`, the page title is `Posts`, the search placeholder is
  visible, the `New Post` button is clear, and the table headers `Title` and
  `Published` align with six rows of text and `Yes`/`No` values. No table text
  is clipped or overlapping in the captured width. The temp project folder
  name wraps across two lines in the narrow sidebar header; this is an
  artifact of the long temporary folder name, not of normal project names.
- **Runtime new form (`runtime-new.png`)**: The `New Post` heading, `Title`
  input, `Body` text area, `Published` checkbox with `No`, and `Save`/`Back`
  buttons are visible and readable. Button labels are complete after the
  compact button sizing change.
- **Runtime edit form (`runtime-edit.png`)**: The `Edit Post` heading loads
  `Release check` in the title input, `Body text for the edit form` in the
  text area, and a checked `Yes` checkbox. `Save`, `Delete`, and `Back` labels
  are complete. The long body text wraps inside the text area without
  overlapping the checkbox or buttons.
- **Studio builder (`studio-full.png`)**: The top bar shows screen navigation,
  undo/redo, save/discard/reload, and a saved badge. The screens list
  (`posts.edit`, `posts.list`, `posts.new`), component palette, 24-column grid
  canvas with search/button/table preview, inspector title field, and status
  path are readable. The table preview draws placeholder columns and rows and
  matches the screen bounds. Because the compositor tiled the window to about
  1016×508, the palette continues below `Table` and the Layers section is
  below the visible fold; the left panel and inspector both have vertical
  scrolling (`overflow_y_scroll`), so those sections are reachable by
  scrolling. The default Studio window opens at 1400×900; that size was not
  captured.
- **Studio external reload (`studio-reload.png`)**: After the open screen file
  was edited externally, the screen list and canvas updated to the new title
  (`Posts reloaded externally`), the status bar showed `Reloaded from disk.`,
  and the inspector still showed the `Title` input with the new title. This
  verifies the fix for the inspector disappearing after a clean external
  reload. At the tiled width, the top-bar title and status path truncate with
  ellipsis; all toolbar buttons remain visible.
- **Reload success (`runtime-reload.png`)**: After editing the screen file,
  the title changed to `Posts reloaded live` and a green `Screens reloaded`
  banner appeared above the content without overlapping the search or table.
  The fixture had no seed rows (`No records yet`).
- **Reload error (`runtime-reload-error.png`)**: Invalid JSON produced a red
  banner with the file path and parse error. The banner wraps to two lines
  cleanly inside the content width, and the old title and layout stay active.

## Not reviewed / unverified

- Runtime validation error banners and per-field error messages, delete
  confirmation state, custom action banners, and search/sort/paging
  interactions.
- Studio selected-node outline and resize handles, drag ghost, Duplicate and
  Delete buttons, inspector for non-title nodes, Diagnostics panel, and
  conflict banner visuals.
- Pointer drag and resize feel, text focus rings, IME composition, clipboard,
  hover states, scroll smoothness/frame rate, high-DPI scaling, and X11.
- Studio at its default 1400×900 window size, and any window larger than the
  compositor's tiled size.

## Outcome

No blocking visual defect was found in the seven screenshots that were viewed.
The narrow tiled windows (~500–1016 px wide) required compact button sizing;
after that change, runtime form buttons and Studio toolbar buttons show full
labels. Non-blocking observations: the narrow-window sidebar project-name wrap
in the temp runtime fixture, palette/Layers needing a scroll at about 508 px
height, and Studio top-bar title/status-path ellipsis at narrow width. The
unreviewed states above remain unverified and should be checked by a person
before treating the visuals as production-ready.

## 2026-12-17 default-size state review

Reviewed by: Buffy (coding agent) on 2026-12-17 from screenshots at the
default window sizes. This section supplements the earlier review above; the
seven original narrow captures stay in place as history. It is an agent
screenshot review, not a human usability study.

The seven state captures were produced by `python3 scripts/capture_review.py`
(requires built `target/debug/roadmap` and `target/debug/railui-studio`
binaries plus `sway`, `swaymsg`, `Xwayland`, `grim`, `libX11`, and `libXtst`).
The Studio close-prompt capture was produced by
`python3 scripts/studio_smoke.py --screenshot docs/screenshots/studio-close-prompt-1400x900.png`. Each state ran
in a fresh temporary project copy inside an isolated headless Sway + Xwayland
session, with the output size equal to the app's default window size: the
runtime at 1240×800 and Studio at 1400×900. Both apps were X11 clients under
Xwayland, and pointer events were injected with XTest. Temporary directories,
editor windows, and processes were cleaned up after capture.

| File | State | Size | What it shows |
|---|---|---|---|
| `runtime-new-1240x800.png` | Runtime new form for the roadmap example (`RAILUI_START_SCREEN=tasks.new`) | 1240×800 | Sidebar with `Tasks`; `New Task` heading; empty Title and Phase fields; default `planned` status and priority `2`; empty Details area; help text; Save and Back buttons |
| `runtime-edit-1240x800.png` | Runtime edit form for a seeded roadmap task (`RAILUI_START_SCREEN=tasks.edit`) | 1240×800 | Loaded title `macOS and Windows review`, phase `Distribution`, status `done`, priority `3`, and Details text including the appended Done note; Save, Mark Done, Reopen, Delete, and Back buttons; help text including the reload note |
| `runtime-error-1240x800.png` | Runtime validation error after clicking Save with required Title and Phase empty | 1240×800 | Red banner `Please fix the highlighted fields.`; red Title and Phase label rows with inline `Title is required` and `Phase is required` messages; empty inputs; Save and Back still visible |
| `studio-selected-1400x900.png` | Studio with the Search node selected | 1400×900 | Full top bar (`Saved`); all screens, component kinds, and layers visible; canvas with Search selected; selection outline and east/south/south-east handles; inspector showing `Search · search-1` and its Placeholder input; Duplicate and Delete buttons |
| `studio-drag-1400x900.png` | Studio mid-drag, with the pointer button held while moving the Search node | 1400×900 | Search still drawn at its original position; translucent drag target with cyan outline and handles near the bottom of the page; `Saved` badge; inspector and Layers still show Search |
| `studio-resize-1400x900.png` | Studio mid-resize, with the pointer button held on the Search node's east handle | 1400×900 | Preview width extended two columns; selection outline and handles on the new bounds; original Search content stays at the left; `Saved` badge |
| `studio-conflict-1400x900.png` | Studio conflict after committing the move and editing the screen file externally | 1400×900 | Red `Unsaved` badge; moved Search node selected below the table; status bar shows red `File changed on disk. Choose Overwrite or Discard.` with red Overwrite and Discard buttons; inspector and Layers stay populated |
| `studio-close-prompt-1400x900.png` | Studio dirty-close prompt from `python3 scripts/studio_smoke.py --screenshot docs/screenshots/studio-close-prompt-1400x900.png` | 1400×900 | Dimmed Studio behind a centered `Unsaved changes` dialog asking `Save changes to posts.list before closing?` with `Save & Close`, `Discard & Close`, and `Cancel` buttons; status bar shows `Save or discard your changes before closing.` |

### What was reviewed

- **Runtime new form (`runtime-new-1240x800.png`)**: The default-size layout is
  spacious and readable. The sidebar shows `roadmap` on one clean line and the
  active `Tasks` entry. The `New Task` heading, five labels, default values
  (`planned`, `2`), fields, two-column help text, and `Save`/`Back` buttons are
  all visible with no clipping or overlap. There is no required-field marker on
  Title or Phase before submitting.
- **Runtime edit form (`runtime-edit-1240x800.png`)**: The recaptured seeded
  record loads with the title on one line, phase `Distribution`, status `done`
  (this seeded task is complete), and priority `3`. The Details text wraps
  inside its field and shows the appended Done note through `Linux-`; the
  remaining text is below the visible area of the three-line text field, with
  no overlap on the buttons. `Save`, `Mark Done`, `Reopen`, `Delete`, and
  `Back` labels are complete and separated into two rows. The right-hand note
  `Mark Done/Reopen reload the saved row.` is readable, though it is the only
  on-screen warning that these actions can replace unsaved form edits.
- **Runtime validation error (`runtime-error-1240x800.png`)**: Clicking Save with
  empty required fields shows the full-width red error banner under the header;
  the form moves down cleanly and all controls remain visible. **Finding, fixed
  and recaptured:** the first capture showed only the generic banner and red
  Title/Phase labels; the per-field messages were clipped below the inputs in
  the 64 px field boxes. The runtime now shows each field error in the label
  row, and the recaptured screenshot was re-reviewed: `Title is required` and
  `Phase is required` are visible in red beside the labels with no overlap or
  clipping. The unrelated labels (Status, Priority, Details) keep their normal
  muted color.
- **Studio selected state (`studio-selected-1400x900.png`)**: At the default
  1400×900 size, the previous narrow-window problems are gone: every toolbar
  button label fits, all seven component kinds and the whole Layers list are
  visible without scrolling, and the inspector shows the Search node's
  Placeholder input plus Duplicate/Delete. The cyan selection border and three
  resize handles sit cleanly on the Search node. The bottom-left file path is
  truncated with an ellipsis because of the long temporary directory path
  (`/tmp/railui-capture-review-…`), not because of the default window width.
- **Studio drag state (`studio-drag-1400x900.png`)**: The drag preview is clear:
  a translucent cyan-outlined target with handles appears at the snapped
  destination below the table while the original Search node remains rendered
  at its source position. The `Saved` badge correctly remains unchanged while
  the drag is not committed. The inspector and Layers highlight stays on
  Search. The preview contains no dragged content (only tint/outline), which is
  understandable but could be mistaken for an empty slot at a glance.
- **Studio resize state (`studio-resize-1400x900.png`)**: Dragging the east
  handle shows the preview extending two columns to the right, with the outline
  and handles on the new bounds. The overlap with the original node is darker
  than the newly added extension; the boundary is still easy to read, and the
  Search content stays anchored at the left. The `Saved` badge stays in place
  during the uncommitted preview.
- **Studio conflict state (`studio-conflict-1400x900.png`)**: After the move
  commits, the top bar changes to the red `Unsaved` badge, and the moved Search
  node is selected below the table. After the external file edit, the status
  bar shows the red message `File changed on disk. Choose Overwrite or
  Discard.` and both action buttons (`Overwrite` red, `Discard` secondary) fit
  cleanly at the right. The path truncates earlier to make room, with no
  overlap. The inspector and Layers remain usable.

### Not verified in this review

- Pointer drag/resize feel, snapping feel, hover states, text focus rings,
  keyboard shortcuts, IME composition, clipboard behavior, high-DPI scaling,
  and scroll smoothness/frame rate.
- This ran apps as X11 clients under Xwayland in isolated headless Sway, not a
  full desktop X11 session or another compositor. Window decoration, focus
  policy, and desktop integration were not reviewed.
- Runtime states not captured at default size: list screen, delete confirmation,
  custom action messages, search/sort/paging feedback, and reload/error banners
  (reload states have the older narrow captures above).
- Studio states not captured: Diagnostics panel, Duplicate/Delete button
  results, validation-blocked save, Overwrite/Discard click results, and
  external clean reload at default size (the older narrow `studio-reload.png`
  covers that interaction). Screen reader output and accessibility semantics
  were not tested.

A separate X11 artifact, `x11-session-1240x800.png`, was captured by
`python3 scripts/x11_smoke.py --screenshot docs/screenshots/x11-session-1240x800.png`
(release shop as a pure X11 client under Xwayland, 1240×800): it shows the list
screen after a pointer/keyboard-created row `x11 smoke`, a live title reload
with the green `Screens reloaded in 0 ms` notice, and the green
`schema.json changed. Restart the app to apply schema changes.` notice. The
title, both notices, table header, and saved row are readable with no overlap;
the long `schema.json changed` message fits on one line at this width.

The Studio dirty-close prompt (`studio-close-prompt-1400x900.png`, captured by
`scripts/studio_smoke.py`) was also viewed: the dimmed background, centered
`Unsaved changes` dialog, question text, and all three button labels are
readable with no overlap or clipping.

### Outcome

All seven default-size captures, the Studio close-prompt capture, and the X11
session artifact were viewed and match their intended states. The per-field validation message clipping found in
the first error capture was fixed in the runtime (field errors now render in
the label row) and the recaptured screenshot was re-reviewed. No blocking
layout defect remains in the Studio states or runtime new/edit/error captures.
The new captures cover the runtime validation error and Studio
selection/drag/resize/conflict visuals that the earlier review listed as
unreviewed; pointer feel, input methods, accessibility, and real-desktop
behavior remain unverified and should be checked by a person before treating
the visuals as production-ready.

## 2026-12-18 post-1.0 schema and runtime list review

Reviewed by: Buffy (coding agent) on 2026-12-18 from fresh captures produced by
`scripts/capture_review.py` (runtime list, runtime new/edit/error, Studio
selected/drag/resize/conflict), a temporary dialog-capture script (Studio New
resource, Add field, Rename table, New screen), and the existing
`studio_smoke.py` close-prompt capture. All ran as X11 clients under Xwayland
in isolated headless Sway sessions at the default window sizes (runtime
1240×800, Studio 1400×900). This is an agent screenshot review, not a human
usability study.

| File | State | What it shows |
|---|---|---|
| `runtime-list-1240x800.png` | Roadmap example `tasks.list` with seeded SQLite rows | Sidebar with `roadmap` and `Tasks`; `Tasklist / Roadmap` title; Search tasks field; New Task button; Title, Phase, Status, Priority columns with 14 readable rows; helper text below the table |
| `studio-selected-1400x900.png` (refreshed) | Studio with the new Schema panel and Search selected | Screens New/Rename/Delete; + Resource; `Post (posts)` with + Field and Rename table; components; canvas with Search selection outline and handles; inspector |
| `studio-drag-1400x900.png` (refreshed) | Studio mid-drag with the Schema panel | Same layout with the drag target near the bottom; Saved badge; inspector and Layers stay on Search |
| `studio-resize-1400x900.png` (refreshed) | Studio mid-resize with the Schema panel | Preview widened two columns; handles on the new bounds; Saved badge |
| `studio-conflict-1400x900.png` (refreshed) | Studio conflict with the Schema panel | Red Unsaved badge; red `File changed on disk. Choose Overwrite or Discard.` status with both buttons; Schema panel still visible |
| `studio-new-resource-1400x900.png` | New resource dialog | Title, Resource name, Table (optional), First field name, Type: text button with hint, description line, Cancel and Create resource |
| `studio-add-field-1400x900.png` | Add field dialog | Title, `Resource: Post`, Field name, Default (optional), Type: text button, Required/Unique/In list/Searchable toggles, helper copy, Cancel and Add field |
| `studio-rename-table-1400x900.png` | Rename table dialog | Title, explanation of screen-id/file moves and SQLite/FTS rename, New table name input prefilled `posts`, helper copy, Cancel and Rename table |
| `studio-new-screen-1400x900.png` | New screen dialog | Title and missing default screen choice `Post — new screen` with Cancel |
| `studio-close-prompt-1400x900.png` | Studio dirty-close prompt (existing capture, re-viewed) | Dimmed Studio with centered Unsaved changes dialog and Save & Close / Discard & Close / Cancel |

### What was reviewed

- **Runtime list (`runtime-list-1240x800.png`)**: The default-size list is
  readable with no clipped headers or row text, the search field and New Task
  button sit cleanly on one row, and the table fits the content width.
- **Studio with the Schema panel (`studio-selected-1400x900.png`)**: The new
  Screens actions and Schema panel fit above the component palette without
  clipping. All seven component kinds and Layers remain visible. The `+ Field`
  and `Rename table` buttons on the `Post (posts)` row fit at 1400×900; the
  Rename table label sits close to the panel edge, so a non-blocking polish
  watch item is to keep those labels short if more actions are added.
- **Schema dialogs**: All four dialogs are legible, centered over the dimmed
  Studio, and fit inside 1400×900 without clipping. Field labels, inputs, type
  buttons, flag toggles, descriptive copy, and primary/cancel actions are all
  visible. The New screen dialog shows the single missing screen choice.
- **Refreshed Studio states (drag, resize, conflict)**: The earlier findings
  hold with the Schema panel in place; no new overlap or clipping was seen.

### Not verified in this review

- Native runtime chrome for relations (joined display cells, missing-reference
  errors) and soft delete/trash (Trash toggle, restored banner, purge
  confirmation) was not captured in a native window; those features are
  covered by automated tests, and the browser demo on the site simulates them.
- Live keyboard/drag interaction inside the new schema dialogs (they have
  state tests plus these static captures); pointer feel, focus rings, IME,
  high-DPI scaling, and screen readers remain unverified.
- Runtime delete confirmation, custom action banners, and search/sort/paging
  feedback were not re-captured.

### Outcome

No blocking visual defect was found in the 2026-12-18 captures. The only
layout observation is the tight `Rename table` label in the Schema row. Native
soft-delete/trash and relation-cell visuals remain unverified and should be
checked by a person before relying on them.
