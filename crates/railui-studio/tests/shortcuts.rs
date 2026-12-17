//! Pure tests for the Studio keyboard shortcut resolver. Live GPUI key routing
//! and input-focus safety are wired in `src/app.rs` through the gpui-component
//! focused-input check and are exercised by window smoke checks.

use railui_studio::state::{StudioShortcut, resolve_shortcut};

#[test]
fn ctrl_s_saves_with_and_without_input_focus() {
    assert_eq!(
        resolve_shortcut("s", true, false, false, false),
        Some(StudioShortcut::Save)
    );
    assert_eq!(
        resolve_shortcut("s", true, false, false, true),
        Some(StudioShortcut::Save)
    );
    assert_eq!(
        resolve_shortcut("S", true, false, false, true),
        Some(StudioShortcut::Save)
    );
}

#[test]
fn undo_and_redo_work_when_no_text_input_is_focused() {
    assert_eq!(
        resolve_shortcut("z", true, false, false, false),
        Some(StudioShortcut::Undo)
    );
    assert_eq!(
        resolve_shortcut("Z", true, false, false, false),
        Some(StudioShortcut::Undo)
    );
    assert_eq!(
        resolve_shortcut("z", true, true, false, false),
        Some(StudioShortcut::Redo)
    );
    assert_eq!(
        resolve_shortcut("y", true, false, false, false),
        Some(StudioShortcut::Redo)
    );
}

#[test]
fn delete_backspace_and_escape_work_when_no_text_input_is_focused() {
    assert_eq!(
        resolve_shortcut("delete", false, false, false, false),
        Some(StudioShortcut::Delete)
    );
    assert_eq!(
        resolve_shortcut("Backspace", false, false, false, false),
        Some(StudioShortcut::Delete)
    );
    assert_eq!(
        resolve_shortcut("escape", false, false, false, false),
        Some(StudioShortcut::Escape)
    );
    // Documented aliases for platforms that report short key names.
    assert_eq!(
        resolve_shortcut("Del", false, false, false, false),
        Some(StudioShortcut::Delete)
    );
    assert_eq!(
        resolve_shortcut("ESC", false, false, false, false),
        Some(StudioShortcut::Escape)
    );
}

#[test]
fn only_ctrl_s_is_intercepted_while_a_text_input_is_focused() {
    for (key, control, shift) in [
        ("z", true, false),
        ("z", true, true),
        ("y", true, false),
        ("delete", false, false),
        ("backspace", false, false),
        ("escape", false, false),
    ] {
        assert_eq!(
            resolve_shortcut(key, control, shift, false, true),
            None,
            "input-focused shortcut `{key}` must not be intercepted"
        );
    }
}

#[test]
fn alt_modified_keys_are_ignored() {
    for (key, control, shift, focused) in [
        ("s", false, false, false),
        ("s", true, false, false),
        ("s", true, false, true),
        ("z", true, false, false),
        ("z", true, true, false),
        ("y", true, false, false),
        ("delete", false, false, false),
        ("backspace", false, false, false),
        ("escape", false, false, false),
    ] {
        assert_eq!(
            resolve_shortcut(key, control, shift, true, focused),
            None,
            "alt+{key} must be ignored"
        );
    }
}

#[test]
fn unrelated_and_plain_keys_are_ignored() {
    for (key, control, shift, alt, focused) in [
        ("", false, false, false, false),
        ("s", false, false, false, false),
        ("s", false, true, false, false),
        ("z", false, false, false, false),
        ("z", false, true, false, false),
        ("y", false, false, false, false),
        ("a", false, false, false, false),
        ("enter", false, false, false, false),
        ("tab", false, false, false, false),
        ("delete", false, true, false, false),
        ("delete", true, false, false, false),
        ("backspace", true, false, false, false),
        ("escape", true, false, false, false),
        ("escape", false, true, false, false),
        ("s", true, true, false, false),
        ("y", true, true, false, false),
        ("s", true, true, false, true),
    ] {
        assert_eq!(
            resolve_shortcut(key, control, shift, alt, focused),
            None,
            "unexpected shortcut for key=`{key}` control={control} shift={shift} focused={focused}"
        );
    }
}
