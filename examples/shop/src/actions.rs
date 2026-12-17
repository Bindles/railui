use railui_runtime::ActionRegistry;

/// Register custom actions here. Built-in actions (new_record, save_record,
/// delete_record, back, refresh) are provided by the runtime.
pub fn register(_registry: &mut ActionRegistry) {
    // Sync action example (runs on the UI thread; keep it short):
    // _registry.register("posts.hello", |ctx| {
    //     Ok(railui_runtime::ActionOutcome::Message(format!(
    //         "resource={:?}",
    //         ctx.resource_name
    //     )))
    // });

    // Async action example (runs off the UI thread and can open the database):
    // _registry.register_async("posts.count", |task| async move {
    //     let repo = task.open_repository().map_err(|err| err.to_string())?;
    //     let result = repo
    //         .list("Post", &railui_runtime::ListQuery::default())
    //         .map_err(|err| err.to_string())?;
    //     Ok(railui_runtime::ActionOutcome::Message(format!(
    //         "{} posts",
    //         result.total
    //     )))
    // });
}
