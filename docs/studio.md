# Studio guide

Studio is the freeform drag-and-drop screen builder for railui. It edits the
JSON files in `screens/` and previews the layout on the same 24-column grid the
runtime uses. It does not run data queries or custom actions.

```bash
railui studio
railui studio --project /tmp/railui-shop --screen posts.list
```

`--project` defaults to the current directory. `--screen` selects a screen id
such as `posts.list`. If you omit it, Studio uses the last screen saved in
`.railui/studio.json`, then the first screen sorted by id.

All screen files must parse and pass validation when Studio opens. An invalid
file stops startup with its path and errors. Studio does not create, rename,
or delete screen files.

## Window layout

```text
+--------------------------------------------------------------------------+
| Top bar: Prev/Next screen | Undo | Redo | Save | Discard | Reload        |
+------------+-----------------------------------------------+-------------+
| Left 240px | Center: scrollable 24-column canvas           | Right 300px |
|  Screens   |   grid lines, nodes, selection outlines       |  Inspector  |
|  Components|   drag ghost and snapped target outline       |  Diagnostics|
|  Layers    |                                               |             |
+------------+-----------------------------------------------+-------------+
| Status bar: file path | saved or dirty | message or conflict             |
+--------------------------------------------------------------------------+
```

- **Screens** lists the project's screens sorted by id. Clicking a screen
  switches to it. While edits are unsaved, switching is refused; save or
  discard first.
- **Components** has one palette entry for each node kind: Heading, Text,
  Field, Button, Search, Table, and Divider. Clicking one adds it to the
  canvas at the first free grid slot. Dragging from the palette is not in 1.0.
- **Layers** lists nodes topmost first. The last node in the file draws on
  top. Click a layer to select its node.
- **Canvas** draws nodes in file order, then the selection outline, handles,
  and any drag preview. Nodes may overlap.
- **Inspector** edits the selected node, or the screen title when nothing is
  selected. It also lists validation diagnostics.
- **Top bar** has Prev/Next screen, Undo, Redo, Save, Discard, and Reload.
  Reload is available when the screen is clean. When there is a disk conflict,
  the top bar shows **Overwrite** and **Discard** buttons.

The status bar shows the screen file path, saved/dirty state, and the latest
message. Closing with unsaved edits opens an in-app prompt described under
[Unsaved edits and recovery](#unsaved-edits-and-recovery).

## Canvas and grid

The grid is fixed at 24 columns and 32-pixel rows. The page can hold up to 120
rows (3840 pixels). Column width is `page_width / 24`, so the page scales with
the window width. There is no horizontal scrolling; the canvas scrolls
vertically.

- Node `rect` values are in grid units. All moves and resizes snap to the grid.
- Clamping keeps nodes inside columns `0..24` and rows `0..120`.
- Each node kind has a minimum size:

| Kind | Minimum | Default when added |
|---|---|---|
| Heading | `4x1` | `8x1` |
| Text | `3x1` | `8x2` |
| Field | `4x2` | `8x2` |
| Button | `3x2` | `4x2` |
| Search | `4x2` | `8x2` |
| Table | `8x4` | `22x12` |
| Divider | `2x1` | `22x1` |

A new node gets an id such as `heading-1`, `field-2`, or `table-1`. The
number is the smallest positive number not already used for that kind.

Default properties:

- Heading: text `Heading`.
- Text: text `Text`.
- Field: binds to the first declared field on the resource, or an empty
  binding if there is none. Label is unset.
- Button: on a list screen, label `New` and action `new_record`; on new/edit
  screens, label `Save` and action `save_record`.
- Search: placeholder `Search`.
- Table: no explicit columns, so the runtime uses the resource's `in_list`
  fields.
- Divider: no properties.

Adding a node that is not allowed on the current screen kind is possible, but
validation reports it and Save is blocked until you fix or delete it. For
example, a Field node cannot stay on a list screen.

## Selecting, moving, and resizing

- Click a node to select it. Click empty canvas to clear the selection.
- Click a node and drag to move it. The node keeps its grab offset, snaps to
  grid cells, and clamps so the whole node stays in bounds. A ghost rectangle
  shows the target; the screen changes only when you release the pointer.
- A click without a cell change only selects the node. It does not add an undo
  step and does not mark the screen dirty.
- A selected node has three resize handles: east edge, south edge, and
  south-east corner. Each has a 10-pixel hit area. Dragging a handle resizes
  from the top-left anchor and respects the minimum size, the 24-column edge,
  and the 120-row limit. The preview updates during the drag and commits once
  on release.
- If the pointer leaves the canvas or the release happens outside it, the drag
  is cancelled and the screen stays unchanged.
- Hit testing checks the selected node's handles first, then nodes topmost
  first, then empty canvas.

## Inspector

With no node selected, the inspector edits the screen title.

With a node selected, the inspector shows only the properties for its kind:

| Node | Editable fields |
|---|---|
| Heading, Text | `text` |
| Field | `field` binding as text, optional `label` text |
| Button | `label` and `action` text (the five reserved actions or a custom action name) |
| Search | `placeholder` |
| Table | comma-separated column names, or **Use default columns** for the `in_list` fields |
| Divider | no properties; use the Duplicate and Delete buttons below the inspector |

Setting a field label to an empty value stores no label, so the schema label is
used. Clearing the table column list or pressing **Use default columns**
switches back to the default columns. Field names, actions, and columns are
plain text inputs; validation reports unknown fields or action names and
blocks Save while any exist. Validation diagnostics appear in the inspector.

Other actions:

- **Delete** removes the selected node and clears the selection.
- **Duplicate** copies the selected node with a new id, the same properties,
  a position shifted by one column and one row (clamped), and selects the
  copy. Overlap is allowed.

## Undo, redo, and dirty state

- Undo restores the screen and selection from up to 64 snapshots. Redo is
  cleared when you make a new edit.
- Undo and redo do not write to disk.
- Consecutive text edits to the same property (for example typing a heading)
  share one undo step. Changing selection, starting a drag, saving, switching
  screens, or undoing resets that group. Non-text edits get their own step.
- The dirty state compares the current screen's canonical pretty JSON with the
  last saved JSON. If you undo back to the saved state, the screen becomes
  clean again. Selecting a node never makes the screen dirty.
- If you try to close the window with unsaved edits, Studio interrupts the
  close and shows an in-app prompt with **Save & Close**, **Discard & Close**,
  and **Cancel**. Clean windows close immediately.

## Unsaved edits and recovery

Studio writes an automatic recovery snapshot while the open screen has unsaved
edits:

- The snapshot is `.railui/recovery/<screen-id>.json` inside the project (for
  example `.railui/recovery/posts.list.json`). The folder is ignored by git.
- While the screen is dirty, Studio checks for changed edits about every
  300 ms and writes the snapshot atomically when the content changed. A clean
  screen clears the snapshot.
- The snapshot stores the unsaved screen, the last saved JSON, and the disk
  bytes it was based on. It never overwrites the screen file.

When Studio opens a screen, it checks that screen's recovery snapshot:

- If the snapshot is valid, differs from the file on disk, and is based on the
  current disk file, Studio opens with the recovered screen as unsaved edits.
  The status bar shows `Recovered unsaved edits.` Selection is cleared, undo
  and redo start empty, and validation diagnostics are recalculated.
- If the screen file changed on disk since the snapshot was written, Studio
  opens the recovered screen as unsaved edits in conflict. The status bar
  warns that the file changed and shows **Overwrite** and **Discard**.
- If the recovered screen matches the file on disk, the snapshot is redundant
  and is removed. Corrupt or schema-invalid snapshots are ignored and Studio
  opens the disk screen normally.
- Saving, overwriting, discarding, reloading from disk, or switching screens
  clears the snapshot. A recovery snapshot is stored per screen; switching to
  a screen with a recovery snapshot restores it the same way as opening it.

When a close is interrupted because of unsaved edits, the prompt offers:

- **Save & Close** saves the current screen and closes only when the save
  succeeds. Validation errors or a disk conflict keep the window open and show
  the error in the status bar; resolve them first.
- **Discard & Close** reloads the file from disk, clears recovery, and closes.
- **Cancel** (or `Escape`) closes the prompt and keeps editing.

Recovery is per screen and per project. It does not survive a schema change
that makes the snapshot invalid, and edits newer than the last snapshot (up to
about 300 ms) can be lost in a hard crash.

## Saving

Save validates the screen. If validation fails, nothing is written and the
diagnostics stay visible. If validation passes, Studio writes pretty JSON
(two-space indent, one trailing newline) to a temporary file in `screens/` and
renames it over the screen file.

A successful save updates the saved bytes, clears the dirty state, clears the
recovery snapshot, and records the screen in `.railui/studio.json`. The
running `railui dev` app reloads the valid file without a restart (target under
200 ms after the write; see [limitations.md](limitations.md)).

## External changes and conflicts

Studio polls the open screen file about every 300 ms.

- If the file on disk matches what Studio last saw, nothing happens.
- If the file changed on disk while your screen is clean, Studio reloads the
  file automatically. History and selection reset to the disk version.
- If the file changed on disk while you have unsaved edits, Studio shows a
  conflict. It keeps your edits in memory and does not overwrite either side.
  This also applies right after reopening a recovered snapshot whose base disk
  file has changed.
- While conflicted, a normal Save is refused. Choose **Overwrite** to write
  your version over the disk file, or **Discard** to reload the disk version
  and lose your edits and recovery snapshot.
- **Reload** reloads the open file when the screen is clean. While dirty, use
  **Discard** instead.

## Keyboard shortcuts

| Keys | Action |
|---|---|
| `Ctrl+S` | Save the current screen. Works even while an inspector text input has focus. |
| `Ctrl+Z` | Undo. Ignored while an inspector text input has focus. |
| `Ctrl+Shift+Z` or `Ctrl+Y` | Redo. Ignored while an inspector text input has focus. |
| `Delete` or `Backspace` | Delete the selected node. With no selection, the status bar shows "Select a component first." Ignored while an inspector text input has focus. |
| `Escape` | While a move or resize drag is active, cancel the drag and keep the selection. Otherwise clear the selection. Ignored while an inspector text input has focus. |

While an inspector text input has focus, only `Ctrl+S` is intercepted; `Ctrl+Z`,
`Ctrl+Shift+Z`, `Ctrl+Y`, `Delete`, `Backspace`, and `Escape` reach the text
input as normal editing keys. Alt-modified keys and unrelated keys are not
intercepted. The toolbar and inspector buttons remain available for every
command. Arrow-key nudging is not in 1.0.

`python3 scripts/studio_smoke.py` is a live X11 smoke test under isolated
Sway + Xwayland. It selects a node and checks Delete, Ctrl+Z, Ctrl+Shift+Z,
Ctrl+S, the recovery snapshot, the dirty-close prompt with Escape cancel, and
clean close. The prompt's buttons are still pointer-only.

## Preview vs runtime

Studio's canvas is a static preview from `railui-ui`: it draws headings, text,
mock inputs, buttons, search fields, table headers with sample rows, and
dividers inside the real node bounds. It does not run queries or actions.
Icons, table sample rows, and control spacing are approximate. Always check
the final look in the running app.

## Limits in 1.0

- Single selection only; no marquee, multi-select, groups, rotation, or
  alignment guides. Grid lines and grid snap are the only alignment tools.
- No palette drag-to-canvas; click a component to add it.
- No z-order commands; node order is the order in the screen file.
- No creation, deletion, or renaming of screen files, and no schema editing.
- One window; no simultaneous editing of the same project.
- Automatic recovery keeps one snapshot per screen under `.railui/recovery/`
  and refreshes it about every 300 ms while dirty; the newest edits before a
  hard crash can be lost. Corrupt or schema-invalid snapshots are ignored.
- Screens can grow to 120 rows. Studio does not virtualize its canvas; very
  large screens may feel slower than small ones.
