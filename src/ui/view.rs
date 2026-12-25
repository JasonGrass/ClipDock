use super::*;
use gpui::{
    ClickEvent, Div, FontWeight, Image, ImageFormat, MouseButton, Pixels, Point, ScrollEvent,
    Stateful, WindowControlArea, div, img, prelude::*, rgb, uniform_list,
};
use gpui_component::tooltip::Tooltip;
use std::sync::Arc;

pub(super) const BLUE: u32 = 0x285de5;
pub(super) const DIM: u32 = 0x5c697c;
pub(super) const WASH: u32 = 0xf4f7fc;
pub(super) const SELECTED: u32 = 0xeaf1ff;
pub(super) const LINE: u32 = 0xe4e8ef;
const TAB_PADDING: f32 = 6.;

fn tab_edge(tabs: Bounds<Pixels>, mouse: Point<Pixels>, width: Pixels) -> f32 {
    let padding = px(TAB_PADDING);
    if mouse.x < px(0.)
        || mouse.x >= width
        || mouse.y < tabs.top() - padding
        || mouse.y >= tabs.bottom() + padding
    {
        return 0.;
    }
    // 包含两侧固定按钮，露出目标页后移回中间即可停止。
    if mouse.x < tabs.left() + px(18.) {
        1.
    } else if mouse.x >= tabs.right() - px(18.) {
        -1.
    } else {
        0.
    }
}

#[test]
fn drag_scroll_only_at_tab_bar_edges() {
    let tabs = Bounds::new(gpui::point(px(84.), px(52.)), size(px(304.), px(31.)));
    let edge = |x, y| tab_edge(tabs, gpui::point(px(x), px(y)), px(436.));
    assert_eq!(edge(8., 67.), 1.);
    assert_eq!(edge(94., 67.), 1.);
    assert_eq!(edge(200., 67.), 0.);
    assert_eq!(edge(380., 67.), -1.);
    assert_eq!(edge(420., 86.), -1.);
    assert_eq!(edge(380., 90.), 0.);
    assert_eq!(edge(90., 45.), 0.);
    assert_eq!(edge(436., 67.), 0.);
}

struct TabDrag {
    id: i64,
    index: usize,
}

struct Drag {
    id: i64,
    tab: i64,
    title: String,
}
struct DragLabel(String, Pixels);

impl Render for DragLabel {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        // 让浮标避开鼠标下方的目标标签。
        let below = window.mouse_position().y + px(64.) < window.viewport_size().height;
        div()
            .relative()
            .top(self.1 + if below { px(24.) } else { px(-56.) })
            .max_w(px(230.))
            .px_3()
            .py_1()
            .bg(rgb(0xffffff))
            .border_1()
            .border_color(rgb(BLUE))
            .rounded_md()
            .shadow_md()
            .text_color(rgb(BLUE))
            .truncate()
            .child(self.0.clone())
    }
}

pub(super) fn glyph(code: &'static str) -> Div {
    div()
        .font_family("Segoe MDL2 Assets")
        .text_size(px(16.))
        .child(code)
}
pub(super) fn button(id: &'static str, icon: &'static str, label: &'static str) -> Stateful<Div> {
    plain_button(id, icon, label)
        .tooltip(move |window, cx| Tooltip::new(label).build(window, cx))
        .tooltip_show_delay(Duration::from_millis(350))
}

pub(super) fn plain_button(
    id: &'static str,
    icon: &'static str,
    label: &'static str,
) -> Stateful<Div> {
    div()
        .id(id)
        .accessibility_id(label)
        .h(px(32.))
        .min_w(px(32.))
        .px_2()
        .flex()
        .gap_1()
        .items_center()
        .justify_center()
        .text_color(rgb(DIM))
        .rounded_md()
        .cursor_pointer()
        .hover(|d| d.bg(rgb(LINE)))
        .child(glyph(icon))
}
fn age(seconds: i64) -> String {
    match seconds {
        ..60 => "刚刚".into(),
        60..3600 => format!("{} 分钟前", seconds / 60),
        3600..86400 => format!("{} 小时前", seconds / 3600),
        _ => format!("{} 天前", seconds / 86400),
    }
}

impl Panel {
    fn header(&self, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .items_center()
            .h(px(46.))
            .flex_none()
            .bg(rgb(0xffffff))
            .pl(px(15.))
            .pr_2()
            .gap_1()
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .flex()
                    .items_center()
                    .gap_2()
                    .window_control_area(WindowControlArea::Drag)
                    .child(
                        div()
                            .size(px(26.))
                            .rounded_md()
                            .bg(rgb(BLUE))
                            .text_color(rgb(0xffffff))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(glyph("\u{E77F}")),
                    )
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(16.))
                            .font_family("Segoe UI")
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("ClipDock"),
                    ),
            )
            .child(
                button(
                    "pause",
                    if self.settings.paused {
                        "\u{E768}"
                    } else {
                        "\u{E769}"
                    },
                    if self.settings.paused {
                        "恢复剪贴板记录"
                    } else {
                        "暂停剪贴板记录"
                    },
                )
                .when(self.settings.paused, |v| {
                    v.bg(rgb(0xffedcd))
                        .text_color(rgb(0x965006))
                        .text_xs()
                        .child("已暂停")
                })
                .on_click(cx.listener(|this, _, window, cx| {
                    let r = this.event(Event::Pause, window, cx);
                    this.report(r, cx);
                })),
            )
            .child(
                button("settings", "\u{E713}", "设置")
                    .on_click(cx.listener(|this, _, window, cx| this.open_settings(window, cx))),
            )
            .child(
                button("hide", "\u{E711}", "收起面板 (Esc)")
                    .on_click(cx.listener(|this, _, _, _| win::hide(this.hwnd))),
            )
    }

    fn tab_button(&self, i: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = &self.tabs[i];
        let id = t.id;
        let title = t.name.clone();
        div()
            .id(("tab", id as usize))
            .h(px(31.))
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .px(px(11.))
            .cursor_pointer()
            .rounded_lg()
            .text_size(px(13.))
            .text_color(rgb(DIM))
            .hover(|d| d.bg(rgb(LINE)))
            .when(i == self.page, |d| {
                d.text_color(rgb(BLUE))
                    .bg(rgb(0xffffff))
                    .shadow_sm()
                    .font_weight(FontWeight::SEMIBOLD)
            })
            .when(id == HOME, |d| d.child(glyph("\u{E81C}")))
            .child(div().max_w(px(124.)).truncate().child(t.name.clone()))
            .on_click(cx.listener(move |this, _, _, cx| {
                let r = this.change_tab(i);
                this.report(r, cx)
            }))
            .when(id != HOME, |d| {
                d.on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                        this.sheet = Some(Sheet::TabMenu {
                            index: i,
                            position: event.position,
                        });
                        this.notice.clear();
                        cx.notify();
                    }),
                )
                .on_drag(TabDrag { id, index: i }, move |_, offset, _, cx| {
                    cx.new(|_| DragLabel(title.clone(), offset.y))
                })
                .drag_over::<TabDrag>(move |v, data, _, _| {
                    if data.index == i {
                        return v;
                    }
                    let v = v.bg(rgb(SELECTED)).border_color(rgb(BLUE));
                    if data.index < i {
                        v.border_r_2()
                    } else {
                        v.border_l_2()
                    }
                })
                .on_drop(cx.listener(move |this, data: &TabDrag, _, cx| {
                    if data.id == id {
                        return;
                    }
                    let result = this
                        .store
                        .reorder_tab(data.id, id)
                        .and_then(|_| this.refresh_tabs());
                    this.report(result, cx);
                }))
                .drag_over::<Drag>(move |v, data, _, _| {
                    if data.tab != id {
                        v.bg(rgb(SELECTED)).border_color(rgb(BLUE))
                    } else {
                        v
                    }
                })
                .on_drop(cx.listener(move |this, data: &Drag, _, cx| {
                    if data.tab == id {
                        return;
                    }
                    let r = this
                        .store
                        .move_clip(data.id, data.tab, id)
                        .and_then(|_| this.reload());
                    this.report(r, cx)
                }))
            })
    }

    fn scroll_tabs(&self, delta: Pixels) -> bool {
        let mut offset = self.tab_scroll.offset();
        let x = (offset.x + delta).clamp(-self.tab_scroll.max_offset().x, px(0.));
        if offset.x == x {
            return false;
        }
        offset.x = x;
        self.tab_scroll.set_offset(offset);
        true
    }

    fn drag_scroll_tabs(&mut self, window: &Window, cx: &Context<Self>) {
        let previous = self.tab_scroll_frame.take();
        if !cx.has_active_drag() || self.sheet.is_some() || self.tabs.len() < 2 {
            return;
        }
        let direction = tab_edge(
            self.tab_scroll.bounds(),
            window.mouse_position(),
            window.viewport_size().width,
        );
        if direction == 0. {
            return;
        }
        // 按实际帧间隔移动，鼠标停在边缘时继续滚动，到头即停。
        let now = Instant::now();
        let seconds = previous.map_or(1. / 60., |t| (now - t).as_secs_f32().min(0.05));
        if self.scroll_tabs(px(direction * 300. * seconds)) {
            self.tab_scroll_frame = Some(now);
            window.request_animation_frame();
        }
    }

    fn tab_bar(&self, cx: &mut Context<Self>) -> Div {
        let tabs = div()
            .id("tabs")
            .flex()
            .items_center()
            .min_w_0()
            .overflow_x_scroll()
            .restrict_scroll_to_axis()
            .track_scroll(&self.tab_scroll)
            .children((1..self.tabs.len()).map(|i| self.tab_button(i, cx)));
        div()
            .flex()
            .items_center()
            .flex_none()
            .px_3()
            .py(px(TAB_PADDING))
            .gap_1()
            .bg(rgb(WASH))
            .border_b_1()
            .border_color(rgb(LINE))
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                // 横向手势交给滚动区，纵向滚轮由整条标签栏统一处理。
                let delta = event.delta.pixel_delta(px(28.));
                if this.sheet.is_none()
                    && this.tabs.len() > 1
                    && delta.x == px(0.)
                    && this.scroll_tabs(delta.y)
                {
                    cx.notify();
                }
            }))
            .child(self.tab_button(0, cx))
            .when(self.tabs.len() > 1, |d| d.child(tabs))
            .child(
                button("new", "\u{E710}", "新建标签页")
                    .flex_none()
                    .on_click(cx.listener(|this, _, window, cx| this.name_tab(None, window, cx))),
            )
    }
    fn modes(&self, cx: &mut Context<Self>) -> Div {
        let recent = self.tabs[self.page].recent;
        div()
            .flex()
            .items_center()
            .flex_none()
            .h(px(35.))
            .pl_4()
            .pr_3()
            .text_xs()
            .text_color(rgb(DIM))
            .child(div().flex_1().child(if recent {
                "粘贴后置顶"
            } else {
                "拖动调整顺序"
            }))
            .children(
                [(false, "固定排序"), (true, "最近使用")]
                    .into_iter()
                    .map(|(flag, name)| {
                        div()
                            .id(name)
                            .rounded_md()
                            .px_2()
                            .py_1()
                            .cursor_pointer()
                            .hover(|d| d.bg(rgb(LINE)))
                            .when(flag == recent, |d| {
                                d.bg(rgb(SELECTED)).text_color(rgb(BLUE))
                            })
                            .child(name)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let result =
                                    this.store.set_recent(this.tab(), flag).and_then(|_| {
                                        this.tabs[this.page].recent = flag;
                                        this.change_tab(this.page)
                                    });
                                this.report(result, cx);
                            }))
                    }),
            )
    }
    fn row(&self, index: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let item = &self.items[index];
        let id = item.id;
        let selected = index == self.selected;
        let (icon, ink, bg) = match item.kind.as_str() {
            "文件夹" => ("\u{E8B7}", 0x99600a, 0xffefd6),
            "文件" | "多个项目" => ("\u{E8A5}", 0xc44539, 0xfcece9),
            "链接" => ("\u{E71B}", 0x7753bd, 0xf1ebfb),
            _ => ("\u{E8E9}", 0x07806b, 0xe2f4f0),
        };
        let tile = div()
            .flex_none()
            .size(px(35.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_lg()
            .overflow_hidden()
            .bg(rgb(bg))
            .text_color(rgb(ink))
            .when_some(item.thumb.as_ref(), |d, buf| {
                d.child(img(Arc::new(Image::from_bytes(ImageFormat::Png, buf.clone()))).size_full())
            })
            .when(item.thumb.is_none(), |d| d.child(glyph(icon)));
        let note_count = item.notes.lines().count();
        let body = div()
            .id(("pick", id as usize))
            .flex()
            .items_center()
            .min_w_0()
            .flex_1()
            .h_full()
            .gap(px(11.))
            .cursor_pointer()
            .child(
                div()
                    .w(px(3.))
                    .h(px(32.))
                    .rounded_md()
                    .when(selected, |d| d.bg(rgb(BLUE))),
            )
            .child(tile)
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(div().truncate().child(item.title.clone()))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.))
                            .text_size(px(12.))
                            .text_color(rgb(DIM))
                            .child(div().flex_none().child(item.kind.clone()))
                            .children(item.notes.lines().take(3).map(|note| {
                                div()
                                    .min_w(px(35.))
                                    .text_center()
                                    .truncate()
                                    .px(px(5.))
                                    .rounded(px(4.))
                                    .bg(rgb(if selected { 0xd8e6ff } else { 0xedf3ff }))
                                    .text_color(rgb(0x345aa5))
                                    .child(note.to_owned())
                            }))
                            .when(note_count > 3, |d| {
                                d.child(div().flex_none().child(format!("+{}", note_count - 3)))
                            }),
                    ),
            )
            .when(self.page == 0, |d| {
                d.child(
                    div()
                        .text_xs()
                        .text_color(rgb(DIM))
                        .flex_none()
                        .child(age(item.age)),
                )
            })
            .on_click(cx.listener(move |this, e: &ClickEvent, _, cx| {
                this.selected = index;
                this.notice.clear();
                if e.click_count() == 2 {
                    let r = this.action(1, cx);
                    this.report(r, cx)
                } else {
                    cx.notify()
                }
            }))
            .on_drag(
                Drag {
                    id,
                    tab: self.tab(),
                    title: item.title.clone(),
                },
                |data, offset, _, cx| cx.new(|_| DragLabel(data.title.clone(), offset.y)),
            );
        let row_button = |name, icon, label, editing| {
            let make = if editing { button } else { plain_button };
            make(name, icon, label)
                .text_color(rgb(BLUE))
                .when(!selected, |d| {
                    d.invisible().group_hover("clip-row", |d| d.visible())
                })
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.selected = index;
                    let r = this.open_preview(editing, window, cx);
                    this.report(r, cx);
                }))
        };
        div()
            .id(("row", id as usize))
            .group("clip-row")
            .h(px(56.))
            .pr_1()
            .w_full()
            .flex()
            .items_center()
            .gap_1()
            .rounded_lg()
            .when(selected, |d| d.bg(rgb(SELECTED)))
            .when(!selected, |d| d.hover(|d| d.bg(rgb(WASH))))
            .child(body)
            .when(item.is_text() && self.page > 0, |d| {
                d.child(row_button("edit", "\u{E70F}", "编辑文本", true))
            })
            .child(row_button(
                "preview",
                "\u{E890}",
                item.preview_label(),
                false,
            ))
            .child(
                plain_button("more", "\u{E712}", "更多操作")
                    .on_click(cx.listener(move |this, _, _, cx| this.more(index, cx))),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _, _, cx| this.more(index, cx)),
            )
            .when(self.page > 0 && !self.tabs[self.page].recent, |d| {
                d.drag_over::<Drag>(|v, _, _, _| v.border_b_2().border_color(rgb(BLUE)))
                    .on_drop(cx.listener(move |this, data: &Drag, _, cx| {
                        let r = this
                            .store
                            .reorder(data.tab, data.id, id)
                            .and_then(|_| this.reload());
                        if let Some(i) = this.items.iter().position(|item| item.id == data.id) {
                            this.selected = i;
                        }
                        this.report(r, cx)
                    }))
            })
    }
    fn footer(&self) -> Div {
        let base = div()
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            .px_4()
            .h(px(41.))
            .bg(rgb(WASH))
            .border_t_1()
            .border_color(rgb(LINE))
            .text_xs()
            .text_color(rgb(DIM));
        if self.sheet.is_none() && !self.notice.is_empty() {
            return base.child(
                div()
                    .truncate()
                    .text_color(rgb(BLUE))
                    .child(self.notice.clone()),
            );
        }
        let hint = |keys: &'static str, label: &'static str| {
            div()
                .flex()
                .gap_1()
                .items_center()
                .child(
                    div()
                        .bg(rgb(0xffffff))
                        .border_1()
                        .border_color(rgb(LINE))
                        .rounded(px(4.))
                        .px_1()
                        .child(keys),
                )
                .child(label)
        };
        base.child(hint("↑ ↓", "选择"))
            .when(self.settings.arrows || self.settings.pages, |d| {
                d.child(hint(
                    if self.settings.arrows {
                        "← →"
                    } else {
                        "PgUp / PgDn"
                    },
                    "切页",
                ))
            })
            .when(!self.items.is_empty(), |d| d.child(hint("Space", "预览")))
            .child(hint("Enter", "粘贴"))
            .child(format!("{} 条", self.items.len()))
    }
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.drag_scroll_tabs(window, cx);
        let list = div()
            .p(px(7.))
            .flex_1()
            .min_h_0()
            .when(self.items.is_empty(), |d| {
                d.flex()
                    .items_center()
                    .justify_center()
                    .text_color(rgb(DIM))
                    .child(if self.tab() == HOME {
                        "暂无历史记录"
                    } else {
                        "从其他页将条目拖到此标签页"
                    })
            })
            .when(!self.items.is_empty(), |d| {
                d.child(
                    uniform_list(
                        "clips",
                        self.items.len(),
                        cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                            range.map(|i| this.row(i, cx)).collect::<Vec<_>>()
                        }),
                    )
                    .size_full()
                    .track_scroll(&self.scroll),
                )
            });
        div()
            .id("panel")
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(0xffffff))
            .text_color(rgb(0x182130))
            .text_size(px(14.))
            .font_family("Microsoft YaHei UI")
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::key))
            .relative()
            .when(self.sheet.as_ref().is_none_or(Sheet::compact), |d| {
                d.child(self.header(cx))
                    .child(self.tab_bar(cx))
                    .when(self.page > 0, |d| d.child(self.modes(cx)))
                    .child(list)
                    .child(self.footer())
            })
            .when_some(self.sheet.as_ref(), |d, sheet| {
                d.child(self.sheet_view(sheet, cx))
            })
    }
}
