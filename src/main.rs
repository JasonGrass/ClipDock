#![windows_subsystem = "windows"]
use clipdock::{history, storage};
mod platform;
mod ui;
fn main() {
    if let Err(err) = ui::run() {
        platform::windows::alert(&format!("ClipDock 启动失败：{err:#}"));
    }
}
