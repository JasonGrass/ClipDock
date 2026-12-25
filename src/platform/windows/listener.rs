use super::*;
use anyhow::{Result, ensure};
use async_channel::Sender;
use std::sync::{
    OnceLock,
    atomic::{AtomicBool, AtomicIsize, AtomicUsize, Ordering::SeqCst},
    mpsc,
};
use windows_sys::Win32::{
    System::{DataExchange::*, LibraryLoader::*},
    UI::Shell::*,
};

const CLASS: &str = "ClipDock.Listener";
const TRAY: u32 = WM_APP + 1;
const OPEN: u32 = WM_APP + 2;
const UPDATE: u32 = WM_APP + 3;
static EVENTS: OnceLock<Sender<Event>> = OnceLock::new();
static REQUESTS: OnceLock<mpsc::SyncSender<(usize, u32)>> = OnceLock::new();
static WINDOW: AtomicIsize = AtomicIsize::new(0);
static TASKBAR: AtomicUsize = AtomicUsize::new(0);
static PRESSED: AtomicBool = AtomicBool::new(false);
static GENERATION: AtomicUsize = AtomicUsize::new(0);

pub fn epoch() -> usize {
    GENERATION.load(SeqCst)
}
pub fn set_paused(paused: bool) {
    if paused != (epoch() % 2 == 1) {
        GENERATION.fetch_add(1, SeqCst);
        let hwnd = WINDOW.load(SeqCst);
        if hwnd != 0 {
            unsafe {
                PostMessageW(hwnd as HWND, UPDATE, 0, 0);
            }
        }
    }
}
fn emit(event: Event) {
    if let Some(tx) = EVENTS.get() {
        let _ = tx.try_send(event);
    }
}

pub fn show_existing() {
    unsafe {
        let window = FindWindowW(wide(CLASS).as_ptr(), ptr::null());
        if !window.is_null() {
            PostMessageW(window, OPEN, 0, 0);
        }
    }
}

pub struct Listener {
    thread: Option<thread::JoinHandle<()>>,
}
impl Listener {
    pub fn start(owner: isize, tx: Sender<Event>) -> Result<Self> {
        let (requests, rx) = mpsc::sync_channel(16);
        let _ = EVENTS.set(tx);
        let _ = REQUESTS.set(requests);
        thread::Builder::new()
            .name("clipboard".into())
            .spawn(move || {
                while let Ok((stamp, seq)) = rx.recv() {
                    if stamp != epoch() {
                        continue;
                    }
                    match clipboard::capture(owner, seq) {
                        Ok(Some(clip)) if stamp == epoch() => emit(Event::Captured(stamp, clip)),
                        Err(_) => eprintln!("剪贴板内容不可用，已跳过"),
                        _ => {}
                    }
                }
            })?;
        let (ready, wait) = mpsc::sync_channel(1);
        let handle = thread::Builder::new()
            .name("windows-events".into())
            .spawn(move || {
                if let Err(e) = run(&ready) {
                    let _ = ready.send(Err(e));
                }
            })?;
        wait.recv()??;
        Ok(Self {
            thread: Some(handle),
        })
    }
}
impl Drop for Listener {
    fn drop(&mut self) {
        let hwnd = WINDOW.swap(0, SeqCst);
        if hwnd != 0 {
            unsafe {
                PostMessageW(hwnd as HWND, WM_CLOSE, 0, 0);
            }
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn run(ready: &mpsc::SyncSender<Result<()>>) -> Result<()> {
    unsafe {
        let module = GetModuleHandleW(ptr::null());
        let name = wide(CLASS);
        let class = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: module,
            lpszClassName: name.as_ptr(),
            ..Default::default()
        };
        ensure!(RegisterClassW(&class) != 0, "注册监听窗口失败");
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            name.as_ptr(),
            name.as_ptr(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            ptr::null_mut(),
            ptr::null_mut(),
            module,
            ptr::null(),
        );
        ensure!(!hwnd.is_null(), "创建监听窗口失败");
        WINDOW.store(hwnd as isize, SeqCst);
        ensure!(AddClipboardFormatListener(hwnd) != 0, "注册剪贴板监听失败");
        TASKBAR.store(
            RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) as usize,
            SeqCst,
        );
        ensure!(tray(hwnd, NIM_ADD), "创建托盘图标失败");
        let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard), module, 0);
        if hook.is_null() {
            emit(Event::Warning("Win + V 接管失败，可从托盘打开面板。"))
        }
        let _ = ready.send(Ok(()));
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if !hook.is_null() {
            UnhookWindowsHookEx(hook);
        }
    }
    Ok(())
}

// 钩子仅处理独立 Win+V。按住不重复触发，先松 Win 时仍吞掉本次 V 的抬起。
unsafe extern "system" fn keyboard(code: i32, wp: usize, lp: isize) -> isize {
    unsafe {
        if code == HC_ACTION as i32 {
            let key = &*(lp as *const KBDLLHOOKSTRUCT);
            // 允许屏幕键盘等辅助工具触发，程序自身发送的 Ctrl+V 不匹配。
            if key.vkCode == VK_V as u32 {
                if key.flags & LLKHF_UP != 0 {
                    if PRESSED.swap(false, SeqCst) {
                        return 1;
                    }
                } else if PRESSED.load(SeqCst) {
                    return 1;
                } else if (down(VK_LWIN) || down(VK_RWIN))
                    && !down(VK_SHIFT)
                    && !down(VK_MENU)
                    && !down(VK_CONTROL)
                {
                    PRESSED.store(true, SeqCst);
                    // 标记 Win 已参与组合，防止释放时弹出开始菜单。0xE8 为未分配按键。
                    let mask = [key_input(0xe8, false), key_input(0xe8, true)];
                    SendInput(2, mask.as_ptr(), size_of::<INPUT>() as i32);
                    emit(Event::Toggle(foreground()));
                    return 1;
                }
            }
        }
        CallNextHookEx(ptr::null_mut(), code, wp, lp)
    }
}

fn tray(hwnd: HWND, action: u32) -> bool {
    unsafe {
        let mut icon = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: TRAY,
            hIcon: LoadIconW(GetModuleHandleW(ptr::null()), 1usize as _),
            ..Default::default()
        };
        if icon.hIcon.is_null() {
            icon.hIcon = LoadIconW(ptr::null_mut(), IDI_APPLICATION);
        }
        let tip = wide(if epoch() % 2 == 1 {
            "ClipDock · 已暂停"
        } else {
            "ClipDock · Win + V"
        });
        icon.szTip[..tip.len()].copy_from_slice(&tip);
        Shell_NotifyIconW(action, &icon) != 0
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    unsafe {
        match msg {
            WM_CLIPBOARDUPDATE => {
                let stamp = epoch();
                if stamp % 2 == 0
                    && let Some(tx) = REQUESTS.get()
                {
                    let _ = tx.try_send((stamp, clipboard::sequence()));
                }
            }
            OPEN => emit(Event::Show),
            UPDATE => {
                tray(hwnd, NIM_MODIFY);
            }
            TRAY if lp as u32 == WM_LBUTTONUP => emit(Event::Show),
            TRAY if lp as u32 == WM_RBUTTONUP => {
                SetForegroundWindow(hwnd);
                let pause = if epoch() % 2 == 1 {
                    "恢复记录"
                } else {
                    "暂停记录"
                };
                match menu(hwnd as isize, &[(1, "打开剪贴板"), (2, pause), (3, "退出")]) {
                    1 => emit(Event::Show),
                    2 => emit(Event::Pause),
                    3 => emit(Event::Quit),
                    _ => {}
                }
                PostMessageW(hwnd, WM_NULL, 0, 0);
            }
            WM_CLOSE => {
                emit(Event::Quit);
                RemoveClipboardFormatListener(hwnd);
                tray(hwnd, NIM_DELETE);
                DestroyWindow(hwnd);
                PostQuitMessage(0);
            }
            _ if msg != 0 && msg as usize == TASKBAR.load(SeqCst) => {
                tray(hwnd, NIM_ADD);
            }
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
        0
    }
}
