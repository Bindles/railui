use std::path::PathBuf;

const USAGE: &str = "Usage: railui-studio [PROJECT_DIR] [--screen <SCREEN_ID>]\n\nOpen the freeform railui screen builder for a project.\n\nArguments:\n  PROJECT_DIR          Project folder containing schema.json (default: .)\n  --screen <SCREEN_ID> Screen id to open, for example posts.list\n  -h, --help           Show this help";

fn main() {
    let mut project_dir: Option<PathBuf> = None;
    let mut screen: Option<String> = None;
    let mut args = std::env::args().skip(1);

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                println!("{USAGE}");
                return;
            }
            "--screen" => {
                let Some(value) = args.next() else {
                    eprintln!("railui studio: --screen needs a screen id\n\n{USAGE}");
                    std::process::exit(2);
                };
                screen = Some(value);
            }
            other if other.starts_with("--screen=") => {
                let value = other.trim_start_matches("--screen=").to_string();
                if value.is_empty() {
                    eprintln!("railui studio: --screen needs a screen id\n\n{USAGE}");
                    std::process::exit(2);
                }
                screen = Some(value);
            }
            other if other.starts_with('-') && other != "-" => {
                eprintln!("railui studio: unknown option `{other}`\n\n{USAGE}");
                std::process::exit(2);
            }
            other => {
                if project_dir.is_some() {
                    eprintln!("railui studio: unexpected argument `{other}`\n\n{USAGE}");
                    std::process::exit(2);
                }
                project_dir = Some(PathBuf::from(other));
            }
        }
    }

    let project_dir = project_dir.unwrap_or_else(|| PathBuf::from("."));
    railui_studio::run(project_dir, screen);
}
