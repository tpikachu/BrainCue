// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Child mode: parse one document and exit (see parse.rs).
    let args: Vec<String> = std::env::args().collect();
    if args.len() == 4 && args[1] == braincue_lib::parse::ARG {
        std::process::exit(braincue_lib::parse::child_main(&args[2], &args[3]));
    }
    braincue_lib::run();
}
