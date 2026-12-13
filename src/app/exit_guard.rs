//! The single gate for ending the manager process while it owns a game.
use super::*;
use crate::theme::{classic_modal, ClassicModalSpec};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum ExitIntent {
    Quit,
    ChangeLanguage(AppLang),
    InstallUpdate,
    InstallLocalUpdate(PathBuf),
}

#[derive(Default)]
pub(super) struct ExitGate {
    pub(super) pending: Option<ExitIntent>,
    pub(super) closing: bool,
}

impl ExitGate {
    fn request(&mut self, intent: ExitIntent, owns_game: bool) -> Option<ExitIntent> {
        if self.closing || self.pending.is_some() {
            return None;
        }
        if owns_game {
            self.pending = Some(intent);
            None
        } else {
            Some(intent)
        }
    }

    fn resolve(&mut self, confirmed: bool) -> Option<ExitIntent> {
        let intent = self.pending.take();
        if confirmed { intent } else { None }
    }
}

impl JunimoApp {
    fn has_managed_game(&self) -> bool {
        self.smapi_proc.is_some() || self.smapi_proc_second.is_some()
            || self.pending_second_launch_at.is_some()
    }

    pub(super) fn sync_native_game_exit_guard(&self) {
        crate::macos_menu::set_managed_game_running(self.has_managed_game());
    }

    pub(super) fn poll_exit_requests(&mut self, ctx: &egui::Context) {
        let window_close = ctx.input(|input| input.viewport().close_requested());
        let native_quit = crate::macos_menu::take_native_quit();
        #[cfg(target_os = "macos")]
        let native_quit = native_quit || ctx.input_mut(|input| {
            input.consume_key(egui::Modifiers::COMMAND, Key::Q)
        });
        if self.exit_gate.closing {
            return;
        }

        // The root window event is already an exit request on all platforms.
        // A Cocoa Quit/⌘Q is a different event and arrives from the native hook.
        if window_close && (self.has_managed_game() || self.exit_gate.pending.is_some()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        } else if window_close {
            self.exit_gate.closing = true;
            return;
        }
        if window_close || native_quit {
            if native_quit && self.has_managed_game() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
            self.request_guarded_exit(ctx, ExitIntent::Quit);
        }
    }

    pub(super) fn request_guarded_exit(&mut self, ctx: &egui::Context, intent: ExitIntent) {
        let owns_game = self.has_managed_game();
        if let Some(intent) = self.exit_gate.request(intent, owns_game) {
            self.perform_guarded_exit(ctx, intent);
        } else if self.exit_gate.pending.is_some() {
            ctx.request_repaint();
        }
    }

    pub(super) fn apply_ui_language(&mut self, lang: AppLang) {
        i18n::set_active_lang(lang);
        self.translator.set_target_lang(lang);
        self.config.ui_lang = lang.code().to_owned();
        self.wiki.lang = if lang.is_chinese() { WikiLang::Zh } else { WikiLang::En };
        self.config.wiki_lang = self.wiki.lang.code().to_owned();
        self.config.save();
        self.show_lang_modal = false;
    }

    fn perform_guarded_exit(&mut self, ctx: &egui::Context, intent: ExitIntent) {
        // The pending update may have been invalidated by a newer check or a
        // settings change. Validate the exact approved asset again before
        // touching the game, app files or saved settings.
        if intent == ExitIntent::InstallUpdate
            && !self.ready_update_for_install.as_ref().is_some_and(|(path, release)| {
                path.is_file()
                    && self.self_update_available.as_ref() == Some(release)
                    && release.is_eligible_for(self.config.update_channel)
            })
        {
            self.ready_update_for_install = None;
            self.set_status(i18n::localize_str("更新中断，请重试。"), true);
            return;
        }

        if let ExitIntent::InstallLocalUpdate(path) = &intent {
            let mac_bundle = cfg!(target_os = "macos")
                && path.extension().and_then(|ext| ext.to_str()) == Some("app")
                && path.is_dir();
            if !path.is_file() && !mac_bundle {
                self.set_status(i18n::localize_str("更新中断，请重试。"), true);
                return;
            }
        }

        // This path is reachable only if there was no managed game, or the
        // user explicitly approved interruption for this exact intent.
        if self.has_managed_game() {
            self.stop_embedded_smapi();
        }

        let ready = match intent {
            ExitIntent::Quit => true,
            ExitIntent::ChangeLanguage(lang) => {
                self.apply_ui_language(lang);
                match spawn_replacement() {
                    Ok(()) => true,
                    Err(err) => {
                        self.set_status(format!("{}: {err}", i18n::localize_str("无法自动重启 JunimoBOX，请手动重启")), true);
                        false
                    }
                }
            }
            ExitIntent::InstallLocalUpdate(path) => {
                self.config.save();
                match crate::self_update::apply_overwrite_update(&path) {
                    Ok(()) => true,
                    Err(err) => {
                        self.show_important_notice("覆盖更新失败", err, true);
                        false
                    }
                }
            }
            ExitIntent::InstallUpdate => {
                let Some((path, release)) = self.ready_update_for_install.take() else { return };
                self.config.save();
                match crate::self_update::apply_overwrite_update(&path) {
                    Ok(()) => true,
                    Err(err) => {
                        self.ready_update_for_install = Some((path, release));
                        self.show_important_notice("自动替换更新失败", err, true);
                        false
                    }
                }
            }
        };
        if ready {
            self.exit_gate.closing = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    pub(super) fn render_exit_confirmation(&mut self, ctx: &egui::Context) {
        let Some(intent) = self.exit_gate.pending.as_ref() else { return };
        let title = i18n::localize_str("星露谷正在运行");
        let description = match intent {
            ExitIntent::Quit => i18n::localize_str("退出 JunimoBOX 会关闭游戏。未保存的进度可能丢失。"),
            ExitIntent::ChangeLanguage(_) => i18n::localize_str("切换语言需要重启 JunimoBOX，会关闭游戏。未保存的进度可能丢失。"),
            ExitIntent::InstallUpdate | ExitIntent::InstallLocalUpdate(_) => i18n::localize_str("安装更新会重启 JunimoBOX 并关闭游戏。未保存的进度可能丢失。"),
        };
        let mut proceed = false;
        let mut cancel = false;
        let dismissed = classic_modal(
            ctx,
            egui::Id::new("managed_game_exit_confirmation"),
            ClassicModalSpec {
                title: &title, subtitle: None, icon: PixelIcon::Alert,
                width: 468.0, body_height: 200.0,
            },
            |ui| {
                ui.label(RichText::new(description.as_ref()).size(13.5).color(INK_PRIMARY));
                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    cancel = pixel_button(ui, "返回游戏", PixelBtnStyle::Green).clicked();
                    proceed = match intent {
                        ExitIntent::Quit => pixel_button(ui, "仍要退出", PixelBtnStyle::Red),
                        ExitIntent::ChangeLanguage(_) => pixel_button(ui, "切换语言并重启", PixelBtnStyle::Red),
                        ExitIntent::InstallUpdate | ExitIntent::InstallLocalUpdate(_) => pixel_button(ui, "安装更新并重启", PixelBtnStyle::Red),
                    }.clicked();
                });
            },
        );
        if proceed || cancel || dismissed {
            if let Some(intent) = self.exit_gate.resolve(proceed && !cancel && !dismissed) {
                self.perform_guarded_exit(ctx, intent);
            }
        }
    }
}

fn spawn_replacement() -> std::io::Result<()> {
    let exe = std::env::current_exe()?;
    #[cfg(target_os = "macos")]
    if let Some(bundle) = exe.ancestors()
        .find(|p| p.extension().and_then(|ext| ext.to_str()) == Some("app"))
    {
        let status = Command::new("/usr/bin/open").arg("-n").arg(bundle).status()?;
        return if status.success() { Ok(()) } else { Err(std::io::Error::other(status.to_string())) };
    }
    #[cfg(target_os = "linux")]
    if let Some(image) = std::env::var_os("APPIMAGE").filter(|p| !p.is_empty()) {
        // Relaunch the package, not the executable in its temporary mount.
        let image = PathBuf::from(image);
        if image.is_absolute() {
            return Command::new(image).spawn().map(|_| ());
        }
    }
    Command::new(exe).spawn().map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_explicit_confirmation_releases_the_original_intent() {
        for intent in [ExitIntent::Quit, ExitIntent::ChangeLanguage(AppLang::Fr),
            ExitIntent::InstallUpdate, ExitIntent::InstallLocalUpdate(PathBuf::from("update.pkg"))] {
            let mut gate = ExitGate::default();
            assert_eq!(gate.request(intent.clone(), true), None);
            assert_eq!(gate.pending, Some(intent.clone()));
            assert_eq!(gate.request(ExitIntent::Quit, false), None, "another exit replaced the warning");
            assert_eq!(gate.resolve(false), None);
            assert_eq!(gate.pending, None);

            assert_eq!(gate.request(intent.clone(), true), None);
            assert_eq!(gate.resolve(true), Some(intent.clone()));
            assert_eq!(gate.resolve(true), None, "confirmation was reusable");
            assert_eq!(gate.request(intent.clone(), false), Some(intent.clone()));
            gate.closing = true;
            assert_eq!(gate.request(intent, false), None);
        }
    }

    #[cfg(unix)]
    #[test]
    fn window_close_language_and_ready_update_leave_managed_process_running_on_cancel() {
        use std::os::unix::fs::PermissionsExt;
        struct Fixture(PathBuf);
        impl Drop for Fixture {
            fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
        }
        let suffix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let root = Fixture(std::env::temp_dir().join(format!("junimo-exit-test-{}-{suffix}", std::process::id())));
        fs::create_dir(&root.0).unwrap();
        let script = root.0.join("StardewModdingAPI");
        fs::write(&script, "#!/bin/sh\nwhile IFS= read -r line; do echo \"$line\"; done\n").unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
        let ctx = egui::Context::default();
        let mut app = JunimoApp::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
        app.smapi_proc = Some(SmapiProcess::spawn(&root.0, None).unwrap());
        struct StopOnDrop<'a>(&'a mut JunimoApp);
        impl Drop for StopOnDrop<'_> {
            fn drop(&mut self) { self.0.stop_embedded_smapi(); }
        }
        let owned = StopOnDrop(&mut app);
        let app = &mut *owned.0;
        let original_language = app.config.ui_lang.clone();

        let mut close = egui::RawInput::default();
        close.viewports.get_mut(&egui::ViewportId::ROOT).unwrap().events.push(egui::ViewportEvent::Close);
        let output = ctx.run(close, |ctx| {
            app.poll_exit_requests(ctx);
            app.render_exit_confirmation(ctx);
        });
        let commands = &output.viewport_output[&egui::ViewportId::ROOT].commands;
        assert!(commands.contains(&egui::ViewportCommand::CancelClose));
        assert!(!commands.contains(&egui::ViewportCommand::Close));
        assert_eq!(app.exit_gate.pending, Some(ExitIntent::Quit));

        let dismiss = |ctx: &egui::Context, app: &mut JunimoApp| {
            let output = ctx.run(egui::RawInput {
                events: vec![egui::Event::Key {
                    key: Key::Escape, physical_key: None, pressed: true,
                    repeat: false, modifiers: egui::Modifiers::NONE,
                }],
                ..Default::default()
            }, |ctx| app.render_exit_confirmation(ctx));
            assert!(!output.viewport_output[&egui::ViewportId::ROOT].commands.contains(&egui::ViewportCommand::Close));
            assert!(app.exit_gate.pending.is_none());
            assert!(app.smapi_proc.as_mut().unwrap().try_poll_exit().is_none());
        };
        dismiss(&ctx, app);

        let _ = ctx.run(Default::default(), |ctx| {
            app.request_guarded_exit(ctx, ExitIntent::ChangeLanguage(AppLang::Fr));
            app.render_exit_confirmation(ctx);
        });
        dismiss(&ctx, app);
        assert_eq!(app.config.ui_lang, original_language);

        let path = root.0.join("downloaded.tar.gz");
        fs::write(&path, b"not an installation package").unwrap();
        let release = ReleaseInfo {
            requested_channel: UpdateChannel::Stable, channel: UpdateChannel::Stable,
            version: "99.0.0".into(), body: String::new(), html_url: String::new(),
            prerelease: false, asset_name: "downloaded.tar.gz".into(), asset_url: String::new(),
            asset_size: 0, asset_sha256: None,
        };
        app.config.update_channel = UpdateChannel::Stable;
        app.self_update_available = Some(release.clone());
        app.ready_update_for_install = Some((path.clone(), release));
        let _ = ctx.run(Default::default(), |ctx| {
            app.request_guarded_exit(ctx, ExitIntent::InstallUpdate);
            app.render_exit_confirmation(ctx);
        });
        dismiss(&ctx, app);
        assert_eq!(app.ready_update_for_install.as_ref().map(|r| &r.0), Some(&path));

        let _ = ctx.run(Default::default(), |ctx| {
            app.request_guarded_exit(ctx, ExitIntent::InstallLocalUpdate(path.clone()));
            app.render_exit_confirmation(ctx);
        });
        dismiss(&ctx, app);
        assert!(path.is_file());

        // A stale approval must not stop the child, even if explicitly accepted.
        let _ = ctx.run(Default::default(), |ctx| {
            app.request_guarded_exit(ctx, ExitIntent::InstallUpdate);
            app.config.update_channel = UpdateChannel::Nightly;
            let intent = app.exit_gate.resolve(true).unwrap();
            app.perform_guarded_exit(ctx, intent);
        });
        assert!(app.smapi_proc.as_mut().unwrap().try_poll_exit().is_none());
        assert!(app.ready_update_for_install.is_none());

        let output = ctx.run(Default::default(), |ctx| {
            app.request_guarded_exit(ctx, ExitIntent::Quit);
            let intent = app.exit_gate.resolve(true).unwrap();
            app.perform_guarded_exit(ctx, intent);
        });
        assert!(app.smapi_proc.is_none());
        assert!(app.exit_gate.closing);
        assert!(output.viewport_output[&egui::ViewportId::ROOT].commands.contains(&egui::ViewportCommand::Close));
    }
}
