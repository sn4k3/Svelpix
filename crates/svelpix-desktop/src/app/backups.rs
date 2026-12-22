//! Desktop backup choices are explicitly scoped to replacement mode.
use super::*;
use gpui_kit::AppContext as _;
use gpui_kit::component::input::{InputEvent, NumberInput};
use gpui_kit::component::radio::{Radio, RadioGroup};

/// Ten years; longer periods are better served by keeping backups forever (0).
const MAX_RETENTION_DAYS: u32 = 3650;

/// A whole number of days within the supported range.
fn parse_retention(text: &str) -> Option<u32> {
    if !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok().filter(|days| *days <= MAX_RETENTION_DAYS)
}

pub(super) fn hint(mode: BackupMode) -> &'static str {
    match mode {
        BackupMode::Folder => "replace-hint",
        BackupMode::Trash => "backup-trash-hint",
        BackupMode::None => "backup-none-hint",
    }
}

impl SvelpixApp {
    pub(super) fn backup_retention_input(
        settings: &Settings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<InputState>, Subscription) {
        let days = settings.backup_retention_days.to_string();
        let state = cx.new(|cx| {
            InputState::new(window, cx)
                .validate(|text, _| text.is_empty() || parse_retention(text).is_some())
                .step(1.)
                .min(0.)
                .max(f64::from(MAX_RETENTION_DAYS))
                .default_value(days)
        });
        // Saved as typed or stepped; pruning only runs at startup and after
        // in-place batches, so intermediate values delete nothing.
        let events = cx.subscribe(&state, |this, state, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change)
                && let Some(days) = parse_retention(&state.read(cx).value())
                && days != this.settings.backup_retention_days
            {
                this.settings.backup_retention_days = days;
                this.save();
                cx.notify();
            }
        });
        (state, events)
    }

    pub(super) fn backup_retention_control(&self) -> impl IntoElement {
        let label = self.t("settings-backup-retention-days");
        // Same layout as `switch_row`: label on the left, control on the right.
        h_flex()
            .gap_3()
            .text_sm()
            .child(div().min_w_0().flex_1().child(label.clone()))
            .child(
                div().flex_shrink_0().w(rems(9.)).child(
                    NumberInput::new(&self.backup_retention_input)
                        .small()
                        .accessibility_label(label)
                        .disabled(self.running.is_some()),
                ),
            )
    }

    pub(super) fn backup_directory(&self) -> Option<PathBuf> {
        let local = || self.store.as_ref().map(SettingsStore::backup_dir);
        match self.settings.backup_mode {
            BackupMode::None => None,
            BackupMode::Trash => local(),
            BackupMode::Folder => self
                .settings
                .backup_folder
                .as_ref()
                .map(|p| p.join(svelpix_runtime::settings::backup_folder_name()))
                .or_else(local),
        }
    }

    fn choose_backup_folder(&mut self, cx: &mut Context<Self>) {
        let picker = rfd::AsyncFileDialog::new()
            .set_title(self.t("backup-folder").to_string())
            .pick_folder();
        cx.spawn(async move |this, cx| {
            if let Some(folder) = picker.await {
                let _ = this.update(cx, |this, cx| {
                    if this.running.is_none() && this.settings.replace_originals {
                        this.settings.backup_folder = Some(folder.path().to_owned());
                        this.save();
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    pub(super) fn backup_controls(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let options = [
            (BackupMode::Folder, "backup-folder"),
            (BackupMode::Trash, "backup-trash"),
            (BackupMode::None, "backup-none"),
        ];
        let group = RadioGroup::vertical("backup-mode")
            .disabled(self.running.is_some())
            .selected_index(
                options
                    .iter()
                    .position(|(mode, _)| *mode == self.settings.backup_mode),
            )
            .children(
                options
                    .iter()
                    .map(|(_, key)| Radio::new(*key).label(self.t(key))),
            )
            .on_change(cx.listener(move |this, index: &usize, _, cx| {
                if let Some((mode, _)) = options.get(*index) {
                    this.settings.backup_mode = *mode;
                    this.settings.auto_replace = false;
                    this.save();
                    cx.notify();
                }
            }));
        let folder = self
            .backup_directory()
            .filter(|_| self.settings.backup_mode == BackupMode::Folder);
        v_flex()
            .gap_2()
            .flex_shrink_0()
            .child(group)
            .when_some(folder, |el, dir| {
                let path = dir.display().to_string();
                let label = self
                    .settings
                    .backup_folder
                    .as_deref()
                    .map_or_else(|| self.t("backup-default"), |p| display_name(p).into());
                el.child(
                    Button::new("backup-location")
                        .small()
                        .w_full()
                        .icon(IconName::FolderOpen)
                        .label(label)
                        .tooltip(path)
                        .disabled(self.running.is_some())
                        .on_click(cx.listener(|this, _, _, cx| this.choose_backup_folder(cx))),
                )
            })
            .child(
                div()
                    .text_sm()
                    .text_color(if self.settings.backup_mode == BackupMode::None {
                        cx.theme().danger
                    } else {
                        cx.theme().muted_foreground
                    })
                    .child(self.t(hint(self.settings.backup_mode))),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{MAX_RETENTION_DAYS, parse_retention};

    #[test]
    fn retention_accepts_only_whole_days_in_range() {
        assert_eq!(parse_retention("0"), Some(0));
        assert_eq!(parse_retention("30"), Some(30));
        assert_eq!(parse_retention("3650"), Some(MAX_RETENTION_DAYS));
        for rejected in ["", "3651", "-1", "+5", "1.5", " 7", "1e3", "99999999999"] {
            assert_eq!(parse_retention(rejected), None, "{rejected:?}");
        }
    }
}
