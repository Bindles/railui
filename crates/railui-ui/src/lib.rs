//! railui-ui: the pinned GPUI wrapper, theme, widgets, and static previews.

pub use gpui;
pub use gpui_component;
pub use gpui_platform;

pub mod grid;
pub mod preview;
pub mod theme;
pub mod widgets;

pub use grid::{PixelRect, grid_to_px, page_height};
pub use theme::Theme;
pub use widgets::{
    ButtonKind, Input, InputEvent, InputState, Textarea, TextareaState, button, error_banner,
    input_element, input_value, new_input, new_textarea, notice_banner, on_input_change,
    on_textarea_change, set_input_value, set_textarea_value, textarea_element, textarea_value,
};

/// Initialize GPUI-component input and overlay plumbing. Call once inside the
/// application startup closure.
pub fn init(cx: &mut gpui::App) {
    gpui_component::init(cx);
    // GPUI-component defaults to its light palette; use its dark palette so
    // native inputs match Theme::DARK and the rest of the railui chrome.
    gpui_component::Theme::change(gpui_component::ThemeMode::Dark, None, cx);
}

/// Open one centered window whose root is a GPUI-component `Root`, so inputs
/// and overlays are mounted correctly.
pub fn open_window<V: gpui::Render + 'static>(
    cx: &mut gpui::App,
    title: impl Into<gpui::SharedString>,
    width: f32,
    height: f32,
    build: impl FnOnce(&mut gpui::Window, &mut gpui::Context<V>) -> V + 'static,
) {
    use gpui::{AppContext, Bounds, TaskExt, WindowBounds, WindowOptions, px, size};

    let title = title.into();
    let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
    cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            ..Default::default()
        },
        move |window, cx| {
            window.set_window_title(title.as_ref());
            let view = cx.new(|cx| build(window, cx));
            cx.new(|cx| gpui_component::Root::new(view, window, cx))
        },
    )
    .detach_and_log_err(cx);
    cx.activate(true);
}
