//! Desktop backup choices are explicitly scoped to replacement mode.
use super::*;
use gpui_kit::component::radio::{Radio, RadioGroup};

pub(super) fn hint(mode: BackupMode) -> &'static str {
    match mode {
        BackupMode::Folder => "replace-hint",
        BackupMode::Trash => "backup-trash-hint",
        BackupMode::None => "backup-none-hint",
    }
}

impl SvelpixApp {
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
