use railui_ui::{PixelRect, Theme, grid_to_px, page_height};

#[test]
fn grid_to_px_matches_contract() {
    let full = grid_to_px(0.0, 0.0, 12.0, 2.0, 24.0, 32.0, 1200.0);
    assert_eq!(
        full,
        PixelRect {
            left: 0.0,
            top: 0.0,
            width: 600.0,
            height: 64.0,
        }
    );

    let offset = grid_to_px(1.0, 0.0, 8.0, 2.0, 24.0, 32.0, 1200.0);
    assert_eq!(
        offset,
        PixelRect {
            left: 50.0,
            top: 0.0,
            width: 400.0,
            height: 64.0,
        }
    );
}

#[test]
fn page_height_has_minimum_and_padding() {
    assert_eq!(page_height(0.0, 32.0), 320.0);
    assert_eq!(page_height(14.0, 32.0), 496.0);
}

#[test]
fn theme_default_is_dark() {
    assert_eq!(Theme::default(), Theme::DARK);
    assert_eq!(Theme::DARK.bg, 0x0f172a);
}
