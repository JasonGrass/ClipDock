use super::*;
use gpui::{Pixels, Size, StyledImage, img, point};
use gpui_component::scroll::{ScrollableElement, ScrollbarAxis};

const MAX_ZOOM: u8 = 4;

// 图片先等比适应窗口，再放大。短边仍不足一屏时保留居中留白。
fn canvas_size(area: Size<Pixels>, (w, h): (u32, u32), zoom: u8) -> Size<Pixels> {
    let scale = (area.width / w as f32).min(area.height / h as f32) * zoom as f32;
    size(
        area.width.max(scale * w as f32),
        area.height.max(scale * h as f32),
    )
}

impl Panel {
    fn zoom_to(&mut self, next: u8, cx: &mut Context<Self>) {
        if let Some(Sheet::Image {
            zoom,
            scroll,
            dimensions,
            ..
        }) = &mut self.sheet
        {
            let area = scroll.bounds().size;
            let old = canvas_size(area, *dimensions, *zoom);
            let new = canvas_size(area, *dimensions, next);
            let offset = scroll.offset();
            // 缩放时保持当前视野中心，避免长截图跳回左上角。
            let center = |length: Pixels, pos: Pixels, from: Pixels, to: Pixels| {
                length / 2. - (length / 2. - pos) * (to / from)
            };
            if old.width > px(0.) && old.height > px(0.) {
                scroll.set_offset(point(
                    center(area.width, offset.x, old.width, new.width),
                    center(area.height, offset.y, old.height, new.height),
                ));
            }
            *zoom = next;
            cx.notify();
        }
    }

    pub(super) fn image_view(
        path: &Path,
        dimensions: (u32, u32),
        zoom: u8,
        scroll: &ScrollHandle,
        cx: &mut Context<Self>,
    ) -> Div {
        let canvas = canvas_size(scroll.bounds().size, dimensions, zoom);
        let image = img(path.to_owned())
            .absolute()
            .inset_0()
            .size_full()
            .with_fallback(|| div().child("无法加载图片").into_any_element());
        let zoom_button = |id, icon, label, next| {
            button(id, icon, label)
                .when(next == zoom, |d| d.opacity(0.45))
                .on_click(cx.listener(move |this, _, _, cx| this.zoom_to(next, cx)))
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .flex_none()
                    .child(
                        div()
                            .flex_1()
                            .text_xs()
                            .text_color(rgb(DIM))
                            .child(format!("{} × {} px", dimensions.0, dimensions.1)),
                    )
                    .child(zoom_button(
                        "zoom-out",
                        "\u{E738}",
                        "缩小",
                        (zoom - 1).max(1),
                    ))
                    .child(
                        div()
                            .w(px(46.))
                            .text_center()
                            .text_size(px(13.))
                            .child(format!("{zoom}×")),
                    )
                    .child(zoom_button(
                        "zoom-in",
                        "\u{E710}",
                        "放大",
                        (zoom + 1).min(MAX_ZOOM),
                    ))
                    .child(zoom_button("fit", "\u{E9A6}", "适应窗口", 1)),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .rounded_lg()
                    .bg(rgb(0xe5ebf4))
                    .child(
                        div()
                            .id("photo-area")
                            .absolute()
                            .inset_0()
                            .size_full()
                            .overflow_scroll()
                            .track_scroll(scroll)
                            .child(
                                div()
                                    .id("photo")
                                    .relative()
                                    .size_full()
                                    .when(zoom > 1, |d| d.w(canvas.width).h(canvas.height))
                                    .cursor_pointer()
                                    .child(image)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.zoom_to(if zoom == 1 { 2 } else { 1 }, cx)
                                    })),
                            ),
                    )
                    .scrollbar(scroll, ScrollbarAxis::Both),
            )
    }

    pub(super) fn file_view(
        paths: &[String],
        index: usize,
        input: &Entity<TextareaState>,
        cx: &mut Context<Self>,
    ) -> Div {
        let path = Path::new(&paths[index]);
        let name = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy()
            .into_owned();
        let nav = |id, icon, label, step| {
            button(id, icon, label)
                .on_click(cx.listener(move |this, _, window, cx| this.step_file(step, window, cx)))
        };
        card()
            .flex_1()
            .min_h_0()
            .py_3()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .h(px(34.))
                    .flex_none()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(name),
                    )
                    .when(paths.len() > 1, |d| {
                        d.child(nav("previous", "\u{E76B}", "上一项", -1))
                            .child(div().text_xs().text_color(rgb(DIM)).child(format!(
                                "{} / {}",
                                index + 1,
                                paths.len()
                            )))
                            .child(nav("next", "\u{E76C}", "下一项", 1))
                    }),
            )
            .child(div().h(px(1.)).bg(rgb(LINE)))
            .child(label("完整路径"))
            .child(
                div().flex_1().min_h_0().child(
                    Textarea::new(input)
                        .aria_label("完整路径")
                        .h(relative(1.))
                        .appearance(false)
                        .readonly(true),
                ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fit_and_zoom_preserve_the_short_axis() {
        let area = size(px(400.), px(300.));
        assert_eq!(canvas_size(area, (1600, 400), 1), area);
        assert_eq!(canvas_size(area, (1600, 400), 2), size(px(800.), px(300.)));
        assert_eq!(canvas_size(area, (400, 1600), 2), size(px(400.), px(600.)));
    }
}
