//! The desktop binary. `--render <file.ppm>` draws the title screen into a file
//! and exits, without a window, for headless checks and screenshots.

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(file) = args.iter().position(|a| a == "--render").and_then(|i| args.get(i + 1)) {
        game::setup_languages();
        if let Err(e) = game::title::write_ppm(std::path::Path::new(file), 1280, 720) {
            eprintln!("{file}: {e}");
            std::process::exit(1);
        }
        return;
    }
    game::start(&args);
}
