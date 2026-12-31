//! The editor of one watched folder: where its results go and the Optimize
//! settings it uses. Changes are a draft until Save.

use super::backups;
use super::copy_options::{CopiesOf, CopyOptions};
use super::preferences::alphabetical_formats;
use super::profiles::Editor;
use super::*;
use gpui_kit::component::alert::Alert;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::radio::{Radio, RadioGroup};
use svelpix_core::ImageFormat;
use svelpix_runtime::BackupMode;
use svelpix_runtime::naming;
use svelpix_runtime::request::ProfileChoice;
use svelpix_runtime::settings::WatchedFolder;

pub(super) struct FolderEditor {
    /// Not in the list until it is saved.
    new: bool,
    pub(super) draft: WatchedFolder,
    pub(super) copies: CopyOptions,
    error: Option<&'static str>,
    path_picker: Option<Task<()>>,
    _subscriptions: [Subscription; 2],
}

impl SvelpixApp {
    pub(super) fn folder_editor(&self) -> Option<&FolderEditor> {
        match &self.editor {
            Some(Editor::Folder(editor)) => Some(editor),
            _ => None,
        }
    }

    pub(super) fn folder_editor_mut(&mut self) -> Option<&mut FolderEditor> {
        match &mut self.editor {
            Some(Editor::Folder(editor)) => Some(editor),
            _ => None,
        }
    }

    /// Edit the watched folder at `path`, or add it with the current Optimize
    /// settings and the output folder of the last one.
    pub(super) fn edit_folder(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let folders = &self.settings.watched_folders;
        let saved = folders.iter().find(|folder| folder.path == path).cloned();
        let new = saved.is_none();
        let draft = saved.unwrap_or_else(|| WatchedFolder {
            output_dir: folders.last().and_then(|folder| folder.output_dir.clone()),
            ..self.settings.watched_folder(path)
        });
        let (copies, subscriptions) = Self::copy_inputs(
            CopiesOf::Folder,
            draft.max_copy_bytes,
            draft.name_pattern.clone(),
            "{name}".into(),
            window,
            cx,
        );
        self.editor = Some(Editor::Folder(FolderEditor {
            new,
            draft,
            copies,
            error: None,
            path_picker: None,
            _subscriptions: subscriptions,
        }));
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    pub(super) fn save_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let has_store = self.store.is_some();
        let Some(editor) = self.folder_editor_mut() else {
            return;
        };
        let name = editor.draft.name_pattern.trim();
        editor.error = if editor.draft.replace_originals {
            // The name applies to copies only.
            (!has_store).then_some("replace-store-required")
        } else if editor.draft.output_dir.is_none() {
            Some("watch-output-required")
        } else if !name.is_empty() && !naming::is_valid_pattern(name) {
            Some("copy-name-invalid")
        } else {
            None
        };
        if editor.error.is_some() {
            cx.notify();
            return;
        }
        let folder = editor.draft.clone();
        let folders = &mut self.settings.watched_folders;
        match folders.iter_mut().find(|saved| saved.path == folder.path) {
            Some(saved) => *saved = folder,
            None => folders.push(folder),
        }
        self.change_watched(cx);
        self.close_editor(window, cx);
    }

    /// What `{profile}` stands for in the names of this folder's copies.
    pub(super) fn folder_profile_text(&self) -> String {
        let choice = self.folder_editor().map(|editor| &editor.draft.profile);
        let profile = choice
            .and_then(|choice| self.settings.resolve_profile(choice))
            .unwrap_or(self.settings.profile);
        let name = match choice {
            Some(ProfileChoice::Custom(name)) => Some(name.as_str()),
            _ => None,
        };
        naming::profile_text(profile, name)
    }

    fn pick_folder_destination(
        &mut self,
        prompt: &'static str,
        set: fn(&mut WatchedFolder, PathBuf),
        cx: &mut Context<Self>,
    ) {
        let prompt = self.t(prompt);
        let Some(editor) = self.folder_editor_mut() else {
            return;
        };
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(prompt),
        });
        editor.path_picker = Some(cx.spawn(async move |this, cx| {
            let picked = rx.await;
            let _ = this.update(cx, |this, cx| {
                match picked {
                    Ok(Ok(Some(mut paths))) => {
                        if let (Some(editor), Some(path)) = (this.folder_editor_mut(), paths.pop())
                        {
                            set(&mut editor.draft, path);
                            editor.error = None;
                        }
                    }
                    Ok(Err(_)) => this.notice = Some(this.t("notice-dialog-failed")),
                    _ => {}
                }
                cx.notify();
            });
        }));
    }

    fn folder_switches(&self, folder: &WatchedFolder, cx: &Context<Self>) -> [gpui_kit::Div; 8] {
        let row = |key: &'static str, on, set: fn(&mut WatchedFolder, bool)| {
            self.info_switch_row(
                key,
                Switch::new(key)
                    .checked(on)
                    .on_change(self.folder_change(set, cx)),
            )
        };
        let location = Switch::new("settings-strip-location")
            // Removing all metadata includes the location.
            .checked(folder.strip_location || folder.strip_metadata)
            .disabled(folder.strip_metadata)
            .on_change(self.folder_change(|f, on| f.strip_location = on, cx));
        [
            row(
                "settings-skip-externally-optimized",
                folder.skip_externally_optimized,
                |f, on| f.skip_externally_optimized = on,
            ),
            row(
                "settings-reoptimize-copies",
                folder.reoptimize_copies,
                |f, on| f.reoptimize_copies = on,
            ),
            // Copies and replaced originals have separate opt-ins.
            if folder.replace_originals {
                row(
                    "settings-unsigned-in-place",
                    folder.unsigned_in_place,
                    |f, on| f.unsigned_in_place = on,
                )
            } else {
                row(
                    "settings-unsigned-copies",
                    folder.unsigned_copies,
                    |f, on| f.unsigned_copies = on,
                )
            },
            row("settings-discard-hdr", folder.discard_hdr, |f, on| {
                f.discard_hdr = on
            }),
            row(
                "settings-strip-debug-data",
                folder.strip_debug_data,
                |f, on| f.strip_debug_data = on,
            ),
            row(
                "settings-optimization-comment",
                folder.optimization_comment,
                |f, on| f.optimization_comment = on,
            ),
            self.info_switch_row("settings-strip-location", location),
            row("settings-strip-metadata", folder.strip_metadata, |f, on| {
                f.strip_metadata = on
            }),
        ]
    }

    fn folder_change(
        &self,
        set: fn(&mut WatchedFolder, bool),
        cx: &Context<Self>,
    ) -> impl Fn(&bool, &mut Window, &mut App) + 'static {
        cx.listener(move |this, on: &bool, _, cx| {
            if let Some(editor) = this.folder_editor_mut() {
                set(&mut editor.draft, *on);
                cx.notify();
            }
        })
    }

    fn folder_formats(&self, folder: &WatchedFolder, cx: &Context<Self>) -> gpui_kit::Div {
        let theme = cx.theme();
        let formats = alphabetical_formats()
            .into_iter()
            .filter(|format| format.supports_optimization());
        let bulk_button = |key: &'static str, checked| {
            Button::new(key)
                .small()
                .outline()
                .label(self.t(key))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let app_formats = this.settings.formats;
                    if let Some(editor) = this.folder_editor_mut() {
                        for format in ImageFormat::SWITCHABLE {
                            if app_formats.enabled(format) && format.supports_optimization() {
                                editor.draft.formats.set(format, checked);
                            }
                        }
                        cx.notify();
                    }
                }))
        };
        v_flex()
            .gap_2()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.t("settings-section-formats")),
            )
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .child(bulk_button("watch-formats-all", true))
                    .child(bulk_button("watch-formats-none", false)),
            )
            .child(
                h_flex()
                    .items_start()
                    .flex_wrap()
                    .gap_x_4()
                    .gap_y_3()
                    .children(formats.map(|format| {
                        let key = format!("settings-format-{}", format.id());
                        let label = self.t(&key);
                        let available = self.settings.formats.enabled(format);
                        let hint = self.t("watch-format-disabled");
                        let accessible = if available {
                            label.clone()
                        } else {
                            format!("{label}. {hint}").into()
                        };
                        let checkbox =
                            Checkbox::new(ElementId::from(format!("watch-{}", format.id())))
                                .small()
                                .label(label.clone())
                                .checked(available && folder.formats.enabled(format))
                                .disabled(!available)
                                .accessibility_label(accessible)
                                .on_change(cx.listener(move |this, checked: &bool, _, cx| {
                                    if let Some(editor) = this.folder_editor_mut() {
                                        editor.draft.formats.set(format, *checked);
                                        cx.notify();
                                    }
                                }));
                        v_flex()
                            .w(rems(9.))
                            .gap_1()
                            .text_sm()
                            .child(
                                h_flex()
                                    .gap_1()
                                    .child(checkbox)
                                    .child(self.info_hint(&key, label)),
                            )
                            .when(!available, |el| {
                                el.child(div().text_color(theme.muted_foreground).child(hint))
                            })
                    })),
            )
            .when(!self.settings.watched_has_formats(folder), |el| {
                el.child(
                    Alert::new("watch-formats-empty", self.t("watch-formats-empty"))
                        .icon(IconName::TriangleAlert)
                        .small(),
                )
            })
    }

    /// Replace the originals, with what happens to them, or the output folder.
    fn folder_output(&self, folder: &WatchedFolder, cx: &Context<Self>) -> gpui_kit::Div {
        let theme = cx.theme();
        let muted = |text: SharedString| {
            div()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(text)
        };
        let section = v_flex().gap_2().child(switch_row(
            self.t("replace-originals"),
            Switch::new("folder-replace")
                .checked(folder.replace_originals)
                .accessibility_label(self.t("replace-originals"))
                .on_change(cx.listener(|this, on: &bool, _, cx| {
                    if let Some(editor) = this.folder_editor_mut() {
                        editor.draft.replace_originals = *on;
                        editor.error = None;
                        cx.notify();
                    }
                })),
        ));
        if !folder.replace_originals {
            let output = folder.output_dir.as_ref().map_or_else(
                || self.t("label-output-not-set"),
                |path| path.display().to_string().into(),
            );
            return section
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(self.t("watch-output-folder")),
                )
                .child(muted(output))
                .child(
                    h_flex().child(
                        Button::new("folder-output")
                            .small()
                            .outline()
                            .label(self.t("action-choose-output"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.pick_folder_destination(
                                    "action-choose-output",
                                    |folder, path| folder.output_dir = Some(path),
                                    cx,
                                );
                            })),
                    ),
                );
        }
        let mode = folder.backup_mode;
        let group = RadioGroup::vertical("folder-backup-mode")
            .selected_index(backups::MODES.iter().position(|m| *m == mode))
            .children(
                backups::MODES
                    .map(|m| Radio::new(backups::label(m)).label(self.t(backups::label(m)))),
            )
            .on_change(cx.listener(|this, index: &usize, _, cx| {
                if let (Some(editor), Some(mode)) =
                    (this.folder_editor_mut(), backups::MODES.get(*index))
                {
                    editor.draft.backup_mode = *mode;
                    cx.notify();
                }
            }));
        let location = self
            .settings
            .watched_backup_directory(folder, self.store.as_ref())
            .filter(|_| mode == BackupMode::Folder);
        section
            .child(group)
            .when_some(location, |el, path| {
                el.child(muted(path.display().to_string().into()))
            })
            .when(mode == BackupMode::Folder, |el| {
                el.child(
                    h_flex().child(
                        Button::new("folder-backup-location")
                            .small()
                            .outline()
                            .icon(IconName::FolderOpen)
                            .label(self.t("backup-default"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.pick_folder_destination(
                                    "backup-folder",
                                    |folder, path| folder.backup_folder = Some(path),
                                    cx,
                                );
                            })),
                    ),
                )
            })
            .child(match mode {
                BackupMode::Folder => muted(self.t("watch-replace-hint")),
                BackupMode::Trash => muted(self.t("backup-trash-hint")),
                BackupMode::None => {
                    muted(self.t("watch-replace-no-backup")).text_color(theme.danger)
                }
            })
            .when(
                mode == BackupMode::None
                    && [ImageFormat::Svg, ImageFormat::Ico, ImageFormat::Icns]
                        .into_iter()
                        .any(|format| {
                            folder.formats.enabled(format) && self.settings.formats.enabled(format)
                        }),
                |el| el.child(muted(self.t("watch-source-no-backup")).text_color(theme.danger)),
            )
    }

    pub(super) fn render_folder_editor(
        &self,
        editor: &FolderEditor,
        cx: &Context<Self>,
    ) -> gpui_kit::Div {
        let theme = cx.theme();
        let folder = &editor.draft;
        let heading = |key| {
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child(self.t(key))
        };
        let muted = |text: SharedString| {
            div()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(text)
        };
        let replacing = folder.replace_originals;
        let profiles = self
            .settings
            .profile_choices()
            .into_iter()
            .map(|(choice, _)| {
                let name = convert::profile_label(&self.l10n, &choice);
                (choice, name.into(), true)
            })
            .collect();
        let sizes = self
            .resize_options("resize-none")
            .into_iter()
            .map(|(name, choice)| (choice, name, true))
            .collect();
        let profile = self.profile_picker(
            "label-profile",
            folder.profile.clone(),
            profiles,
            |this, choice, cx| {
                if let Some(editor) = this.folder_editor_mut() {
                    editor.draft.profile = choice;
                    cx.notify();
                }
            },
            cx,
        );
        let resize = self.choice_picker(
            "label-resize",
            folder.resize.clone(),
            sizes,
            |this, choice, cx| {
                if let Some(editor) = this.folder_editor_mut() {
                    editor.draft.resize = choice;
                    cx.notify();
                }
            },
            cx,
        );
        let copies = v_flex()
            .flex_1()
            .min_w(rems(20.))
            .gap_4()
            .child(self.folder_output(folder, cx))
            .child(
                v_flex()
                    .gap_2()
                    .child(heading("label-profile"))
                    .child(profile),
            )
            // Resizing, the size limit and names apply to copies only.
            .when(!replacing, |el| {
                el.child(
                    v_flex()
                        .gap_2()
                        .child(heading("label-resize"))
                        .child(resize),
                )
                .child(self.render_copy_limit(CopiesOf::Folder, cx))
                .child(self.render_name_pattern(CopiesOf::Folder, "jpg", cx))
            });
        let switches = v_flex()
            .flex_1()
            .min_w(rems(20.))
            .gap_3()
            .child(self.folder_formats(folder, cx))
            .child(div().h(px(1.)).bg(theme.border))
            .child(switch_row(
                self.t("watch-recursive"),
                Switch::new("watch-recursive")
                    .checked(folder.recursive)
                    .on_change(self.folder_change(|f, on| f.recursive = on, cx)),
            ))
            .child(switch_row(
                self.t("watch-initial"),
                Switch::new("watch-initial")
                    .checked(folder.initial_scan)
                    .on_change(self.folder_change(|f, on| f.initial_scan = on, cx)),
            ))
            .child(div().h(px(1.)).bg(theme.border))
            .children(self.folder_switches(folder, cx));
        v_flex()
            .gap_4()
            .p_6()
            .flex_shrink_0()
            .rounded_xl()
            .border_1()
            .border_color(theme.border)
            .bg(theme.group_box)
            .child(
                v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.t(if editor.new {
                                "watch-editor-new"
                            } else {
                                "watch-editor"
                            })),
                    )
                    .child(
                        div()
                            .text_sm()
                            .child(SharedString::from(folder.path.display().to_string())),
                    )
                    .child(muted(self.t("watch-editor-help"))),
            )
            .when_some(editor.error, |panel, key| {
                panel.child(div().text_sm().text_color(theme.danger).child(self.t(key)))
            })
            .child(
                h_flex()
                    .items_start()
                    .flex_wrap()
                    .gap_8()
                    .child(copies)
                    .child(switches),
            )
            .child(
                h_flex()
                    .gap_2()
                    .pt_4()
                    .justify_end()
                    .border_t_1()
                    .border_color(theme.border)
                    .child(
                        Button::new("cancel-folder")
                            .label(self.t("action-cancel"))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.close_editor(window, cx)),
                            ),
                    )
                    .child(
                        Button::new("save-folder")
                            .primary()
                            .label(self.t(if editor.new {
                                "action-add-folder"
                            } else {
                                "watch-save"
                            }))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.save_folder(window, cx)),
                            ),
                    ),
            )
    }
}
