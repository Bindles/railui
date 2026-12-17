use railui_runtime::{ActionContext, ActionOutcome, ActionRegistry, Record};

fn set_task_status(ctx: &ActionContext<'_>, status: &str) -> Result<ActionOutcome, String> {
    let id = ctx
        .record_id
        .ok_or_else(|| "Open a task before changing its status.".to_string())?;
    let resource = ctx
        .schema
        .resource("Task")
        .ok_or_else(|| "Task resource is not available in the schema.".to_string())?;

    let mut repo = ctx
        .open_repository()
        .map_err(|err| format!("Could not open the task database: {err}"))?;
    let existing = repo
        .get("Task", id)
        .map_err(|err| format!("Could not load task #{id}: {err}"))?
        .ok_or_else(|| format!("Task #{id} was not found"))?;

    let mut values = Record::new();
    for field in &resource.fields {
        let value = existing
            .get(&field.name)
            .cloned()
            .unwrap_or(serde_json::Value::Null);
        values.insert(field.name.clone(), value);
    }
    values.insert(
        "status".to_string(),
        serde_json::Value::String(status.to_string()),
    );

    repo.update("Task", id, &values)
        .map_err(|err| format!("Could not update task #{id}: {err}"))?;
    Ok(ActionOutcome::Refresh)
}

/// Register the tasklist custom actions. `tasks.mark_done` sets the current
/// task to `done`; `tasks.reopen` sets it back to `planned`. Both run as
/// background actions so the database update does not block the UI thread.
pub fn register(registry: &mut ActionRegistry) {
    registry.register_async("tasks.mark_done", |task| async move {
        let ctx = task.context();
        set_task_status(&ctx, "done")
    });
    registry.register_async("tasks.reopen", |task| async move {
        let ctx = task.context();
        set_task_status(&ctx, "planned")
    });
}
