mod actions;
mod generated;

fn main() {
    let mut registry = railui_runtime::ActionRegistry::new();
    actions::register(&mut registry);
    railui_runtime::run_project_default(registry);
}
