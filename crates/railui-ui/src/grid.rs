/// A rectangle in page pixels relative to the page top-left corner.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PixelRect {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

/// Map a screen-grid rect to pixels. Columns share the available width; rows
/// have a fixed height in pixels.
pub fn grid_to_px(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    cols: f32,
    row_height: f32,
    canvas_width: f32,
) -> PixelRect {
    let col_width = if cols > 0.0 { canvas_width / cols } else { 0.0 };
    PixelRect {
        left: x * col_width,
        top: y * row_height,
        width: w * col_width,
        height: h * row_height,
    }
}

/// The vertical size of a page with at least 48 px of trailing space and a
/// 320 px minimum.
pub fn page_height(max_row: f32, row_height: f32) -> f32 {
    (max_row * row_height + 48.0).max(320.0)
}
