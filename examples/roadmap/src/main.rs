fn main() {
    let mut registry = railui_runtime::ActionRegistry::new();
    roadmap::actions::register(&mut registry);
    railui_runtime::run_project_default(registry);
}
