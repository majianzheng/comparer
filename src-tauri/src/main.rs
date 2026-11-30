// Prevents an extra console window on Windows in release.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() {
    comparer_lib::run()
}
