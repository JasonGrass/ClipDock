pub mod clipboard;
mod dialogs;
pub mod startup;
use dialogs::menu;
mod listener;

pub use listener::{Listener, epoch, set_paused};

use crate::history::Clip;
use std::{ptr, thread, time::Duration};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::Threading::*,
    UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

pub enum Event {
    Toggle(isize),
    Show,
    Pause,
    Quit,
    Captured(usize, Clip),
    Warning(&'static str),
}

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub fn alert(text: &str) {
    unsafe {
        MessageBoxW(
            ptr::null_mut(),
            wide(text).as_ptr(),
            wide("ClipDock").as_ptr(),
            MB_ICONWARNING | MB_OK,
        );
    }
}

pub fn single_instance() -> anyhow::Result<bool> {
    unsafe {
        let h = CreateMutexW(ptr::null(), 0, wide(r"Local\ClipDock.Clipboard").as_ptr());
        let err = GetLastError();
        anyhow::ensure!(!h.is_null(), "无法创建单实例锁");
        if err == ERROR_ALREADY_EXISTS {
            CloseHandle(h);
            listener::show_existing();
            return Ok(false);
        }
        // 互斥体与进程同寿命，由系统在进程退出时释放。
        Ok(true)
    }
}

pub fn foreground() -> isize {
    unsafe { GetForegroundWindow() as isize }
}

pub fn hide(hwnd: isize) {
    unsafe {
        ShowWindowAsync(hwnd as HWND, SW_HIDE);
    }
}

pub fn visible(hwnd: isize) -> bool {
    unsafe { IsWindowVisible(hwnd as HWND) != 0 }
}

// 优先跟随输入光标。无法获取时使用鼠标坐标，限制在当前屏幕工作区内。
pub fn show(hwnd: isize) {
    unsafe {
        let hwnd = hwnd as HWND;
        let mut point = POINT::default();
        let mut gui = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        if GetGUIThreadInfo(0, &mut gui) != 0 && !gui.hwndCaret.is_null() {
            point.x = gui.rcCaret.left;
            point.y = gui.rcCaret.bottom;
            ClientToScreen(gui.hwndCaret, &mut point);
        } else {
            GetCursorPos(&mut point);
        }
        let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        GetMonitorInfoW(monitor, &mut info);
        let mut dpi = 96;
        let mut dy = 96;
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dy);
        let r = info.rcWork;
        let width = (452 * dpi as i32 / 96).min(r.right - r.left);
        let height = (492 * dpi as i32 / 96).min(r.bottom - r.top);
        let x = point.x.clamp(r.left, r.right - width);
        let y = (point.y + 8).clamp(r.top, r.bottom - height);
        SetWindowPos(hwnd, HWND_TOPMOST, x, y, width, height, SWP_SHOWWINDOW);
        SetForegroundWindow(hwnd);
        SetFocus(hwnd);
    }
}

fn down(key: u16) -> bool {
    unsafe { GetAsyncKeyState(key as i32) < 0 }
}
fn key_input(key: u16, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                dwFlags: if up { KEYEVENTF_KEYUP } else { 0 },
                ..Default::default()
            },
        },
    }
}

// 只有原窗口仍存在且确实恢复到前台，才允许发送粘贴按键。
pub fn paste(target: isize, seq: u32) -> bool {
    if target == 0 {
        return false;
    }
    unsafe {
        let hwnd = target as HWND;
        if IsWindow(hwnd) == 0 {
            return false;
        }
        for _ in 0..40 {
            if foreground() == target
                && ![VK_LWIN, VK_RWIN, VK_SHIFT, VK_CONTROL, VK_MENU, VK_RETURN]
                    .into_iter()
                    .any(down)
            {
                if clipboard::sequence() != seq || foreground() != target {
                    return false;
                }
                let keys = [
                    key_input(VK_CONTROL, false),
                    key_input(VK_V, false),
                    key_input(VK_V, true),
                    key_input(VK_CONTROL, true),
                ];
                let count = SendInput(4, keys.as_ptr(), size_of::<INPUT>() as i32);
                if count > 0 && count < 4 {
                    SendInput(2, keys[2..].as_ptr(), size_of::<INPUT>() as i32);
                }
                return count == 4;
            }
            if foreground() != 0 && foreground() != target {
                return false;
            }
            thread::sleep(Duration::from_millis(10));
        }
        false
    }
}

pub fn restore_target(panel: isize, target: isize) {
    unsafe {
        if target != 0 && foreground() == panel && IsWindow(target as HWND) != 0 {
            SetForegroundWindow(target as HWND);
        }
    }
    hide(panel);
}
