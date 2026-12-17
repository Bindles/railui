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
