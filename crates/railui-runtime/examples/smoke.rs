fn main() {
    let project_dir = std::env::args()
        .nth(1)
        .unwrap_or_else(|| env!("CARGO_MANIFEST_DIR").to_string());
    let registry = railui_runtime::ActionRegistry::new();
    railui_runtime::run_project(project_dir, registry);
}
