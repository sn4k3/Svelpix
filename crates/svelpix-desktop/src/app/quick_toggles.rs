//! Ctrl pressed twice on the queue opens the General on/off options in a
//! popup, so they can be switched without leaving the list.
use super::*;
use gpui_kit::{KeyDownEvent, Modifiers, ModifiersChangedEvent, MouseButton};
use std::time::Instant;

/// Longest gap between the first release and the second.
const DOUBLE_TAP: Duration = Duration::from_millis(400);

/// Recognizes two clean taps of Ctrl alone. A press that involves another
/// modifier or any key (Ctrl+C, AltGr) never counts.
#[derive(Default)]
pub(super) struct DoubleCtrl {
    /// `Some(clean)` while Ctrl is held.
    held: Option<bool>,
    last_tap: Option<Instant>,
}

impl DoubleCtrl {
    /// Returns true when this change completes the second tap.
    fn modifiers(&mut self, m: Modifiers, now: Instant) -> bool {
        let ctrl_only = m.control && !m.alt && !m.shift && !m.platform && !m.function;
        if ctrl_only {
            self.held.get_or_insert(true);
            return false;
        }
        if m.modified() {
            self.held = Some(false);
            self.last_tap = None;
            return false;
        }
        match self.held.take() {
            Some(true) => {
                if self
                    .last_tap
                    .is_some_and(|t| now.duration_since(t) <= DOUBLE_TAP)
                {
                    self.last_tap = None;
                    return true;
                }
                self.last_tap = Some(now);
            }
            Some(false) => self.last_tap = None,
            None => {}
        }
        false
    }

    /// Any key press breaks the sequence.
    fn key(&mut self) {
        if self.held.is_some() {
            self.held = Some(false);
        }
        self.last_tap = None;
    }
}

impl SvelpixApp {
    fn quick_toggles_allowed(&self) -> bool {
        self.page == Page::Queue && self.editor.is_none() && self.active_preview().is_none()
    }

    /// Listeners on the root view that feed [`DoubleCtrl`].
    pub(super) fn detect_double_ctrl(
        &self,
        root: gpui_kit::Div,
        cx: &Context<Self>,
    ) -> gpui_kit::Div {
        root.on_modifiers_changed(cx.listener(|this, event: &ModifiersChangedEvent, _, cx| {
            if this.double_ctrl.modifiers(event.modifiers, Instant::now())
                && this.quick_toggles_allowed()
            {
                this.quick_toggles = !this.quick_toggles;
                cx.notify();
            }
        }))
        .capture_key_down(cx.listener(|this, _: &KeyDownEvent, _, _| {
            this.double_ctrl.key();
        }))
    }

    /// Hint on the empty queue: Ctrl Ctrl opens Quick settings.
    pub(super) fn quick_toggles_tip(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let key = || {
            div()
                .px_1p5()
                .py_0p5()
                .rounded_sm()
                .border_1()
                .border_b_2()
                .border_color(theme.border)
                .bg(theme.background)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.foreground)
                .child("Ctrl")
        };
        h_flex()
            .gap_1p5()
            .text_xs()
            .text_color(theme.muted_foreground)
            .child(key())
            .child(key())
            .child(self.t("drop-quick-toggles"))
    }

    pub(super) fn close_quick_toggles(&mut self, cx: &mut Context<Self>) -> bool {
        if std::mem::take(&mut self.quick_toggles) {
            cx.notify();
            return true;
        }
        false
    }

    /// The popup over the queue; a click outside or Esc closes it.
    pub(super) fn render_quick_toggles(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        div()
            .id("quick-toggles")
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(gpui_kit::black().opacity(0.35))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.close_quick_toggles(cx);
                }),
            )
            .child(
                v_flex()
                    .id("quick-toggles-card")
                    .role(Role::Dialog)
                    .aria_label(self.t("quick-toggles-title"))
                    .w(rems(28.))
                    .max_w_full()
                    .gap_3()
                    .p_4()
                    .rounded_lg()
                    .border_1()
                    .border_color(theme.border)
                    .bg(theme.background)
                    .shadow_lg()
                    // Clicks inside the card stay inside it.
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(self.t("quick-toggles-title")),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child(self.t("quick-toggles-hint")),
                            ),
                    )
                    .children(self.general_switches(cx)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctrl() -> Modifiers {
        Modifiers {
            control: true,
            ..Default::default()
        }
    }

    fn tap(d: &mut DoubleCtrl, at: Instant) -> bool {
        d.modifiers(ctrl(), at);
        d.modifiers(Modifiers::default(), at)
    }

    #[test]
    fn two_quick_clean_taps_open_once() {
        let t = Instant::now();
        let mut d = DoubleCtrl::default();
        assert!(!tap(&mut d, t));
        assert!(tap(&mut d, t + Duration::from_millis(300)));
        // A third tap starts a new sequence.
        assert!(!tap(&mut d, t + Duration::from_millis(500)));
    }

    #[test]
    fn slow_taps_shortcuts_and_other_modifiers_do_not_count() {
        let t = Instant::now();
        let mut d = DoubleCtrl::default();
        assert!(!tap(&mut d, t));
        assert!(!tap(&mut d, t + Duration::from_millis(900)));

        // Ctrl+C, then Ctrl: the key press breaks the sequence.
        let mut d = DoubleCtrl::default();
        d.modifiers(ctrl(), t);
        d.key();
        assert!(!d.modifiers(Modifiers::default(), t));
        assert!(!tap(&mut d, t + Duration::from_millis(100)));

        // Ctrl+Shift released back through Ctrl alone.
        let mut d = DoubleCtrl::default();
        assert!(!tap(&mut d, t));
        d.modifiers(ctrl(), t);
        d.modifiers(
            Modifiers {
                control: true,
                shift: true,
                ..Default::default()
            },
            t,
        );
        d.modifiers(ctrl(), t);
        assert!(!d.modifiers(Modifiers::default(), t));
    }
}
