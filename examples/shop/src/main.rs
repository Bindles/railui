mod actions;
mod generated;

fn main() {
    let mut registry = railui_runtime::ActionRegistry::new();
    actions::register(&mut registry);
    railui_runtime::run_project(env!("CARGO_MANIFEST_DIR"), registry);
}
