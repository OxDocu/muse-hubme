// Jendela konsol jangan muncul di Windows saat build release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    muse_hub_sendiri_lib::run()
}
