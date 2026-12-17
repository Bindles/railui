use railui_runtime::ActionRegistry;

/// Register custom actions here. Built-in actions (new_record, save_record,
/// delete_record, back, refresh) are provided by the runtime.
pub fn register(_registry: &mut ActionRegistry) {
    // Example:
    // _registry.register("posts.hello", |ctx| {
    //     Ok(railui_runtime::ActionOutcome::Message(format!(
    //         "resource={:?}",
    //         ctx.resource_name
    //     )))
    // });
}
