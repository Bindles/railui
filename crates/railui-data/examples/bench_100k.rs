use railui_data::run_bench;

fn main() {
    match run_bench(100_000, 30) {
        Ok(report) => {
            println!(
                "{}",
                serde_json::to_string_pretty(&report).expect("serialize bench report")
            );
        }
        Err(err) => {
            eprintln!("benchmark failed: {err}");
            std::process::exit(1);
        }
    }
}
