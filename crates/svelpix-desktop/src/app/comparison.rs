//! Both canvases sample the same normalized image coordinates. In slider
//! mode one canvas shows the original left of a draggable divider and the
//! copy right of it, at the same coordinates.
use super::*;
use gpui_kit::{
    Bounds, CursorStyle, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, ScrollEvent,
    Size, point,
};
use std::{cell::Cell, rc::Rc};

const MAX_ZOOM: f32 = 8.0;
const STEP: f32 = 1.25;

#[derive(Clone, Copy, Default)]
struct Frame {
    panel: Bounds<Pixels>,
    native: Size<Pixels>,
    dpi: f32,
}

impl Frame {
    fn new(panel: Bounds<Pixels>, width: u32, height: u32, dpi: f32) -> Self {
        Self {
            panel,
            native: gpui_kit::size(px(width as f32 / dpi), px(height as f32 / dpi)),
            dpi,
        }
    }

    fn fit(self) -> f32 {
        if self.native.width <= px(0.) || self.native.height <= px(0.) {
            return 1.;
        }
        (self.panel.size.width / self.native.width)
            .min(self.panel.size.height / self.native.height)
            .clamp(f32::EPSILON, 1.)
    }

    fn snap(self, value: Pixels) -> Pixels {
        px((f32::from(value) * self.dpi).round() / self.dpi)
    }
}

#[derive(Clone, Copy)]
struct Transform {
    // None tracks Fit on resize. Explicit scales are physical pixels per image pixel.
    zoom: Option<f32>,
    // Displacement from center in fractions of the scaled image.
    offset: Point<f32>,
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            zoom: None,
            offset: point(0., 0.),
        }
    }
}

impl Transform {
    fn scale(self, frame: Frame) -> f32 {
        self.zoom.unwrap_or_else(|| frame.fit())
    }

    fn scaled_size(&self, frame: Frame) -> Size<Pixels> {
        let scale = self.scale(frame);
        gpui_kit::size(frame.native.width * scale, frame.native.height * scale)
    }

    fn constrain(&mut self, frame: Frame) {
        let size = self.scaled_size(frame);
        let limit = |v: f32, panel: Pixels, image: Pixels| {
            let max = if image > panel {
                (1. - panel / image) * 0.5
            } else {
                0.
            };
            v.clamp(-max, max)
        };
        self.offset.x = limit(self.offset.x, frame.panel.size.width, size.width);
        self.offset.y = limit(self.offset.y, frame.panel.size.height, size.height);
    }

    fn pan(&mut self, frame: Frame, delta: Point<Pixels>) {
        let size = self.scaled_size(frame);
        if size.width > px(0.) && size.height > px(0.) {
            self.offset.x += delta.x / size.width;
            self.offset.y += delta.y / size.height;
            self.constrain(frame);
        }
    }

    fn zoom_to(&mut self, frame: Frame, zoom: f32, anchor: Point<Pixels>) {
        self.constrain(frame);
        let old = self.scale(frame);
        self.zoom = if zoom < frame.fit() {
            None
        } else {
            Some(zoom.min(MAX_ZOOM))
        };
        // Keep the point under the cursor fixed unless an edge is reached.
        self.pan(
            frame,
            (anchor - frame.panel.center()) * (1. - self.scale(frame) / old),
        );
    }

    fn bounds(mut self, frame: Frame) -> Bounds<Pixels> {
        self.constrain(frame);
        let size = self.scaled_size(frame);
        let center = frame.panel.center();
        Bounds::new(
            point(
                frame.snap(center.x + size.width * (self.offset.x - 0.5)),
                frame.snap(center.y + size.height * (self.offset.y - 0.5)),
            ),
            size,
        )
    }
}

fn paint_tiles(
    window: &mut Window,
    image: &preview::PreviewImage,
    frame: Frame,
    transform: Transform,
    clip: Bounds<Pixels>,
) {
    let area = transform.bounds(frame);
    let scale = transform.scale(frame);
    let edge = |origin: Pixels, n: u32| frame.snap(origin + px(n as f32 * scale / frame.dpi));
    for tile in &image.tiles {
        // Adjacent tiles share rounded edges, including at fractional Windows DPI.
        let left = edge(area.origin.x, tile.x);
        let top = edge(area.origin.y, tile.y);
        let right = edge(area.origin.x, tile.x + tile.width);
        let bottom = edge(area.origin.y, tile.y + tile.height);
        let rect = Bounds::new(point(left, top), gpui_kit::size(right - left, bottom - top));
        let visible = rect.intersect(&clip);
        if visible.size.width <= px(0.) || visible.size.height <= px(0.) {
            continue;
        }
        let texture = if scale <= 0.25 {
            tile.small.as_ref().unwrap_or(&tile.full)
        } else {
            &tile.full
        };
        // Whole tiles under a content mask: cropping through `paint_image`
        // rounds the crop to whole texels and stretches it to the visible
        // area, so a zoomed image shifts as the clip edge moves.
        window.with_content_mask(Some(gpui_kit::ContentMask { bounds: clip }), |window| {
            let _ = window.paint_image(rect, rect, Corners::default(), texture.clone(), 0, false);
        });
    }
}

/// Where the divider is on screen: `split` is a fraction of the image width,
/// so the divider stays on the same image column through zoom and pan.
/// Returns the unclamped screen x of the cut and the visible image area.
fn split_geometry(frame: Frame, transform: Transform, split: f32) -> (Pixels, Bounds<Pixels>) {
    let area = transform.bounds(frame);
    let cut = frame.snap(area.origin.x + area.size.width * split);
    (cut, area.intersect(&frame.panel))
}

/// The divider is drawn only where it crosses the visible image.
fn divider_visible(cut: Pixels, visible: Bounds<Pixels>) -> bool {
    visible.size.height > px(0.) && cut >= visible.left() && cut <= visible.right()
}

/// What one canvas shows.
pub(super) enum Pane {
    Single(Arc<preview::PreviewImage>),
    /// The original left of the divider, the copy right of it.
    Split {
        before: Arc<preview::PreviewImage>,
        after: Arc<preview::PreviewImage>,
        /// Keyboard focus and accessible name of the divider.
        focus: gpui_kit::FocusHandle,
        label: SharedString,
    },
}

/// Divider position as a fraction of the pane width.
const SPLIT_STEP: f32 = 0.05;

pub(super) struct View {
    transform: Transform,
    frames: [Rc<Cell<Frame>>; 2],
    drag: Option<(usize, Point<Pixels>)>,
    split: f32,
    split_drag: bool,
}

impl Default for View {
    fn default() -> Self {
        Self {
            transform: Transform::default(),
            frames: Default::default(),
            drag: None,
            split: 0.5,
            split_drag: false,
        }
    }
}

impl View {
    pub(super) fn pane(
        &self,
        index: usize,
        content: Pane,
        cx: &Context<SvelpixApp>,
    ) -> impl IntoElement + use<> {
        let frame = self.frames[index].clone();
        let transform = self.transform;
        let split = self.split;
        let divider_parts = match &content {
            Pane::Split { focus, label, .. } => Some((focus.clone(), label.clone())),
            Pane::Single(_) => None,
        };
        let entity = cx.entity().downgrade();
        div()
            .relative()
            .size_full()
            .when(transform.scale(frame.get()) > frame.get().fit(), |el| {
                el.cursor(if self.drag.is_some() {
                    CursorStyle::ClosedHand
                } else {
                    CursorStyle::OpenHand
                })
            })
            .on_scroll(cx.listener(move |app, event: &ScrollEvent, _, cx| {
                let Some(p) = &mut app.preview else { return };
                let delta = f32::from(event.delta.pixel_delta(px(16.)).y);
                if delta == 0. {
                    return;
                }
                let view = &mut p.view;
                let zoom = view.transform.scale(view.frames[index].get()) * STEP.powf(delta / 48.);
                view.transform
                    .zoom_to(view.frames[index].get(), zoom, event.position);
                cx.stop_propagation();
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |app, event: &MouseDownEvent, _, cx| {
                    let Some(p) = &mut app.preview else { return };
                    let layout = p.view.frames[index].get();
                    if p.view.transform.scale(layout) > layout.fit() {
                        p.view.drag = Some((index, event.position));
                        cx.notify();
                    }
                }),
            )
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, cx| {
                        let dpi = window.scale_factor();
                        let first = match &content {
                            Pane::Single(image) | Pane::Split { before: image, .. } => image,
                        };
                        let layout = Frame::new(bounds, first.width, first.height, dpi);
                        let old = frame.replace(layout);
                        if index == 0 && (old.panel.size != bounds.size || old.dpi != layout.dpi) {
                            window.defer(cx, move |_, cx| {
                                let _ = entity.update(cx, |_, cx| cx.notify());
                            });
                        }
                        match &content {
                            Pane::Single(image) => {
                                paint_tiles(window, image, layout, transform, bounds);
                            }
                            Pane::Split { before, after, .. } => {
                                let (cut, visible) = split_geometry(layout, transform, split);
                                let cut = cut.clamp(bounds.left(), bounds.right());
                                let left = Bounds::from_corners(
                                    bounds.origin,
                                    point(cut, bounds.bottom()),
                                );
                                let right = Bounds::from_corners(
                                    point(cut, bounds.top()),
                                    bounds.bottom_right(),
                                );
                                paint_tiles(window, before, layout, transform, left);
                                let other = Frame::new(bounds, after.width, after.height, dpi);
                                paint_tiles(window, after, other, transform, right);
                                // The line is painted at the snapped cut itself, so the
                                // two never drift apart by a sub-pixel while dragging.
                                if divider_visible(cut, visible) {
                                    let width = px(2.);
                                    window.paint_quad(gpui_kit::fill(
                                        Bounds::new(
                                            point(layout.snap(cut - width / 2.), visible.top()),
                                            gpui_kit::size(width, visible.size.height),
                                        ),
                                        gpui_kit::white(),
                                    ));
                                }
                            }
                        }
                    },
                )
                .size_full(),
            )
            .when_some(divider_parts, |el, (focus, label)| {
                // Placed from the last layout and the current zoom and pan.
                let layout = self.frames[index].get();
                let (cut, visible) = split_geometry(layout, transform, split);
                el.when(divider_visible(cut, visible), |el| {
                    el.child(divider(
                        split,
                        cut - layout.panel.left(),
                        visible.top() - layout.panel.top(),
                        visible.size.height,
                        &focus,
                        label,
                        cx,
                    ))
                })
            })
    }

    /// Move the divider by keyboard; `None` puts it at the middle of what
    /// is visible, so it comes back into view after zoom or pan.
    pub(super) fn nudge_split(&mut self, steps: Option<f32>) {
        self.split = match steps {
            Some(n) => (self.split + n * SPLIT_STEP).clamp(0., 1.),
            None => {
                let frame = self.frames[0].get();
                let (_, visible) = split_geometry(frame, self.transform, self.split);
                self.split_at(visible.center().x)
            }
        };
    }

    /// The image fraction under screen position `x`.
    fn split_at(&self, x: Pixels) -> f32 {
        let area = self.transform.bounds(self.frames[0].get());
        if area.size.width <= px(0.) {
            return 0.5;
        }
        ((x - area.origin.x) / area.size.width).clamp(0., 1.)
    }

    pub(super) fn track_drag(row: gpui_kit::Div, cx: &Context<SvelpixApp>) -> gpui_kit::Div {
        row.on_mouse_move(cx.listener(|app, event: &MouseMoveEvent, _, cx| {
            let Some(p) = &mut app.preview else { return };
            if p.view.split_drag {
                if !event.dragging() {
                    p.view.split_drag = false;
                } else {
                    // Never past the visible part of the image.
                    let frame = p.view.frames[0].get();
                    let (_, visible) = split_geometry(frame, p.view.transform, p.view.split);
                    let x = event.position.x.clamp(visible.left(), visible.right());
                    p.view.split = p.view.split_at(x);
                }
                cx.notify();
                return;
            }
            let Some((index, last)) = p.view.drag.take() else {
                return;
            };
            if event.dragging() {
                p.view
                    .transform
                    .pan(p.view.frames[index].get(), event.position - last);
                p.view.drag = Some((index, event.position));
            }
            cx.notify();
        }))
        .on_mouse_up(MouseButton::Left, cx.listener(SvelpixApp::end_pan))
        .on_mouse_up_out(MouseButton::Left, cx.listener(SvelpixApp::end_pan))
    }
}

/// Placeholder while the photos load: a soft highlight sweeps across the
/// surface. With reduced motion it renders as a still surface.
pub(super) fn loading_surface(
    id: &'static str,
    cx: &Context<SvelpixApp>,
) -> impl IntoElement + use<> {
    use gpui_kit::{Animation, AnimationExt as _, ease_in_out, linear_color_stop, linear_gradient};
    let theme = cx.theme();
    let glow = gpui_kit::white().opacity(if theme.mode.is_dark() { 0.07 } else { 0.5 });
    let clear = glow.opacity(0.);
    let half = |from, to| {
        div().flex_1().h_full().bg(linear_gradient(
            90.,
            linear_color_stop(from, 0.),
            linear_color_stop(to, 1.),
        ))
    };
    div()
        .relative()
        .size_full()
        .overflow_hidden()
        .rounded_md()
        .bg(theme.skeleton)
        .flex()
        .items_center()
        .justify_center()
        .child(
            Icon::new(Symbol::Images)
                .size(rems(3.))
                .text_color(theme.muted_foreground.opacity(0.35)),
        )
        .child(
            h_flex()
                .absolute()
                .top_0()
                .bottom_0()
                .w(gpui_kit::relative(0.6))
                .child(half(clear, glow))
                .child(half(glow, clear))
                .with_animation(
                    id,
                    Animation::new(Duration::from_millis(1600))
                        .repeat()
                        .with_easing(ease_in_out),
                    // From fully left of the surface to fully right of it.
                    |band, t| band.left(gpui_kit::relative(-0.6 + 1.6 * t)),
                ),
        )
}

/// The draggable divider: a line with a round grip, wider to hit than it
/// looks. Tab focuses it; Left/Right move it, Home re-centers it.
fn divider(
    split: f32,
    left: Pixels,
    top: Pixels,
    height: Pixels,
    focus: &gpui_kit::FocusHandle,
    label: SharedString,
    cx: &Context<SvelpixApp>,
) -> impl IntoElement + use<> {
    let line = gpui_kit::white();
    let ring = cx.theme().ring;
    div()
        .id("preview-divider")
        .track_focus(focus)
        .role(Role::Slider)
        .aria_label(label)
        .aria_orientation(gpui_kit::accesskit::Orientation::Horizontal)
        .aria_numeric_value(f64::from((split * 100.).round()))
        .aria_min_numeric_value(0.)
        .aria_max_numeric_value(100.)
        .aria_numeric_value_step(f64::from(SPLIT_STEP * 100.))
        // Keyboard focus only, and without a border: a border would shift
        // the grip while it is dragged.
        .focus_visible(move |style| style.bg(ring.opacity(0.35)).rounded_md())
        .on_key_down(cx.listener(|app, event: &gpui_kit::KeyDownEvent, _, cx| {
            let steps = match event.keystroke.key.as_str() {
                "left" => Some(-1.),
                "right" => Some(1.),
                "home" => None,
                _ => return,
            };
            if let Some(p) = &mut app.preview {
                p.view.nudge_split(steps);
            }
            cx.stop_propagation();
            cx.notify();
        }))
        .absolute()
        .top(top)
        .h(height)
        .left(left - px(12.))
        .w(px(24.))
        .flex()
        .items_center()
        .justify_center()
        .cursor(CursorStyle::ResizeLeftRight)
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|app, _: &MouseDownEvent, window, cx| {
                window.focus(&app.divider_focus, cx);
                if let Some(p) = &mut app.preview {
                    p.view.split_drag = true;
                    p.view.drag = None;
                }
                cx.stop_propagation();
                cx.notify();
            }),
        )
        .child(
            div()
                .size(px(28.))
                .rounded_full()
                .bg(line)
                .shadow_md()
                .flex()
                .items_center()
                .justify_center()
                .text_color(gpui_kit::black())
                .child(Icon::new(Symbol::ChevronsLeftRight).small()),
        )
}

impl SvelpixApp {
    fn end_pan(&mut self, _: &gpui_kit::MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.preview.as_mut() else {
            return;
        };
        let split = std::mem::take(&mut p.view.split_drag);
        if p.view.drag.take().is_some() || split {
            cx.notify();
        }
    }

    /// Toggle between side-by-side panes and one pane with a divider.
    pub(super) fn toggle_preview_slider(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.preview.as_mut().filter(|p| p.allows_slider()) else {
            return;
        };
        p.view.split_drag = false;
        p.view.drag = None;
        self.settings.preview_slider = !self.settings.preview_slider;
        self.save();
        cx.notify();
    }

    /// One image pixel per physical screen pixel.
    pub(super) fn preview_native(&mut self, cx: &mut Context<Self>) {
        if let Some(p) = &mut self.preview {
            let frame = p.view.frames[0].get();
            p.view.transform.zoom_to(frame, 1., frame.panel.center());
            p.view.drag = None;
            cx.notify();
        }
    }

    pub(super) fn preview_fit(&mut self, cx: &mut Context<Self>) {
        if let Some(p) = &mut self.preview {
            p.view.transform = Transform::default();
            p.view.drag = None;
            cx.notify();
        }
    }

    pub(super) fn preview_mode_button(&self, slider: bool, cx: &Context<Self>) -> Button {
        let label = self.t("preview-slider");
        Button::new("preview-mode")
            .small()
            .icon(Icon::new(Symbol::SquareSplitHorizontal))
            .accessibility_label(label.clone())
            .tooltip_with_action(label, &PreviewSlider, Some(PREVIEW_CONTEXT))
            .selected(slider)
            .on_click(cx.listener(|app, _, _, cx| app.toggle_preview_slider(cx)))
    }

    pub(super) fn zoom_controls(
        &self,
        view: &View,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let layout = view.frames[0].get();
        let scale = view.transform.scale(layout);
        let button = |id, icon, key, factor| {
            let label = self.t(key);
            Button::new(id)
                .small()
                .icon(icon)
                .accessibility_label(label.clone())
                .tooltip(label)
                .disabled(if factor > 1. {
                    scale >= MAX_ZOOM
                } else {
                    scale <= layout.fit()
                })
                .on_click(cx.listener(move |app, _, _, cx| {
                    if let Some(p) = &mut app.preview {
                        let frame = p.view.frames[0].get();
                        p.view
                            .transform
                            .zoom_to(frame, scale * factor, frame.panel.center());
                        cx.notify();
                    }
                }))
        };
        h_flex()
            .gap_1()
            .child(button(
                "preview-minus",
                IconName::Minus,
                "preview-zoom-out",
                1. / STEP,
            ))
            .child(
                div()
                    .w(rems(3.5))
                    .text_center()
                    .text_sm()
                    .child(self.t_args(
                        "preview-zoom",
                        &[("percent", Arg::from((scale * 100.).round() as u64))],
                    )),
            )
            .child(button(
                "preview-plus",
                IconName::Plus,
                "preview-zoom-in",
                STEP,
            ))
            .child(
                Button::new("preview-native")
                    .small()
                    .label(self.t("preview-native"))
                    .tooltip_with_action(
                        self.t("preview-native-hint"),
                        &PreviewNative,
                        Some(PREVIEW_CONTEXT),
                    )
                    .selected(view.transform.zoom == Some(1.))
                    .on_click(cx.listener(|app, _, _, cx| app.preview_native(cx))),
            )
            .child(
                Button::new("preview-fit")
                    .small()
                    .label(self.t("preview-fit"))
                    .tooltip_with_action(
                        self.t("preview-fit-hint"),
                        &PreviewFit,
                        Some(PREVIEW_CONTEXT),
                    )
                    .disabled(view.transform.zoom.is_none())
                    .on_click(cx.listener(|app, _, _, cx| app.preview_fit(cx))),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::size;

    fn frame(x: f32) -> Frame {
        Frame {
            panel: Bounds::new(point(px(x), px(0.)), size(px(400.), px(400.))),
            native: size(px(400.), px(200.)),
            dpi: 1.,
        }
    }

    #[test]
    fn zoom_preserves_pointer_and_tracks_same_point_on_both_sides() {
        let mut view = Transform::default();
        let left = frame(0.);
        let right = frame(420.);
        view.zoom_to(right, 2., point(px(720.), px(200.)));
        // 75% of each image remains at x=300 inside its own pane.
        for pane in [left, right] {
            let image = view.bounds(pane);
            assert_eq!(
                image.origin.x + image.size.width * 0.75,
                pane.panel.origin.x + px(300.)
            );
        }
        view.pan(right, point(px(50.), px(90.)));
        assert_eq!(view.bounds(left).origin, point(px(-250.), px(0.)));
        assert_eq!(view.bounds(right).origin, point(px(170.), px(0.)));
    }

    #[test]
    fn actual_size_uses_physical_pixels_even_for_a_wide_panorama() {
        let panel = Bounds::new(point(px(0.3), px(12.7)), size(px(500.), px(401.)));
        let mut view = Transform::default();
        let frame = Frame::new(panel, 19200, 3000, 1.5);
        assert!(frame.fit() < 1. / 8.);
        view.zoom_to(frame, 1., panel.center());
        view.pan(frame, point(px(7.3), px(-5.4)));
        for dpi in [1., 1.25, 1.5, 2.] {
            let frame = Frame::new(panel, 19200, 3000, dpi);
            let bounds = view.bounds(frame);
            assert_eq!(f32::from(bounds.size.width) * dpi, 19200.);
            assert_eq!(f32::from(bounds.size.height) * dpi, 3000.);
            let x = f32::from(bounds.origin.x) * dpi;
            assert!((x - x.round()).abs() < 0.002);
        }
    }

    #[test]
    fn divider_stays_on_the_same_image_column_through_zoom_and_pan() {
        let pane = frame(0.);
        let mut view = Transform::default();
        // At fit the image fills the width: a quarter in is x = 100.
        let (cut, visible) = split_geometry(pane, view, 0.25);
        assert_eq!(cut, px(100.));
        assert!(divider_visible(cut, visible));
        view.zoom_to(pane, 2., pane.panel.center());
        let image = view.bounds(pane);
        let (cut, _) = split_geometry(pane, view, 0.25);
        assert_eq!(cut, image.origin.x + image.size.width * 0.25);
        // Panned so that column leaves the panel: the divider is hidden.
        view.pan(pane, point(px(9999.), px(0.)));
        let (cut, visible) = split_geometry(pane, view, 0.95);
        assert!(!divider_visible(cut, visible));
    }

    #[test]
    fn clamps_to_image_edges_and_recenters_at_fit() {
        let pane = frame(0.);
        let mut view = Transform::default();
        view.zoom_to(pane, 50., pane.panel.center());
        assert_eq!(view.zoom, Some(MAX_ZOOM));
        view.pan(pane, point(px(9999.), px(-9999.)));
        assert_eq!(view.bounds(pane).origin, point(px(0.), px(-1200.)));
        view.zoom_to(pane, 0.2, point(px(12.), px(99.)));
        assert_eq!(view.bounds(pane), Transform::default().bounds(pane));
    }
}
