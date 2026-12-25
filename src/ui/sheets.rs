use super::*;
use gpui::{Entity, ImageSource, prelude::*};
use gpui_component::input::{InputState, TextareaState};
use std::path::Path;

pub(super) struct Preferences {
    pub(super) settings: Settings,
    startup: bool,
    startup_available: bool,
    limit: Entity<InputState>,
    capacity: Entity<InputState>,
    clear: bool,
}

#[derive(PartialEq)]
pub(super) enum TextMode {
    Preview,
    Edit,
    Notes,
}

pub(super) enum Sheet {
    Name(Option<i64>, Entity<InputState>),
    TabMenu {
        index: usize,
        position: gpui::Point<gpui::Pixels>,
    },
    DeleteTab {
        id: i64,
        name: String,
        count: usize,
    },
    Settings(Preferences),
    Text {
        id: i64,
        input: Entity<TextareaState>,
        mode: TextMode,
        discard: bool,
    },
    Image {
        path: PathBuf,
        dimensions: (u32, u32),
        zoom: u8,
        scroll: ScrollHandle,
    },
    Files {
        paths: Vec<String>,
        index: usize,
        input: Entity<TextareaState>,
    },
    Menu,
}

impl Sheet {
    pub(super) fn compact(&self) -> bool {
        matches!(
            self,
            Self::Name(..)
                | Self::Text {
                    mode: TextMode::Notes,
                    ..
                }
                | Self::TabMenu { .. }
                | Self::DeleteTab { .. }
                | Self::Menu
                | Self::Settings(Preferences { clear: true, .. })
                | Self::Text { discard: true, .. }
        )
    }
}

impl Panel {
    pub(super) fn name_tab(
        &mut self,
        index: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tab = index.map(|i| &self.tabs[i]);
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("例如，常用回复")
                .default_value(tab.map(|t| t.name.clone()).unwrap_or_default())
        });
        input.update(cx, |s, cx| {
            s.focus(window, cx);
            s.select_all(window, cx);
        });
        self.notice.clear();
        self.sheet = Some(Sheet::Name(tab.map(|t| t.id), input));
        cx.notify();
    }

    fn confirm_delete_tab(&mut self, index: usize) -> Result<()> {
        let tab = &self.tabs[index];
        self.sheet = Some(Sheet::DeleteTab {
            id: tab.id,
            name: tab.name.clone(),
            count: self.store.tab_size(tab.id)?,
        });
        Ok(())
    }

    pub(super) fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let startup = win::startup::enabled();
        let mut field =
            |n: usize| cx.new(|cx| InputState::new(window, cx).default_value(n.to_string()));
        self.notice.clear();
        self.sheet = Some(Sheet::Settings(Preferences {
            settings: self.settings.clone(),
            startup_available: startup.is_ok(),
            startup: startup.unwrap_or(false),
            clear: false,
            limit: field(self.settings.limit),
            capacity: field(self.settings.image_mb),
        }));
        cx.notify();
    }

    fn open_notes(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        let item = self.items.get(self.selected).context("条目已移除")?;
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("例如：工作用\n周报模板")
                .default_value(item.notes.clone())
        });
        input.update(cx, |s, cx| s.focus(window, cx));
        self.sheet = Some(Sheet::Text {
            id: item.id,
            input,
            mode: TextMode::Notes,
            discard: false,
        });
        Ok(())
    }

    pub(super) fn open_preview(
        &mut self,
        editing: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let Some(item) = self.items.get(self.selected) else {
            return Ok(());
        };
        if editing && (!item.is_text() || self.tab() == HOME) {
            return Ok(());
        }
        let id = item.id;
        self.notice.clear();
        // 原图由 GPUI 按路径加载，列表仍然只读取缩略图。
        self.sheet = Some(if item.kind == "图片" {
            let path = self.store.image_path(id);
            let dimensions = image::image_dimensions(&path).context("图片已删除或无法读取")?;
            Sheet::Image {
                path,
                dimensions,
                zoom: 1,
                scroll: ScrollHandle::default(),
            }
        } else {
            match self.store.read(id)?.content {
                Content::Text(value) => {
                    let input = cx.new(|cx| TextareaState::new(window, cx).default_value(value));
                    input.update(cx, |s, cx| s.focus(window, cx));
                    Sheet::Text {
                        id,
                        input,
                        mode: if editing {
                            TextMode::Edit
                        } else {
                            TextMode::Preview
                        },
                        discard: false,
                    }
                }
                Content::Files(paths) => {
                    let path = paths.first().context("文件列表为空")?;
                    let input =
                        cx.new(|cx| TextareaState::new(window, cx).default_value(path.clone()));
                    Sheet::Files {
                        paths,
                        index: 0,
                        input,
                    }
                }
                Content::Image { .. } => anyhow::bail!("请重新选择图片"),
            }
        });
        Ok(())
    }

    fn step_file(&mut self, step: isize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Sheet::Files {
            paths,
            index,
            input,
        }) = &mut self.sheet
        {
            *index = (*index as isize + step).rem_euclid(paths.len() as isize) as usize;
            input.update(cx, |s, cx| s.set_value(paths[*index].clone(), window, cx));
            self.notice.clear();
            cx.notify();
        }
    }

    pub(super) fn dismiss_sheet(&mut self, cx: &mut Context<Self>) {
        if let Some(Sheet::Image { path, .. }) = self.sheet.take() {
            ImageSource::from(path).remove_asset(cx);
        }
    }

    fn close_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        self.dismiss_sheet(cx);
        self.notice.clear();
        window.focus(&self.focus, cx);
        self.reload()
    }

    fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        match &mut self.sheet {
            Some(Sheet::Settings(p)) if p.clear => {
                p.clear = false;
                self.notice.clear();
                return Ok(());
            }
            Some(Sheet::Text {
                id,
                input,
                mode,
                discard,
            }) if *mode != TextMode::Preview => {
                if *discard {
                    *discard = false;
                    input.update(cx, |s, cx| s.focus(window, cx));
                    return Ok(());
                }
                let value = input.read(cx).value();
                let changed = if *mode == TextMode::Notes {
                    value.as_str() != self.items[self.selected].notes
                } else {
                    matches!(self.store.read(*id)?.content, Content::Text(old) if value.as_str() != old)
                };
                if changed {
                    *discard = true;
                    self.notice.clear();
                    window.focus(&self.focus, cx);
                    return Ok(());
                }
            }
            _ => {}
        }
        self.close_sheet(window, cx)
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        let tab = self.tab();
        match &mut self.sheet {
            Some(Sheet::Image { path, .. }) => {
                return open_path(path, cx);
            }
            Some(Sheet::Files { paths, index, .. }) => {
                return open_path(Path::new(&paths[*index]), cx);
            }
            Some(Sheet::Name(id, input)) => {
                let name = input.read(cx).value();
                if let Some(id) = id {
                    self.store.rename_tab(*id, &name)?;
                    self.refresh_tabs()?;
                } else {
                    self.store.add_tab(&name)?;
                    self.tabs = self.store.tabs()?;
                    self.reveal_tab(self.tabs.len() - 1);
                }
            }
            Some(Sheet::DeleteTab { id, .. }) => {
                // 删页事务提交后清理图片仍可能失败，先同步页签再提示错误。
                let result = self.store.delete_tab(*id);
                self.refresh_tabs()?;
                self.close_sheet(window, cx)?;
                return result;
            }
            Some(Sheet::Settings(p)) if p.clear => {
                self.store.clear_home()?;
                p.clear = false;
                self.notice.clear();
                self.reload()?;
                return Ok(());
            }
            Some(Sheet::Settings(p)) => {
                let number = |input: &Entity<InputState>| {
                    input
                        .read(cx)
                        .value()
                        .trim()
                        .parse::<usize>()
                        .ok()
                        .filter(|v| (1..=99999).contains(v))
                        .context("上限应为 1 至 99999 的整数")
                };
                p.settings.limit = number(&p.limit)?;
                p.settings.image_mb = number(&p.capacity)?;
                if p.startup_available && win::startup::enabled()? != p.startup {
                    win::startup::set(p.startup)?;
                }
                let settings = p.settings.clone();
                self.configure(settings)?;
            }
            Some(Sheet::Text { discard: true, .. }) => {}
            Some(Sheet::Text { input, mode, .. }) if *mode == TextMode::Preview && tab != HOME => {
                *mode = TextMode::Edit;
                input.update(cx, |s, cx| s.focus(window, cx));
                return Ok(());
            }
            Some(Sheet::Text {
                id,
                input,
                mode: TextMode::Notes,
                ..
            }) => {
                self.store.set_notes(tab, *id, &input.read(cx).value())?;
            }
            Some(Sheet::Text {
                id,
                input,
                mode: TextMode::Edit,
                ..
            }) => {
                let next = self
                    .store
                    .edit_text(tab, *id, input.read(cx).value().to_string())?;
                self.items[self.selected].id = next;
            }
            _ => {}
        }
        self.close_sheet(window, cx)
    }

    pub(super) fn sheet_key(
        &mut self,
        e: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = e.keystroke.key.as_str();
        let control = e.keystroke.modifiers.control;
        let result = match (&self.sheet, key) {
            (_, "escape") => self.cancel(window, cx),
            (Some(Sheet::Name(..)), "enter") => self.submit(window, cx),
            (
                Some(Sheet::Text {
                    mode: TextMode::Edit | TextMode::Notes,
                    discard: false,
                    ..
                }),
                "s",
            ) if control => self.submit(window, cx),
            (
                Some(Sheet::Text {
                    mode: TextMode::Preview,
                    ..
                }),
                "e",
            ) if control && self.page > 0 => self.submit(window, cx),
            _ => return,
        };
        cx.stop_propagation();
        self.report(result, cx);
    }
}

fn open_path(path: &Path, cx: &mut App) -> Result<()> {
    anyhow::ensure!(path.is_absolute(), "需要完整的绝对路径");
    anyhow::ensure!(
        path.try_exists().context("无法访问此路径")?,
        "原文件已移动或删除"
    );
    cx.open_with_system(path);
    Ok(())
}

mod layout;
