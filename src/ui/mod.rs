mod sheets;
mod view;
use gpui::AppContext;
use gpui_component::{Theme, ThemeMode};
use sheets::{Sheet, TextMode};

use crate::{
    history::*,
    platform::windows::{self as win, Event},
    storage::Store,
};
use anyhow::{Context as _, Result};
use gpui::{
    App, Bounds, Context, FocusHandle, KeyDownEvent, ScrollHandle, ScrollStrategy,
    UniformListScrollHandle, Window, WindowBounds, WindowKind, WindowOptions, px, size,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

pub fn run() -> Result<()> {
    if !win::single_instance()? {
        return Ok(());
    }
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA").context("未找到本地应用数据目录")?);
    let root = data_dir(&local)?;
    let store = Store::open(&root)?;
    let tabs = store.tabs()?;
    let settings = store.settings()?;
    win::set_paused(settings.paused);
    let show = std::env::args_os().any(|arg| arg == "--show");
    gpui_platform::application().run(move |cx: &mut App| {
        gpui_component::init(cx);
        gpui_component::set_locale("zh-CN");
        Theme::change(ThemeMode::Light, None, cx);
        let theme = Theme::global_mut(cx);
        theme.font_family = "Microsoft YaHei UI".into();
        theme.radius = px(8.);
        theme.button_primary = gpui::rgb(view::BLUE).into();
        theme.button_primary_hover = gpui::rgb(0x1f4cc8).into();
        theme.button_primary_active = gpui::rgb(0x163999).into();
        theme.ring = theme.button_primary;
        theme.tokens = theme.colors.into();
        let (tx, rx) = async_channel::unbounded();
        let sender = tx.clone();
        let bounds = Bounds::centered(None, size(px(452.), px(492.)), cx);
        let opening = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                kind: WindowKind::PopUp,
                titlebar: None,
                show: false,
                focus: false,
                is_resizable: false,
                is_movable: true,
                is_minimizable: false,
                ..Default::default()
            },
            move |window, cx| {
                let hwnd = match window.window_handle().unwrap().as_raw() {
                    RawWindowHandle::Win32(w) => w.hwnd.get(),
                    _ => unreachable!(),
                };
                window.on_window_should_close(cx, move |_, _| {
                    win::hide(hwnd);
                    false
                });
                cx.new(|cx| {
                    let focus = cx.focus_handle();
                    window.focus(&focus, cx);
                    cx.observe_window_activation(window, |this: &mut Panel, window, _| {
                        if !this.pasting
                            && !window.is_window_active()
                            && win::foreground() != this.hwnd
                        {
                            win::hide(this.hwnd);
                        }
                    })
                    .detach();
                    Panel {
                        hwnd,
                        target: 0,
                        store,
                        tabs,
                        settings,
                        tx,
                        focus,
                        items: vec![],
                        page: 0,
                        selected: 0,
                        scroll: Default::default(),
                        tab_scroll: Default::default(),
                        tab_scroll_frame: None,
                        pasting: false,
                        sheet: None,
                        notice: String::new(),
                    }
                })
            },
        );
        cx.spawn(async move |cx| {
            let result = async {
                let window = opening.await?;
                let owner = window.update(cx, |panel, _, _| panel.hwnd)?;
                let _listener = win::Listener::start(owner, sender.clone())?;
                if show {
                    sender.try_send(Event::Show).ok();
                }
                while let Ok(event) = rx.recv().await {
                    if matches!(event, Event::Quit) {
                        break;
                    }
                    window.update(cx, move |panel, window, cx| {
                        let result = panel.event(event, window, cx);
                        panel.report(result, cx);
                    })?;
                }
                Ok::<_, anyhow::Error>(())
            }
            .await;
            if let Err(e) = result {
                win::alert(&format!("启动窗口或监听失败：{e:#}"))
            }
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
    Ok(())
}

// 升级时沿用已有历史库及原图目录，避免移动用户数据。
fn data_dir(local: &std::path::Path) -> Result<PathBuf> {
    let root = local.join("ClipDock");
    let legacy = local.join("MyWinPaste");
    if !root.join("history.sqlite3").try_exists()? && legacy.join("history.sqlite3").try_exists()? {
        return Ok(legacy);
    }
    Ok(root)
}

#[test]
fn data_dir_prefers_current_history_then_legacy() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let local = temp.path();
    assert_eq!(data_dir(local)?, local.join("ClipDock"));
    for name in ["MyWinPaste", "ClipDock"] {
        let dir = local.join(name);
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join("history.sqlite3"), [])?;
        assert_eq!(data_dir(local)?, dir);
    }
    Ok(())
}

struct Panel {
    hwnd: isize,
    target: isize,
    store: Store,
    tabs: Vec<Tab>,
    settings: Settings,
    tx: async_channel::Sender<Event>,
    focus: FocusHandle,
    items: Vec<Item>,
    page: usize,
    selected: usize,
    scroll: UniformListScrollHandle,
    tab_scroll: ScrollHandle,
    tab_scroll_frame: Option<Instant>,
    pasting: bool,
    sheet: Option<Sheet>,
    notice: String,
}

impl Panel {
    fn tab(&self) -> i64 {
        self.tabs[self.page].id
    }
    fn selected_id(&self) -> Option<i64> {
        self.items.get(self.selected).map(|x| x.id)
    }
    fn report(&mut self, result: Result<()>, cx: &mut Context<Self>) {
        if let Err(e) = result {
            self.notice = e.to_string();
        }
        cx.notify();
    }
    fn reload(&mut self) -> Result<()> {
        let current = self.selected_id();
        self.items = self.store.items(self.tab())?;
        self.selected = self
            .items
            .iter()
            .position(|item| Some(item.id) == current)
            .unwrap_or(self.selected.min(self.items.len().saturating_sub(1)));
        Ok(())
    }
    fn refresh_tabs(&mut self) -> Result<()> {
        let active = self.tab();
        let tabs = self.store.tabs()?;
        if let Some(page) = tabs.iter().position(|t| t.id == active) {
            self.page = page;
        } else {
            self.change_tab(0)?;
        }
        self.tabs = tabs;
        self.reveal_tab(self.page);
        Ok(())
    }
    fn reveal_tab(&self, page: usize) {
        // “最近”单独固定在左侧，滚动区的第一个子元素对应第一个自定义页。
        if self.tabs.len() > 1 {
            self.tab_scroll.scroll_to_item(page.saturating_sub(1));
        }
    }
    fn change_tab(&mut self, page: usize) -> Result<()> {
        let items = self.store.items(self.tabs[page].id)?;
        self.page = page;
        self.items = items;
        self.selected = 0;
        self.notice.clear();
        self.scroll = Default::default();
        self.reveal_tab(page);
        Ok(())
    }
    fn configure(&mut self, settings: Settings) -> Result<()> {
        self.store.configure(&settings)?;
        win::set_paused(settings.paused);
        self.settings = settings;
        Ok(())
    }
    fn event(&mut self, event: Event, window: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        match event {
            Event::Captured(stamp, clip) => {
                if stamp == win::epoch() && !self.settings.paused {
                    self.store.capture(clip)?;
                    if self.tab() == HOME && win::visible(self.hwnd) && self.sheet.is_none() {
                        self.reload()?;
                    }
                }
            }
            Event::Pause => {
                let mut s = self.settings.clone();
                s.paused = !s.paused;
                let paused = s.paused;
                self.configure(s)?;
                if let Some(Sheet::Settings(p)) = &mut self.sheet {
                    p.settings.paused = paused;
                }
            }
            Event::Toggle(_) | Event::Show if self.pasting => {}
            Event::Toggle(target) if target == self.hwnd => win::hide(self.hwnd),
            Event::Toggle(_) | Event::Show => {
                self.target = match event {
                    Event::Toggle(t) => t,
                    _ => 0,
                };
                if !matches!(
                    self.sheet,
                    Some(
                        Sheet::Text {
                            mode: TextMode::Edit | TextMode::Notes,
                            ..
                        } | Sheet::Name(..)
                    )
                ) {
                    self.dismiss_sheet(cx);
                    self.change_tab(0)?;
                    window.focus(&self.focus, cx);
                }
                let hwnd = self.hwnd;
                // Win32 的窗口消息会重入 GPUI，移到本轮视图更新结束之后处理。
                cx.foreground_executor()
                    .spawn(async move { win::show(hwnd) })
                    .detach();
            }
            Event::Warning(msg) => cx
                .foreground_executor()
                .spawn(async move { win::alert(msg) })
                .detach(),
            Event::Quit => {}
        }
        Ok(())
    }

    fn more(&mut self, index: usize, cx: &mut Context<Self>) {
        self.selected = index;
        self.notice.clear();
        self.sheet = Some(Sheet::Menu);
        cx.notify();
    }

    fn action(&mut self, action: usize, cx: &mut Context<Self>) -> Result<()> {
        let Some(id) = self.selected_id() else {
            return Ok(());
        };
        let tab = self.tab();
        self.notice.clear();
        match action {
            1 | 2 => {
                let seq = win::clipboard::write(self.hwnd as _, self.store.read(id)?)?;
                if action == 2 {
                    self.notice = "已复制".into();
                    return Ok(());
                }
                let (hwnd, target) = (self.hwnd, self.target);
                self.pasting = true;
                cx.spawn(async move |weak, cx| {
                    win::restore_target(hwnd, target);
                    cx.background_executor()
                        .timer(Duration::from_millis(45))
                        .await;
                    let sent = win::paste(target, seq);
                    let _ = weak.update(cx, |this, cx| {
                        this.pasting = false;
                        if sent {
                            let result = this.store.pasted(tab, id);
                            this.report(result, cx);
                        } else {
                            let _ = this.tx.try_send(Event::Warning(
                                "无法确认原窗口或发送粘贴，请检查剪贴板后手动按 Ctrl + V。",
                            ));
                        }
                    });
                })
                .detach();
                return Ok(());
            }
            3 | 4 => {
                let idx = if action == 3 {
                    self.selected.saturating_sub(1)
                } else {
                    self.selected + 1
                };
                if let Some(item) = self.items.get(idx) {
                    self.store.reorder(tab, id, item.id)?;
                }
            }
            5 => self.store.remove(tab, id)?,
            n if n >= 10 => self.store.move_clip(id, tab, self.tabs[n - 10].id)?,
            _ => {}
        }
        self.reload()?;
        self.scroll
            .scroll_to_item(self.selected, ScrollStrategy::Nearest);
        Ok(())
    }
    fn key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.pasting {
            return;
        }
        if self.sheet.is_some() {
            self.sheet_key(e, window, cx);
            return;
        }
        self.notice.clear();
        let key = e.keystroke.key.as_str();
        let mods = e.keystroke.modifiers;
        let result = if mods.control && key == "c" {
            self.action(2, cx)
        } else if mods.control && key == "e" && self.page > 0 {
            self.open_preview(true, window, cx)
        } else if mods.control || mods.alt || mods.platform || mods.shift {
            return;
        } else if let Some(step) = self.settings.step(key) {
            self.change_tab(
                (self.page as isize + step).rem_euclid(self.tabs.len() as isize) as usize,
            )
        } else {
            match key {
                "escape" => {
                    win::hide(self.hwnd);
                    Ok(())
                }
                "enter" => self.action(1, cx),
                "space" | " " => self.open_preview(false, window, cx),
                "up" | "down" => {
                    self.selected = if key == "up" {
                        self.selected.saturating_sub(1)
                    } else {
                        (self.selected + 1).min(self.items.len().saturating_sub(1))
                    };
                    self.scroll
                        .scroll_to_item(self.selected, ScrollStrategy::Nearest);
                    Ok(())
                }
                _ => return,
            }
        };
        cx.stop_propagation();
        self.report(result, cx)
    }
}
