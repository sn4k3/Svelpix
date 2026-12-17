//! Where separate copies go: next to each source with a suffix, or a chosen folder.
use super::*;
use gpui_kit::AppContext as _;
use gpui_kit::component::input::{Input, InputEvent};
use gpui_kit::component::radio::{Radio, RadioGroup};

impl SvelpixApp {
    pub(super) fn copy_suffix_input(
        settings: &Settings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<InputState>, Subscription) {
        let suffix = settings.copy_suffix.clone();
        let state = cx.new(|cx| InputState::new(window, cx).default_value(suffix));
        let events = cx.subscribe(&state, |this, state, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                let value = state.read(cx).value().to_string();
                if value != this.settings.copy_suffix {
                    this.settings.copy_suffix = value;
                    this.save();
                    cx.notify();
                }
            }
        });
        (state, events)
    }

    pub(super) fn same_folder_copies(&self) -> bool {
        !self.settings.replace_originals
            && self.settings.copy_destination == CopyDestination::SameFolder
    }

    /// Chosen output folder, only when copies go to a folder.
    pub(super) fn copy_output_dir(&self) -> Option<&PathBuf> {
        self.settings.output_dir.as_ref().filter(|_| {
            !self.settings.replace_originals
                && self.settings.copy_destination == CopyDestination::Folder
        })
    }

    /// Copies to a folder that has not been chosen yet.
    pub(super) fn needs_output_dir(&self) -> bool {
        !self.settings.replace_originals
            && self.settings.copy_destination == CopyDestination::Folder
            && self.settings.output_dir.is_none()
    }

    pub(super) fn copy_destination_controls(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let options = [
            (CopyDestination::SameFolder, "copy-destination-same-folder"),
            (CopyDestination::Folder, "copy-destination-folder"),
        ];
        let group = RadioGroup::vertical("copy-destination")
            .disabled(self.running.is_some())
            .selected_index(
                options
                    .iter()
                    .position(|(dest, _)| *dest == self.settings.copy_destination),
            )
            .children(
                options
                    .iter()
                    .map(|(_, key)| Radio::new(*key).label(self.t(key))),
            )
            .on_change(cx.listener(move |this, index: &usize, _, cx| {
                if let Some((dest, _)) = options.get(*index) {
                    this.settings.copy_destination = *dest;
                    this.notice = None;
                    this.save();
                    cx.notify();
                }
            }));
        let suffix = &self.settings.copy_suffix;
        let valid = is_valid_copy_suffix(suffix);
        let hint = if valid {
            self.t_args(
                "copy-suffix-example",
                &[("name", Arg::from(format!("IMG_0001{suffix}.jpg")))],
            )
        } else {
            self.t("copy-suffix-invalid")
        };
        v_flex()
            .gap_2()
            .flex_shrink_0()
            .child(group)
            .when(self.same_folder_copies(), |el| {
                el.child(
                    h_flex()
                        .gap_2()
                        .text_sm()
                        .child(self.t("copy-suffix"))
                        .child(
                            div().flex_1().min_w_0().child(
                                Input::new(&self.copy_suffix)
                                    .small()
                                    .disabled(self.running.is_some())
                                    .aria_label(self.t("copy-suffix")),
                            ),
                        ),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(if valid {
                            cx.theme().muted_foreground
                        } else {
                            cx.theme().danger
                        })
                        .child(hint),
                )
            })
    }
}
