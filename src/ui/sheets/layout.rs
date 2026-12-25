use super::*;
use crate::ui::view::{BLUE, DIM, LINE, SELECTED, WASH, button, glyph, plain_button};
use gpui::{Div, FontWeight, WindowControlArea, div, relative, rgb};
use gpui_component::{
    Disableable,
    button::{Button, ButtonVariants},
    input::{Input, Textarea},
    switch::Switch,
    tooltip::Tooltip,
};

mod preview;

const RED: u32 = 0xc33745;

fn card() -> Div {
    div()
        .flex()
        .flex_col()
        .w_full()
        .bg(rgb(0xffffff))
        .border_1()
        .border_color(rgb(LINE))
        .rounded_xl()
        .px_3()
}

fn row(icon: &'static str, name: &'static str) -> Div {
    div()
        .flex()
        .h(px(42.))
        .items_center()
        .gap_3()
        .child(glyph(icon).text_color(rgb(DIM)))
        .child(div().flex_1().child(name))
}

fn label(title: &'static str) -> Div {
    div()
        .text_xs()
        .text_color(rgb(DIM))
        .font_weight(FontWeight::SEMIBOLD)
        .child(title)
}

impl Panel {
    pub(in crate::ui) fn sheet_view(&self, sheet: &Sheet, cx: &mut Context<Self>) -> Div {
        let (icon, title, ok, cancel, hint) = match sheet {
            Sheet::TabMenu { index, position } => {
                let menu = self.tab_menu(*index, cx);
                return div().absolute().inset_0().occlude().child(
                    gpui::anchored()
                        .position(*position)
                        .snap_to_window_with_margin(px(8.))
                        .child(menu),
                );
            }
            Sheet::Name(None, _) => ("\u{E710}", "新建标签页", "新建", "取消", ""),
            Sheet::Name(Some(_), _) => ("\u{E70F}", "重命名标签页", "保存", "取消", ""),
            Sheet::DeleteTab { .. } => ("\u{E74D}", "删除标签页", "确认删除", "取消", ""),
            Sheet::Settings(p) if p.clear => {
                ("\u{E74D}", "清空首页历史", "确认清空", "返回设置", "")
            }
            Sheet::Settings(_) => ("\u{E713}", "设置", "保存", "取消", ""),
            Sheet::Text { discard: true, .. } => {
                ("\u{E7BA}", "放弃修改", "放弃修改", "继续编辑", "")
            }
            Sheet::Text {
                mode: TextMode::Notes,
                ..
            } => ("\u{E8EC}", "条目备注", "保存", "取消", "Ctrl + S 保存"),
            Sheet::Text {
                mode: TextMode::Edit,
                ..
            } => ("\u{E70F}", "编辑文本", "保存", "取消", "Ctrl + S 保存"),
            Sheet::Text { .. } if self.page > 0 => {
                ("\u{E890}", "全文预览", "编辑", "关闭", "Ctrl + E 编辑")
            }
            Sheet::Text { .. } => ("\u{E890}", "全文预览", "", "关闭", "最近记录 · 只读"),
            Sheet::Image { .. } => ("\u{EB9F}", "图片预览", "打开图片", "关闭", ""),
            Sheet::Files { .. } if self.items[self.selected].kind == "文件夹" => {
                ("\u{E8B7}", "文件夹预览", "打开文件夹", "关闭", "")
            }
            Sheet::Files { paths, .. } if paths.len() > 1 => {
                ("\u{E8B3}", "文件预览", "打开此项", "关闭", "")
            }
            Sheet::Files { .. } => ("\u{E8A5}", "文件预览", "打开文件", "关闭", ""),
            Sheet::Menu => ("\u{E712}", "条目操作", "", "返回", ""),
        };
        let danger = matches!(
            sheet,
            Sheet::Settings(Preferences { clear: true, .. })
                | Sheet::Text { discard: true, .. }
                | Sheet::DeleteTab { .. }
        );
        let compact = sheet.compact();
        let close = match sheet {
            Sheet::Menu | Sheet::Text { .. } | Sheet::Image { .. } | Sheet::Files { .. } => {
                plain_button
            }
            _ => button,
        };
        let header = div()
            .flex()
            .h(px(55.))
            .flex_none()
            .items_center()
            .pl_4()
            .pr_3()
            .gap_2()
            .child(
                div()
                    .flex()
                    .h_full()
                    .flex_1()
                    .gap_3()
                    .items_center()
                    .window_control_area(WindowControlArea::Drag)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(31.))
                            .rounded_lg()
                            .bg(rgb(if danger { 0xffe7eb } else { 0xe2ebff }))
                            .text_color(rgb(if danger { RED } else { BLUE }))
                            .child(glyph(icon)),
                    )
                    .child(
                        div()
                            .text_size(px(17.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    ),
            )
            .when(matches!(sheet, Sheet::Settings(p) if !p.clear), |d| {
                d.child(
                    Button::new("github")
                        .ghost()
                        .label("GitHub ↗")
                        .text_color(rgb(BLUE))
                        .on_click(|_, _, cx| cx.open_url(env!("CARGO_PKG_REPOSITORY"))),
                )
            })
            .child(close("close", "\u{E711}", "关闭").on_click(cx.listener(
                |this, _, window, cx| {
                    let r = this.cancel(window, cx);
                    this.report(r, cx)
                },
            )));

        let mut body = div()
            .flex()
            .flex_col()
            .when(!compact, |d| d.flex_1())
            .min_h_0()
            .px_4()
            .pb_3()
            .gap_2();
        body = match sheet {
            Sheet::Settings(p) if !p.clear => body.child(self.preferences(p, cx)),
            Sheet::Text {
                input,
                mode,
                discard: false,
                ..
            } => body
                .when(*mode == TextMode::Notes, |d| {
                    d.child(div().truncate().child(self.items[self.selected].title.clone()))
                        .child(label("每行一条，每条最多 24 个字符。清空后保存可移除备注。"))
                })
                .child(
                    card()
                        .when(*mode == TextMode::Notes, |d| d.h(px(140.)))
                        .when(*mode != TextMode::Notes, |d| d.flex_1())
                        .min_h_0()
                        .py_2()
                        .line_height(px(23.))
                        .when(*mode != TextMode::Preview, |d| d.border_color(rgb(0x91affc)))
                        .child(
                            Textarea::new(input)
                                .aria_label(title)
                                .h(relative(1.))
                                .appearance(false)
                                .readonly(*mode == TextMode::Preview),
                        ),
                ),
            Sheet::Image {
                path,
                dimensions,
                zoom,
                scroll,
            } => body.child(Self::image_view(path, *dimensions, *zoom, scroll, cx)),
            Sheet::Files {
                paths,
                index,
                input,
            } => body.child(Self::file_view(paths, *index, input, cx)),
            Sheet::Menu => body.child(self.actions(cx)),
            Sheet::DeleteTab { name, count, .. } => body.child(
                div().flex().flex_col().gap_2().py_2()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(format!("确定删除“{name}”吗？")))
                    .child(div().text_size(px(13.)).text_color(rgb(DIM))
                        .child(format!("此页的 {count} 条记录将被移除，无法撤销。其他标签页中的记录和原始文件会保留。")))
            ),
            _ => {
                let (desc, note) = match sheet {
                    Sheet::Name(None, _) => ("标签页名称", "最多 24 个字符。创建后，拖入条目即可收藏。"),
                    Sheet::Name(Some(_), _) => ("标签页名称", "最多 24 个字符，不能与已有标签页重名。"),
                    Sheet::Text { mode: TextMode::Notes, .. } => (
                        "备注有未保存的修改。",
                        "放弃后将保留原备注，无法恢复本次修改。",
                    ),
                    Sheet::Settings(_) => (
                        "确定要清空“最近”中的全部记录吗？",
                        "此操作无法撤销。自定义标签页中的内容会保留。",
                    ),
                    _ => (
                        "当前文本有未保存的修改。",
                        "放弃后将保留原文，无法恢复本次修改。",
                    ),
                };
                body.child(
                    div()
                        .flex()
                        .flex_col()
                        .py_2()
                        .gap_3()
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(desc))
                        .when_some(
                            if let Sheet::Name(_, n) = sheet {
                                Some(n)
                            } else {
                                None
                            },
                            |d, n| d.child(Input::new(n).aria_label(desc)),
                        )
                        .child(label(note)),
                )
            }
        };
        let footer = div()
            .flex()
            .flex_none()
            .h(px(55.))
            .items_center()
            .px_4()
            .gap_2()
            .when(!compact, |d| d.bg(rgb(0xffffff)))
            .border_t_1()
            .border_color(rgb(LINE))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_xs()
                    .text_color(rgb(DIM))
                    .flex()
                    .items_center()
                    .when(self.notice.is_empty(), |d| {
                        if matches!(sheet, Sheet::Settings(Preferences { clear: false, .. })) {
                            d.child(
                                Button::new("clear")
                                    .ghost()
                                    .label("清空首页历史")
                                    .text_color(rgb(RED))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        if let Some(Sheet::Settings(p)) = &mut this.sheet {
                                            p.clear = true;
                                        }
                                        window.focus(&this.focus, cx);
                                        cx.notify();
                                    })),
                            )
                        } else {
                            d.child(hint)
                        }
                    })
                    .when(!self.notice.is_empty(), |d| {
                        d.text_color(rgb(RED)).child(self.notice.clone())
                    }),
            )
            .child(
                Button::new("cancel")
                    .min_w(px(68.))
                    .label(cancel)
                    .on_click(cx.listener(|this, _, window, cx| {
                        let r = this.cancel(window, cx);
                        this.report(r, cx)
                    })),
            )
            .when(!ok.is_empty(), |d| {
                let submit = Button::new("submit")
                    .min_w(px(74.))
                    .label(ok)
                    .when(danger, |b| b.danger())
                    .when(!danger, |b| b.primary())
                    .on_click(cx.listener(|this, _, window, cx| {
                        let r = this.submit(window, cx);
                        this.report(r, cx)
                    }));
                if matches!(sheet, Sheet::Image { .. } | Sheet::Files { .. }) {
                    d.child(
                        div()
                            .id("open-tip")
                            .tooltip(|window, cx| {
                                Tooltip::new("使用系统默认应用打开").build(window, cx)
                            })
                            .tooltip_show_delay(Duration::from_millis(350))
                            .child(submit),
                    )
                } else {
                    d.child(submit)
                }
            });
        let surface = div()
            .flex()
            .flex_col()
            .when(compact, |d| {
                d.w(px(380.))
                    .max_w_full()
                    .max_h_full()
                    .rounded_xl()
                    .overflow_hidden()
                    .shadow_lg()
                    .bg(rgb(0xffffff))
            })
            .when(!compact, |d| d.size_full().bg(rgb(WASH)))
            .child(header)
            .child(body)
            .child(footer);
        if compact {
            div()
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .p_3()
                .bg(gpui::rgba(0x17264755))
                .child(surface)
        } else {
            surface
        }
    }

    fn preferences(&self, p: &Preferences, cx: &mut Context<Self>) -> impl IntoElement {
        let toggle = |icon, name, checked, field: fn(&mut Preferences) -> &mut bool| {
            row(icon, name).child(
                Switch::new(name)
                    .accessibility_label(name)
                    .checked(checked)
                    .color(rgb(BLUE))
                    .on_click(cx.listener(move |this, value: &bool, _, cx| {
                        if let Some(Sheet::Settings(p)) = &mut this.sheet {
                            *field(p) = *value;
                        }
                        cx.notify()
                    })),
            )
        };
        let number = |name: &'static str, unit: &'static str, input: &Entity<InputState>| {
            row("\u{E8EF}", name)
                .child(div().w(px(85.)).child(Input::new(input).aria_label(name)))
                .child(label(unit).w(px(24.)))
        };
        div()
            .id("preferences")
            .overflow_y_scroll()
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(7.))
                    .text_size(px(13.))
                    .child(label("常规"))
                    .child(
                        card()
                            .child(if p.startup_available {
                                toggle("\u{E7E8}", "开机自启动", p.startup, |p| &mut p.startup)
                            } else {
                                row("\u{E7E8}", "开机自启动（无法读取）")
                                    .child(Switch::new("startup").disabled(true))
                            })
                            .child(toggle("\u{E769}", "暂停记录", p.settings.paused, |p| {
                                &mut p.settings.paused
                            })),
                    )
                    .child(label("切换标签页"))
                    .child(
                        card()
                            .child(toggle(
                                "\u{E8AC}",
                                "左右方向键",
                                p.settings.arrows,
                                |p| &mut p.settings.arrows,
                            ))
                            .child(toggle(
                                "\u{E765}",
                                "PageUp / PageDown",
                                p.settings.pages,
                                |p| &mut p.settings.pages,
                            )),
                    )
                    .child(label("首页历史上限"))
                    .child(
                        card()
                            .child(number("历史记录", "条", &p.limit))
                            .child(number("图片容量", "MB", &p.capacity)),
                    ),
            )
    }

    fn tab_menu(&self, index: usize, cx: &mut Context<Self>) -> Div {
        let action = |icon, name: &'static str| {
            div()
                .id(name)
                .flex()
                .h(px(36.))
                .items_center()
                .gap_2()
                .px_3()
                .rounded_md()
                .cursor_pointer()
                .hover(|d| d.bg(rgb(WASH)))
                .child(glyph(icon))
                .child(name)
        };
        div()
            .w(px(154.))
            .flex()
            .flex_col()
            .bg(rgb(0xffffff))
            .rounded_lg()
            .border_1()
            .border_color(rgb(LINE))
            .shadow_lg()
            .p_1()
            .on_mouse_down_out(cx.listener(|this, _, window, cx| {
                let r = this.close_sheet(window, cx);
                this.report(r, cx);
            }))
            .child(
                div()
                    .px_3()
                    .py_1()
                    .text_xs()
                    .text_color(rgb(DIM))
                    .truncate()
                    .child(self.tabs[index].name.clone()),
            )
            .child(action("\u{E70F}", "重命名").on_click(cx.listener(
                move |this, _, window, cx| {
                    this.name_tab(Some(index), window, cx);
                },
            )))
            .child(
                action("\u{E74D}", "删除标签页")
                    .text_color(rgb(RED))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let r = this.confirm_delete_tab(index);
                        if r.is_err() {
                            this.sheet = None;
                        }
                        this.report(r, cx);
                    })),
            )
    }

    fn actions(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut actions = vec![
            (1, "\u{E77F}", "粘贴", "Enter"),
            (2, "\u{E8C8}", "仅复制", "Ctrl + C"),
        ];
        let item = &self.items[self.selected];
        actions.push((6, "\u{E890}", item.preview_label(), "Space"));
        if item.is_text() && self.page > 0 {
            actions.push((7, "\u{E70F}", "编辑文本", "Ctrl + E"));
        }
        if self.page > 0 {
            let label = if item.notes.is_empty() {
                "添加备注"
            } else {
                "编辑备注"
            };
            actions.push((8, "\u{E8EC}", label, ""));
        }
        if self.page > 0 && !self.tabs[self.page].recent {
            if self.selected > 0 {
                actions.push((3, "\u{E74A}", "上移", ""));
            }
            if self.selected + 1 < self.items.len() {
                actions.push((4, "\u{E74B}", "下移", ""));
            }
        }
        actions.push((5, "\u{E74D}", "从当前页移除", ""));
        let mut entries = actions
            .into_iter()
            .map(|(id, icon, title, shortcut)| (id, icon, title.to_owned(), shortcut))
            .collect::<Vec<_>>();
        for (i, tab) in self.tabs.iter().enumerate().skip(1) {
            if self.page != i {
                entries.push((10 + i, "\u{E8DE}", format!("移动到  {}", tab.name), ""));
            }
        }
        div()
            .id("actions")
            .overflow_y_scroll()
            .max_h(px(310.))
            .min_h_0()
            .child(div().flex().flex_col().children(entries.into_iter().map(
                |(action, icon, name, shortcut)| {
                    div()
                        .id(("action", action))
                        .flex()
                        .items_center()
                        .gap_3()
                        .h(px(38.))
                        .flex_none()
                        .px_2()
                        .rounded_md()
                        .cursor_pointer()
                        .hover(|d| d.bg(rgb(SELECTED)))
                        .when(action == 5, |d| d.text_color(rgb(RED)))
                        .child(glyph(icon))
                        .child(div().flex_1().truncate().child(name))
                        .child(label(shortcut))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.sheet = None;
                            window.focus(&this.focus, cx);
                            let result = match action {
                                6 | 7 => this.open_preview(action == 7, window, cx),
                                8 => this.open_notes(window, cx),
                                _ => this.action(action, cx),
                            };
                            this.report(result, cx)
                        }))
                },
            )))
    }
}
