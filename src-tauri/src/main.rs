#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(|s| s.as_str()) == Some("ctl") {
        let code = pi_float_lib::ipc::run_ctl_cli(&args[2..]);
        std::process::exit(code);
    }
    pi_float_lib::run()
}
