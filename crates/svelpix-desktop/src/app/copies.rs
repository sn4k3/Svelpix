//! Where separate copies go: next to each source, or a chosen folder.
use super::*;
use gpui_kit::component::radio::{Radio, RadioGroup};

impl SvelpixApp {
    pub(super) fn copy_destination_controls(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let options = [
            (CopyDestination::SameFolder, "convert-same-folder"),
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
            .on_change(cx.listener(move |this, index: &usize, window, cx| {
                if let Some((dest, _)) = options.get(*index) {
                    this.settings.copy_destination = *dest;
                    this.show_usual_name(window, cx);
                    this.notice = None;
                    this.save();
                    cx.notify();
                }
            }));
        v_flex()
            .gap_2()
            .flex_shrink_0()
            .child(group)
            .child(self.render_name_pattern(Worklist::Queue, "jpg", cx))
    }
}
