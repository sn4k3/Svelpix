//! Settings for the local shell and for generated MCP client configuration.
use super::*;
use gpui_kit::ClipboardItem;

#[derive(Default)]
pub(super) struct Integrations {
    read_folder: Option<PathBuf>,
    write_folder: Option<PathBuf>,
    read_all: bool,
    replace: bool,
    #[cfg(windows)]
    path: Option<bool>,
    #[cfg(windows)]
    path_busy: bool,
    #[cfg(windows)]
    cli_missing: bool,
    /// Write only the program's file name, found through PATH.
    #[cfg(windows)]
    command_name: bool,
}

#[derive(Clone, Copy)]
enum Grant {
    Read,
    Write,
}

impl Integrations {
    /// Whether the user's PATH finds the command line program.
    #[cfg(windows)]
    fn on_path(&self) -> bool {
        self.path == Some(true) && !self.cli_missing
    }

    /// The program an MCP client starts.
    fn command(&self, executable: &Path) -> String {
        #[cfg(windows)]
        if self.command_name
            && self.on_path()
            && let Some(name) = executable.file_name()
        {
            return name.display().to_string();
        }
        executable.display().to_string()
    }

    fn folder(&mut self, grant: Grant) -> &mut Option<PathBuf> {
        match grant {
            Grant::Read => &mut self.read_folder,
            Grant::Write => &mut self.write_folder,
        }
    }

    fn config(&self, slug: &str, executable: &str) -> String {
        let mut args = vec!["mcp".to_owned(), "serve".into(), "--stdio".into()];
        let folder = |path: Option<&Path>| {
            path.map_or_else(|| "<folder>".to_owned(), |path| path.display().to_string())
        };
        if self.read_all {
            args.push("--allow-read-all".into());
        } else {
            args.extend(["--allow-read".into(), folder(self.read_folder.as_deref())]);
        }
        if !self.replace || self.write_folder.is_some() {
            args.extend(["--allow-write".into(), folder(self.write_folder.as_deref())]);
        }
        if self.replace {
            args.push("--allow-replace".into());
        }
        let config = serde_json::json!({
            "mcpServers": {
                slug: {"command": executable, "args": args}
            }
        });
        serde_json::to_string_pretty(&config).unwrap_or_default()
    }
}

fn cli_executable() -> std::io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let name = format!("{}{}", identity().slug, std::env::consts::EXE_SUFFIX);
    Ok(exe.with_file_name(name))
}

impl SvelpixApp {
    pub(super) fn open_integrations(&mut self, _cx: &mut Context<Self>) {
        #[cfg(windows)]
        self.refresh_cli_path(None, _cx);
    }

    #[cfg(windows)]
    fn cli_path_default() -> bool {
        use std::sync::OnceLock;
        use svelpix_update::InstallKind;

        // The MSI's main feature adds the CLI directory to the user PATH.
        static DEFAULT: OnceLock<bool> = OnceLock::new();
        *DEFAULT.get_or_init(|| InstallKind::detect(&identity().slug) == InstallKind::WindowsMsi)
    }

    #[cfg(windows)]
    pub(super) fn cli_path_needs_reset(&self) -> bool {
        !self.integrations.path_busy
            && !self.integrations.cli_missing
            && self
                .integrations
                .path
                .is_some_and(|enabled| enabled != Self::cli_path_default())
    }

    #[cfg(windows)]
    pub(super) fn restore_cli_path(&mut self, cx: &mut Context<Self>) {
        if self.cli_path_needs_reset() {
            self.refresh_cli_path(Some(Self::cli_path_default()), cx);
        }
    }

    #[cfg(windows)]
    pub(super) fn integrations_path_busy(&self) -> bool {
        self.integrations.path_busy
    }

    #[cfg(windows)]
    fn refresh_cli_path(&mut self, enabled: Option<bool>, cx: &mut Context<Self>) {
        use svelpix_shell::registration::{set_user_path, user_path_contains};

        if self.integrations.path_busy {
            return;
        }
        self.integrations.path_busy = true;
        cx.notify();
        let task = cx.background_executor().spawn(async move {
            let exe = cli_executable()?;
            let folder = exe
                .parent()
                .ok_or_else(|| std::io::Error::other("no executable folder"))?;
            let cli_missing = !exe.is_file();
            let change = enabled
                .filter(|_| !cli_missing)
                .map(|enabled| set_user_path(folder, enabled));
            Ok::<_, std::io::Error>((cli_missing, change.transpose(), user_path_contains(folder)))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.integrations.path_busy = false;
                let failure = match result {
                    Ok((missing, change, actual)) => {
                        this.integrations.cli_missing = missing;
                        if let Ok(actual) = actual.as_ref() {
                            this.integrations.path = Some(*actual);
                        }
                        change.err().or_else(|| actual.err())
                    }
                    Err(error) => Some(error),
                };
                if let Some(error) = failure {
                    log::warn!("user PATH: {error}");
                    this.notice = Some(this.t("notice-cli-path-failed"));
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn mcp_pick_folder(&mut self, grant: Grant, cx: &mut Context<Self>) {
        let dialog = rfd::AsyncFileDialog::new().pick_folder();
        cx.spawn(async move |view, cx| {
            if let Some(folder) = dialog.await {
                let _ = view.update(cx, |this, cx| {
                    *this.integrations.folder(grant) = Some(folder.path().to_path_buf());
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn mcp_folder_row(&self, grant: Grant, cx: &Context<Self>) -> impl IntoElement {
        let (key, folder, disabled) = match grant {
            Grant::Read => (
                "settings-mcp-read-folder",
                &self.integrations.read_folder,
                self.integrations.read_all,
            ),
            Grant::Write => (
                "settings-mcp-write-folder",
                &self.integrations.write_folder,
                false,
            ),
        };
        let label = self.t(key);
        v_flex()
            .gap_1()
            .child(div().text_sm().child(label.clone()))
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .child(
                        Button::new((key, 0usize))
                            .small()
                            .icon(IconName::FolderOpen)
                            .label(self.t("settings-mcp-choose-folder"))
                            .accessibility_label(label.clone())
                            .disabled(disabled)
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.mcp_pick_folder(grant, cx)),
                            ),
                    )
                    .when_some(folder.as_ref(), |row, folder| {
                        row.child(
                            Button::new((key, 1usize))
                                .small()
                                .label(self.t("settings-mcp-clear-folder"))
                                .accessibility_label(self.t_args(
                                    "settings-mcp-clear-folder-label",
                                    &[("label", Arg::from(label.to_string()))],
                                ))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    *this.integrations.folder(grant) = None;
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .max_w_full()
                                .text_sm()
                                .child(folder.display().to_string()),
                        )
                    }),
            )
    }

    pub(super) fn render_integrations(&self, compact: bool, cx: &Context<Self>) -> gpui_kit::Div {
        let theme = cx.theme();
        let note = |text| {
            div()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(text)
        };
        let heading = |icon: Icon, label| {
            h_flex()
                .gap_2()
                .font_weight(FontWeight::SEMIBOLD)
                .child(icon.small().text_color(theme.primary))
                .child(label)
        };
        let section = self.section(
            self.t("settings-section-integrations"),
            Icon::new(IconName::SquareTerminal),
            compact,
            cx,
        );
        #[cfg(windows)]
        let section = section
            .child(
                v_flex()
                    .gap_2()
                    .child(heading(
                        Icon::new(IconName::Folder),
                        self.t("settings-section-explorer"),
                    ))
                    .child(
                        self.info_switch_row(
                            "settings-explorer-menu",
                            Switch::new("explorer-menu")
                                .checked(crate::explorer_menu::wanted(&self.settings))
                                .on_change(cx.listener(|this, checked: &bool, _, cx| {
                                    this.settings.explorer_menu = Some(*checked);
                                    this.save();
                                    cx.notify();
                                })),
                        ),
                    ),
            )
            .child(
                v_flex()
                    .gap_2()
                    .child(heading(
                        Icon::new(IconName::SquareTerminal),
                        self.t("settings-cli-title"),
                    ))
                    .child(
                        self.info_switch_row(
                            "settings-cli-path",
                            Switch::new("cli-path")
                                .checked(self.integrations.path.unwrap_or(false))
                                .disabled(
                                    self.integrations.path_busy
                                        || self.integrations.cli_missing
                                        || self.integrations.path.is_none(),
                                )
                                .on_change(cx.listener(|this, checked: &bool, _, cx| {
                                    this.refresh_cli_path(Some(*checked), cx);
                                })),
                        ),
                    )
                    .when(self.integrations.cli_missing, |section| {
                        section.child(note(self.t("settings-cli-missing")))
                    }),
            );
        let slug = &identity().slug;
        let exe =
            cli_executable().map_or_else(|_| slug.clone(), |path| self.integrations.command(&path));
        let config = self.integrations.config(slug, &exe);
        let docs = svelpix_core::identity::links().repository_page("blob/main/docs/MCP.md");
        #[cfg(windows)]
        let command_name = Some(
            self.info_switch_row(
                "settings-mcp-command-name",
                Switch::new("mcp-command-name")
                    .checked(self.integrations.command_name && self.integrations.on_path())
                    .disabled(!self.integrations.on_path())
                    .on_change(cx.listener(|this, checked: &bool, _, cx| {
                        this.integrations.command_name = *checked;
                        cx.notify();
                    })),
            ),
        );
        #[cfg(not(windows))]
        let command_name = None::<gpui_kit::Div>;
        section.child(
            v_flex()
                .gap_2()
                .child(heading(
                    Icon::new(Symbol::Bot),
                    self.t("settings-mcp-title"),
                ))
                .when_some(docs, |section, url| {
                    section.child(
                        h_flex().child(
                            Button::new("mcp-docs")
                                .small()
                                .label(self.t("settings-mcp-docs"))
                                .on_click(move |_, _, cx| cx.open_url(&url)),
                        ),
                    )
                })
                .child(self.mcp_folder_row(Grant::Read, cx))
                .child(self.mcp_folder_row(Grant::Write, cx))
                .child(switch_row(
                    self.t("settings-mcp-read-all"),
                    Switch::new("mcp-read-all")
                        .checked(self.integrations.read_all)
                        .on_change(cx.listener(|this, checked: &bool, _, cx| {
                            this.integrations.read_all = *checked;
                            cx.notify();
                        })),
                ))
                .child(switch_row(
                    self.t("settings-mcp-replace"),
                    Switch::new("mcp-replace")
                        .checked(self.integrations.replace)
                        .on_change(cx.listener(|this, checked: &bool, _, cx| {
                            this.integrations.replace = *checked;
                            cx.notify();
                        })),
                ))
                .children(command_name)
                .child(note(self.t("settings-mcp-hint")))
                .when(self.integrations.replace, |section| {
                    section.child(div().text_sm().text_color(theme.warning).child(self.t(
                        if self.integrations.read_all {
                            "settings-mcp-warning-all"
                        } else {
                            "settings-mcp-warning"
                        },
                    )))
                })
                .child(
                    div()
                        .p_2()
                        .rounded_md()
                        .bg(theme.background)
                        .border_1()
                        .border_color(theme.border)
                        .font_family("monospace")
                        .text_xs()
                        .child(config.clone()),
                )
                .child(
                    h_flex().child(
                        Button::new("copy-mcp-config")
                            .small()
                            .icon(IconName::Copy)
                            .label(self.t("action-copy-config"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(config.clone()));
                                this.notice = Some(this.t("notice-config-copied"));
                                cx.notify();
                            })),
                    ),
                ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn the_command_name_needs_the_program_on_path() {
        let exe = Path::new(r"C:\Program Files\App\app.exe");
        let command = |command_name, path, cli_missing| {
            Integrations {
                command_name,
                path,
                cli_missing,
                ..Default::default()
            }
            .command(exe)
        };
        assert_eq!(command(true, Some(true), false), "app.exe");
        for full in [
            command(false, Some(true), false),
            command(true, Some(false), false),
            command(true, None, false),
            command(true, Some(true), true),
        ] {
            assert_eq!(Path::new(&full), exe);
        }
    }

    #[test]
    fn config_flags_preserve_windows_paths_and_omit_unused_grants() {
        let exe = r"C:\Program Files\App\app.exe";
        let read = r"D:\My Photos\Inbox";
        let write = r"D:\My Photos\Output";
        for read_all in [false, true] {
            for replace in [false, true] {
                for (has_read, has_write) in
                    [(false, false), (true, false), (false, true), (true, true)]
                {
                    // The other fields exist only on Windows.
                    #[cfg_attr(not(windows), allow(clippy::needless_update))]
                    let settings = Integrations {
                        read_all,
                        replace,
                        read_folder: has_read.then(|| read.into()),
                        write_folder: has_write.then(|| write.into()),
                        ..Default::default()
                    };
                    let config: serde_json::Value =
                        serde_json::from_str(&settings.config("app", exe))
                            .expect("configuration JSON");
                    let server = &config["mcpServers"]["app"];
                    assert_eq!(server["command"], exe);
                    let mut expected = vec!["mcp", "serve", "--stdio"];
                    if read_all {
                        expected.push("--allow-read-all");
                    } else {
                        expected.extend(["--allow-read", if has_read { read } else { "<folder>" }]);
                    }
                    if !replace || has_write {
                        expected
                            .extend(["--allow-write", if has_write { write } else { "<folder>" }]);
                    }
                    if replace {
                        expected.push("--allow-replace");
                    }
                    assert_eq!(server["args"], serde_json::json!(expected));
                }
            }
        }
    }
}
