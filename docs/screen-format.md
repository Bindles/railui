# Screen format

Screens are JSON files in `<project>/screens/`. A screen is one page inside
the runtime's app chrome (sidebar and top bar). Each page is a freeform layout
on a fixed 24-column grid. Nodes can overlap; the last node in the array draws
on top.

railui 1.0 supports exactly three screens per resource:

| Kind | File name | Screen id | Purpose |
|---|---|---|---|
| `list` | `screens/<table>.list.json` | `<table>.list` | Search, create button, table of rows |
| `new` | `screens/<table>.new.json` | `<table>.new` | Blank create form |
| `edit` | `screens/<table>.edit.json` | `<table>.edit` | Edit form for one row |

For the `Post` resource with table `posts`, the files are
`screens/posts.list.json`, `screens/posts.new.json`, and
`screens/posts.edit.json`.

## Screen object

```json
{
  "version": 1,
  "id": "posts.list",
  "kind": "list",
  "resource": "Post",
  "title": "Posts",
  "grid": { "cols": 24, "row_height": 32 },
  "nodes": []
}
```

| Key | Rules |
|---|---|
| `version` | Must be `1`. |
| `id` | Must be `<table>.<kind>`. Must match the file name (`posts.list.json` holds `posts.list`). |
| `kind` | `list`, `new`, or `edit`. |
| `resource` | The resource `name` from `schema.json`, for example `Post`. |
| `title` | Non-blank display title. The page heading is usually a `heading` node. |
| `grid` | Must be exactly `{ "cols": 24, "row_height": 32 }`. |
| `nodes` | Array of layout nodes. May be empty only before validation; see rules below. |

Unknown top-level keys are rejected.

## Geometry

- 24 columns across the page content width. Column width in pixels is
  `page_width / 24`, so columns grow and shrink with the window.
- Rows are 32 pixels high. `y` and `h` are row counts.
- Maximum page height is 120 rows (3840 pixels).
- The page origin is the top-left of the content area, inside the app chrome.
- A node `rect` is `{ "x": …, "y": …, "w": …, "h": … }` in grid units.
  `x` and `y` are integers `>= 0`; `w` and `h` must be at least the node's
  minimum size; `x + w <= 24` and `y + h <= 120`.
- Nodes may overlap. Studio snaps moves and resizes to whole grid cells.

## Node kinds

Every node has `id`, `kind`, `rect`, and the properties for its kind:

```json
{ "id": "table-1", "kind": "table", "rect": { "x": 1, "y": 6, "w": 22, "h": 14 }, "columns": ["title", "published"] }
```

Node ids must be unique in the screen and match `^[a-z][a-z0-9-]*$`.

| Kind | Properties | Min size | Studio default | Allowed on |
|---|---|---|---|---|
| `heading` | `text` (non-blank) | `4x1` | `8x1` | all screens |
| `text` | `text` (non-blank) | `3x1` | `8x2` | all screens |
| `field` | `field` (existing field name), optional `label` (non-blank) | `4x2` | `8x2` | `new`, `edit` |
| `button` | `label` (non-blank), `action` (valid action name) | `3x2` | `4x2` | all screens |
| `search` | optional `placeholder` (non-blank if set) | `4x2` | `8x2` | `list` |
| `table` | optional `columns` (non-empty array of existing field names); omitted means the fields with `in_list` | `8x4` | `22x12` | `list` |
| `divider` | none | `2x1` | `22x1` | all screens |

Notes:

- A `field` node binds to a field on the screen's resource. It renders a
  label and the matching control: single-line input for `text`, `integer`,
  `float`, and `datetime`; a text area for `long_text`; a checkbox for
  `boolean`. `label` overrides the field's label from `schema.json`.
- A `table` node renders columns from `columns`, or from the resource's
  `in_list` fields when `columns` is omitted. An explicit empty array is
  invalid.
- A `search` node is used on list screens. If more than one search node
  exists, the first hosts the search input.
- A `table` node on a list screen opens the `edit` screen when a row is
  clicked. Extra table nodes show a message.
- Buttons accept the reserved actions below or a custom action name.
- `field` nodes are not allowed on a list screen. `search` and `table` nodes
  are not allowed on form screens.
- Screens can contain any number of headings, text nodes, buttons, and
  dividers.

## Actions

Reserved actions:

| Action | Where | What it does |
|---|---|---|
| `new_record` | list | Opens `<table>.new` |
| `save_record` | new, edit | Validates and saves the form; goes to the list |
| `delete_record` | edit | Two-click confirm, deletes the row, goes to the list |
| `back` | any | Goes to the resource list |
| `refresh` | any | Reloads the current list or record |

Other actions use the name of a registered Rust action. Names must match
`^[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)?$` — one lowercase snake_case name, or
two joined by a dot, for example `posts.archive`.

The validator accepts unknown custom action names. If a button calls a name
that is not registered at runtime, the app shows a banner
`Unknown action: <name>` and changes no data. See [actions.md](actions.md).

## Validation rules

`validate_screen` enforces:

1. `version == 1`, `grid == {cols: 24, row_height: 32}`, non-blank `title`,
   and an existing `resource`.
2. `id` equals `<resource.table>.<kind>`, and the file stem equals `id`.
3. Node ids are unique and match `^[a-z][a-z0-9-]*$`.
4. Each node's rect is inside `0..24` columns and `0..120` rows, and at least
   the minimum size for its kind.
5. Node properties are non-blank where required; `field` and `columns` refer
   to fields that exist on the resource.
6. `field` nodes appear only on `new` and `edit`; `search` and `table` nodes
   appear only on `list`.
7. A `list` screen has at least one `table` node.
8. A `new` or `edit` screen has at least one `field` node and at least one
   button with action `save_record`.

Common error codes: `RAILUI_SCREEN_JSON`, `RAILUI_SCREEN_VERSION`,
`RAILUI_SCREEN_GRID`, `RAILUI_SCREEN_ID`, `RAILUI_SCREEN_RESOURCE`,
`RAILUI_SCREEN_TITLE`, `RAILUI_NODE_ID`, `RAILUI_NODE_DUPLICATE_ID`,
`RAILUI_NODE_RECT`, `RAILUI_NODE_TEXT`, `RAILUI_NODE_FIELD`,
`RAILUI_NODE_ACTION`, `RAILUI_NODE_COLUMNS`, `RAILUI_NODE_KIND_MISMATCH`,
`RAILUI_SCREEN_NO_TABLE`, `RAILUI_SCREEN_NO_FIELD`, `RAILUI_SCREEN_NO_SAVE`.
Errors print as `error[CODE] path: message`.

## List example

```json
{
  "version": 1,
  "id": "posts.list",
  "kind": "list",
  "resource": "Post",
  "title": "Posts",
  "grid": { "cols": 24, "row_height": 32 },
  "nodes": [
    {
      "id": "heading-1",
      "kind": "heading",
      "rect": { "x": 1, "y": 0, "w": 10, "h": 2 },
      "text": "Posts"
    },
    {
      "id": "search-1",
      "kind": "search",
      "rect": { "x": 1, "y": 3, "w": 8, "h": 2 },
      "placeholder": "Search posts"
    },
    {
      "id": "new-1",
      "kind": "button",
      "rect": { "x": 17, "y": 3, "w": 6, "h": 2 },
      "label": "New Post",
      "action": "new_record"
    },
    {
      "id": "table-1",
      "kind": "table",
      "rect": { "x": 1, "y": 6, "w": 22, "h": 14 },
      "columns": ["title", "published"]
    }
  ]
}
```

## Edit example

```json
{
  "version": 1,
  "id": "posts.edit",
  "kind": "edit",
  "resource": "Post",
  "title": "Edit Post",
  "grid": { "cols": 24, "row_height": 32 },
  "nodes": [
    {
      "id": "heading-1",
      "kind": "heading",
      "rect": { "x": 1, "y": 0, "w": 14, "h": 2 },
      "text": "Edit Post"
    },
    {
      "id": "field-1",
      "kind": "field",
      "rect": { "x": 1, "y": 2, "w": 14, "h": 2 },
      "field": "title"
    },
    {
      "id": "field-2",
      "kind": "field",
      "rect": { "x": 1, "y": 4, "w": 14, "h": 3 },
      "field": "body"
    },
    {
      "id": "field-3",
      "kind": "field",
      "rect": { "x": 1, "y": 7, "w": 14, "h": 2 },
      "field": "published"
    },
    {
      "id": "save-1",
      "kind": "button",
      "rect": { "x": 1, "y": 10, "w": 4, "h": 2 },
      "label": "Save",
      "action": "save_record"
    },
    {
      "id": "delete-1",
      "kind": "button",
      "rect": { "x": 6, "y": 10, "w": 4, "h": 2 },
      "label": "Delete",
      "action": "delete_record"
    },
    {
      "id": "back-1",
      "kind": "button",
      "rect": { "x": 11, "y": 10, "w": 4, "h": 2 },
      "label": "Back",
      "action": "back"
    }
  ]
}
```

A `new` screen has the same shape with `"kind": "new"`, `"id":
"posts.new"`, title `New Post`, and no Delete button (Save and Back are
required to include `save_record`; Back is optional).

## Rendering

For a content width `W`:

- Column width = `W / 24`.
- Node left = `x * column_width`; width = `w * column_width`.
- Node top = `y * 32`; height = `h * 32`.
- Page height = `max(320, highest_node_bottom * 32 + 48)` pixels.

The runtime renders the page inside a scrollable content area next to a
220-pixel sidebar. Studio shows the same grid math in its canvas; its preview
is static and does not run queries or actions.

## Editing and reload

- Edit screens in Studio (`railui studio`) or in a text editor. Studio writes
  pretty JSON with two-space indent and a trailing newline. It validates
  before saving.
- `railui dev` reads and content-hashes `screens/*.json` about every 100 ms.
  Same-size rewrites are detected even if the modification time does not
  change. See [hot-reload.md](hot-reload.md).
- A valid change to the whole screen set swaps the in-memory screens and
  redraws. The target reload time is under 200 ms after the write; see
  [limitations.md](limitations.md) and [performance.md](performance.md) for
  what is measured.
- An invalid change keeps the last good screens. An 80 ms settling window
  defers the error banner so a quick two-step editor save can finish without
  flashing an error. If the file stays invalid, the banner shows with the file
  and message; while it is visible, the runtime retries about every 500 ms and
  on content changes without clearing form, save, or action messages. One
  broken file blocks reload of all screens; fix the file to recover.
- If the active screen is removed, the runtime falls back to the first
  resource's list screen, or an empty welcome page.
- `schema.json` changes are not hot-reloaded. Restart the app.
