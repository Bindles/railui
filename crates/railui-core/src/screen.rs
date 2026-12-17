use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::error::ValidationError;
use crate::grid::{COLS, MAX_ROWS, ROW_HEIGHT_PX, Size, min_size};
use crate::schema::{Schema, is_snake_case};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScreenKind {
    List,
    New,
    Edit,
}

impl ScreenKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ScreenKind::List => "list",
            ScreenKind::New => "new",
            ScreenKind::Edit => "edit",
        }
    }

    pub fn is_form(self) -> bool {
        !matches!(self, ScreenKind::List)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeKind {
    Heading,
    Text,
    Field,
    Button,
    Search,
    Table,
    Divider,
}

impl NodeKind {
    pub const ALL: [NodeKind; 7] = [
        NodeKind::Heading,
        NodeKind::Text,
        NodeKind::Field,
        NodeKind::Button,
        NodeKind::Search,
        NodeKind::Table,
        NodeKind::Divider,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            NodeKind::Heading => "heading",
            NodeKind::Text => "text",
            NodeKind::Field => "field",
            NodeKind::Button => "button",
            NodeKind::Search => "search",
            NodeKind::Table => "table",
            NodeKind::Divider => "divider",
        }
    }

    pub fn min_size(self) -> Size {
        min_size(self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grid {
    pub cols: u32,
    pub row_height: u32,
}

impl Default for Grid {
    fn default() -> Self {
        Self {
            cols: COLS as u32,
            row_height: ROW_HEIGHT_PX as u32,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NodeBody {
    Heading {
        text: String,
    },
    Text {
        text: String,
    },
    Field {
        field: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
    },
    Button {
        label: String,
        action: String,
    },
    Search {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        placeholder: Option<String>,
    },
    Table {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        columns: Option<Vec<String>>,
    },
    Divider,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub id: String,
    pub rect: Rect,
    #[serde(flatten)]
    pub body: NodeBody,
}

impl Node {
    pub fn new(id: impl Into<String>, rect: Rect, body: NodeBody) -> Self {
        Self {
            id: id.into(),
            rect,
            body,
        }
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn rect(&self) -> Rect {
        self.rect
    }

    pub fn rect_mut(&mut self) -> &mut Rect {
        &mut self.rect
    }

    pub fn kind(&self) -> NodeKind {
        match self.body {
            NodeBody::Heading { .. } => NodeKind::Heading,
            NodeBody::Text { .. } => NodeKind::Text,
            NodeBody::Field { .. } => NodeKind::Field,
            NodeBody::Button { .. } => NodeKind::Button,
            NodeBody::Search { .. } => NodeKind::Search,
            NodeBody::Table { .. } => NodeKind::Table,
            NodeBody::Divider => NodeKind::Divider,
        }
    }

    pub fn min_size(&self) -> Size {
        self.kind().min_size()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScreenDoc {
    pub version: u32,
    pub id: String,
    pub kind: ScreenKind,
    pub resource: String,
    pub title: String,
    pub grid: Grid,
    pub nodes: Vec<Node>,
}

pub const RESERVED_ACTIONS: [&str; 5] = [
    "new_record",
    "save_record",
    "delete_record",
    "back",
    "refresh",
];

pub fn is_valid_node_id(id: &str) -> bool {
    let mut chars = id.chars();
    match chars.next() {
        Some(first) if first.is_ascii_lowercase() => {
            chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        }
        _ => false,
    }
}

pub fn is_valid_action(action: &str) -> bool {
    let mut parts = action.split('.');
    let valid_part = |part: &str| is_snake_case(part);
    match (parts.next(), parts.next(), parts.next()) {
        (Some(one), None, None) => valid_part(one),
        (Some(one), Some(two), None) => valid_part(one) && valid_part(two),
        _ => false,
    }
}

impl ScreenDoc {
    pub fn screen_id(table: &str, kind: ScreenKind) -> String {
        format!("{table}.{}", kind.as_str())
    }

    pub fn from_json_str(input: &str) -> Result<ScreenDoc, Vec<ValidationError>> {
        let screen: ScreenDoc = serde_json::from_str(input).map_err(|err| {
            vec![ValidationError::new(
                "RAILUI_SCREEN_JSON",
                "screen",
                format!("invalid screen JSON: {err}"),
            )]
        })?;
        let errors = validate_screen_structure(&screen);
        if errors.is_empty() {
            Ok(screen)
        } else {
            Err(errors)
        }
    }

    pub fn to_json_pretty(&self) -> Result<String, serde_json::Error> {
        let mut out = serde_json::to_string_pretty(self)?;
        out.push('\n');
        Ok(out)
    }

    pub fn node(&self, id: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }

    pub fn node_mut(&mut self, id: &str) -> Option<&mut Node> {
        self.nodes.iter_mut().find(|n| n.id == id)
    }

    /// Maximum occupied row count in grid units.
    pub fn max_row(&self) -> i32 {
        self.nodes
            .iter()
            .map(|n| n.rect.y + n.rect.h)
            .max()
            .unwrap_or(0)
    }
}

pub fn validate_node_structure(node: &Node, path: &str, errors: &mut Vec<ValidationError>) {
    let mut node_errors = Vec::new();
    if !is_valid_node_id(&node.id) {
        node_errors.push(ValidationError::new(
            "RAILUI_NODE_ID",
            format!("{path}.id"),
            format!(
                "node id `{}` must start with a lowercase letter and use only a-z, 0-9, or '-'",
                node.id
            ),
        ));
    }
    let rect = node.rect;
    let min = node.min_size();
    if rect.x < 0
        || rect.y < 0
        || rect.w < min.w
        || rect.h < min.h
        || rect.x + rect.w > COLS
        || rect.y + rect.h > MAX_ROWS
    {
        node_errors.push(ValidationError::new(
            "RAILUI_NODE_RECT",
            format!("{path}.rect"),
            format!(
                "rect x={} y={} w={} h={} is outside the 24x{MAX_ROWS} grid or below the minimum {}x{} for {}",
                rect.x,
                rect.y,
                rect.w,
                rect.h,
                min.w,
                min.h,
                node.kind().as_str()
            ),
        ));
    }
    match &node.body {
        NodeBody::Heading { text } => {
            if text.trim().is_empty() {
                node_errors.push(ValidationError::new(
                    "RAILUI_NODE_TEXT",
                    format!("{path}.text"),
                    "heading text must not be empty",
                ));
            }
        }
        NodeBody::Text { text } => {
            if text.trim().is_empty() {
                node_errors.push(ValidationError::new(
                    "RAILUI_NODE_TEXT",
                    format!("{path}.text"),
                    "text must not be empty",
                ));
            }
        }
        NodeBody::Field { field, label } => {
            if field.trim().is_empty() {
                node_errors.push(ValidationError::new(
                    "RAILUI_NODE_FIELD",
                    format!("{path}.field"),
                    "field binding must not be empty",
                ));
            }
            if label.as_deref().is_some_and(|l| l.trim().is_empty()) {
                node_errors.push(ValidationError::new(
                    "RAILUI_NODE_LABEL",
                    format!("{path}.label"),
                    "field label must not be empty when set",
                ));
            }
        }
        NodeBody::Button { label, action } => {
            if label.trim().is_empty() {
                node_errors.push(ValidationError::new(
                    "RAILUI_NODE_LABEL",
                    format!("{path}.label"),
                    "button label must not be empty",
                ));
            }
            if action.trim().is_empty() || !is_valid_action(action) {
                node_errors.push(ValidationError::new(
                    "RAILUI_NODE_ACTION",
                    format!("{path}.action"),
                    format!(
                        "action `{action}` must be a reserved action or a custom name like `posts.publish`"
                    ),
                ));
            }
        }
        NodeBody::Search { placeholder } => {
            if placeholder.as_deref().is_some_and(|p| p.trim().is_empty()) {
                node_errors.push(ValidationError::new(
                    "RAILUI_NODE_PLACEHOLDER",
                    format!("{path}.placeholder"),
                    "search placeholder must not be empty when set",
                ));
            }
        }
        NodeBody::Table { columns } => {
            if let Some(columns) = columns {
                if columns.is_empty() {
                    node_errors.push(ValidationError::new(
                        "RAILUI_NODE_COLUMNS",
                        format!("{path}.columns"),
                        "table columns must not be empty when set",
                    ));
                }
                for (index, column) in columns.iter().enumerate() {
                    if column.trim().is_empty() {
                        node_errors.push(ValidationError::new(
                            "RAILUI_NODE_COLUMNS",
                            format!("{path}.columns[{index}]"),
                            "table column name must not be empty",
                        ));
                    }
                }
            }
        }
        NodeBody::Divider => {}
    }
    errors.extend(node_errors);
}

pub fn validate_screen_structure(screen: &ScreenDoc) -> Vec<ValidationError> {
    let mut errors = Vec::new();
    if screen.version != 1 {
        errors.push(ValidationError::new(
            "RAILUI_SCREEN_VERSION",
            "version",
            format!("unsupported screen version {}; expected 1", screen.version),
        ));
    }
    if screen.grid.cols != COLS as u32 || screen.grid.row_height != ROW_HEIGHT_PX as u32 {
        errors.push(ValidationError::new(
            "RAILUI_SCREEN_GRID",
            "grid",
            format!(
                "grid must be exactly {{cols: {}, row_height: {}}}",
                COLS, ROW_HEIGHT_PX
            ),
        ));
    }
    if screen.resource.trim().is_empty() {
        errors.push(ValidationError::new(
            "RAILUI_SCREEN_RESOURCE",
            "resource",
            "resource must not be empty",
        ));
    }
    if screen.title.trim().is_empty() {
        errors.push(ValidationError::new(
            "RAILUI_SCREEN_TITLE",
            "title",
            "screen title must not be empty",
        ));
    }
    if screen.id.trim().is_empty() {
        errors.push(ValidationError::new(
            "RAILUI_SCREEN_ID",
            "id",
            "screen id must not be empty",
        ));
    } else if screen.id.rsplit_once('.').map(|(_, suffix)| suffix) != Some(screen.kind.as_str()) {
        errors.push(ValidationError::new(
            "RAILUI_SCREEN_ID",
            "id",
            format!(
                "screen id `{}` must end with `.{}`",
                screen.id,
                screen.kind.as_str()
            ),
        ));
    }

    let mut seen_ids = BTreeSet::new();
    let mut has_table = false;
    let mut has_field = false;
    let mut has_save = false;
    for (index, node) in screen.nodes.iter().enumerate() {
        let path = format!("nodes[{index}]");
        validate_node_structure(node, &path, &mut errors);
        if !seen_ids.insert(node.id.as_str()) {
            errors.push(ValidationError::new(
                "RAILUI_NODE_DUPLICATE_ID",
                format!("{path}.id"),
                format!("duplicate node id `{}`", node.id),
            ));
        }
        match &node.body {
            NodeBody::Table { .. } => {
                has_table = true;
                if screen.kind.is_form() {
                    errors.push(ValidationError::new(
                        "RAILUI_NODE_KIND_MISMATCH",
                        format!("{path}.kind"),
                        "table nodes are only allowed on list screens",
                    ));
                }
            }
            NodeBody::Search { .. } => {
                if screen.kind.is_form() {
                    errors.push(ValidationError::new(
                        "RAILUI_NODE_KIND_MISMATCH",
                        format!("{path}.kind"),
                        "search nodes are only allowed on list screens",
                    ));
                }
            }
            NodeBody::Field { .. } => {
                has_field = true;
                if !screen.kind.is_form() {
                    errors.push(ValidationError::new(
                        "RAILUI_NODE_KIND_MISMATCH",
                        format!("{path}.kind"),
                        "field nodes are only allowed on new and edit screens",
                    ));
                }
            }
            NodeBody::Button { action, .. } => {
                if action == "save_record" {
                    has_save = true;
                }
            }
            _ => {}
        }
    }
    if screen.kind == ScreenKind::List && !has_table {
        errors.push(ValidationError::new(
            "RAILUI_SCREEN_NO_TABLE",
            "nodes",
            "a list screen needs at least one table node",
        ));
    }
    if screen.kind.is_form() {
        if !has_field {
            errors.push(ValidationError::new(
                "RAILUI_SCREEN_NO_FIELD",
                "nodes",
                "a form screen needs at least one field node",
            ));
        }
        if !has_save {
            errors.push(ValidationError::new(
                "RAILUI_SCREEN_NO_SAVE",
                "nodes",
                "a form screen needs a button with action `save_record`",
            ));
        }
    }
    errors
}

pub fn validate_screen(schema: &Schema, screen: &ScreenDoc) -> Result<(), Vec<ValidationError>> {
    let mut errors = validate_screen_structure(screen);
    let Some(resource) = schema.resource(&screen.resource) else {
        errors.push(ValidationError::new(
            "RAILUI_SCREEN_RESOURCE",
            "resource",
            format!("unknown resource `{}`", screen.resource),
        ));
        return Err(errors);
    };
    let expected_id = ScreenDoc::screen_id(&resource.table, screen.kind);
    if screen.id != expected_id {
        errors.push(ValidationError::new(
            "RAILUI_SCREEN_ID",
            "id",
            format!("screen id must be `{expected_id}` for this resource and kind"),
        ));
    }
    for (index, node) in screen.nodes.iter().enumerate() {
        let path = format!("nodes[{index}]");
        match &node.body {
            NodeBody::Field { field, .. } => {
                if resource.field(field).is_none() {
                    errors.push(ValidationError::new(
                        "RAILUI_NODE_FIELD",
                        format!("{path}.field"),
                        format!(
                            "field `{field}` does not exist on resource `{}`",
                            resource.name
                        ),
                    ));
                }
            }
            NodeBody::Table {
                columns: Some(columns),
            } => {
                for (col_index, column) in columns.iter().enumerate() {
                    if resource.field(column).is_none() {
                        errors.push(ValidationError::new(
                            "RAILUI_NODE_COLUMNS",
                            format!("{path}.columns[{col_index}]"),
                            format!(
                                "column `{column}` does not exist on resource `{}`",
                                resource.name
                            ),
                        ));
                    }
                }
            }
            _ => {}
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}
