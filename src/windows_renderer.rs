//! Keep the existing OpenGL path on working PCs. Some Windows VMs expose only
//! OpenGL 1.1, but can render using Direct3D 12 (including the OS software adapter).
use std::cell::Cell;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Backend {
    Glow,
    Dx12,
}

fn launch(
    mut start: impl FnMut(Backend, &Cell<bool>) -> eframe::Result,
    show_error: impl FnOnce(),
) -> eframe::Result {
    let app_created = Cell::new(false);
    let first = start(Backend::Glow, &app_created);
    // Never recreate a running app, replay nxm:// handling, or retry unrelated
    // startup errors. The renderer is initialized before eframe's app creator.
    if app_created.get()
        || !matches!(
            first,
            Err(eframe::Error::Glutin(_)
                | eframe::Error::NoGlutinConfigs(..)
                | eframe::Error::OpenGL(_))
        )
    {
        return first;
    }

    let second = start(Backend::Dx12, &app_created);
    if second.is_err() && !app_created.get() {
        show_error();
    }
    second
}

#[cfg(windows)]
pub(super) fn run(options: eframe::NativeOptions) -> eframe::Result {
    launch(
        |backend, created| {
            let mut options = options.clone();
            // With both features enabled eframe defaults to Wgpu, not Glow.
            options.renderer = match backend {
                Backend::Glow => eframe::Renderer::Glow,
                Backend::Dx12 => {
                    let setup = eframe::egui_wgpu::WgpuSetupCreateNew {
                        instance_descriptor: wgpu::InstanceDescriptor {
                            backends: wgpu::Backends::DX12,
                            ..Default::default()
                        },
                        ..Default::default()
                    };
                    options.wgpu_options.wgpu_setup = setup.into();
                    eframe::Renderer::Wgpu
                }
            };
            eframe::run_native(
                "JunimoBOX",
                options,
                Box::new(|cc| {
                    created.set(true);
                    if let Some(state) = &cc.wgpu_render_state {
                        eprintln!(
                            "Windows graphics fallback: {:?}",
                            state.adapter.get_info().device_type
                        );
                    }
                    Ok(Box::new(crate::app::JunimoApp::new(cc)))
                }),
            )
        },
        show_graphics_error,
    )
}

#[cfg(windows)]
fn show_graphics_error() {
    // The regular UI and its locale haven't initialized. Read only the saved
    // language; loading AppConfig here could create or migrate profile data.
    use crate::i18n;
    #[derive(serde::Deserialize)]
    struct Language {
        ui_lang: String,
    }
    let locale = std::fs::read(crate::config::AppConfig::data_root_dir().join("config.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Language>(&bytes).ok())
        .map(|cfg| i18n::AppLang::from_code(&cfg.ui_lang))
        .unwrap_or_else(i18n::detect_system_lang);
    i18n::set_active_lang(locale);
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title(format!("JunimoBOX · {}", i18n::localize_str("出现问题")))
        .set_description(i18n::tr(
            "无法显示窗口。请更新显卡驱动；如果使用虚拟机，请检查显示设置。",
            "無法顯示視窗。請更新顯示卡驅動程式；如果使用虛擬機器，請檢查顯示設定。",
            "Cannot display the window. Update the graphics driver or check your virtual machine’s display settings.",
        ))
        .show();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gl_failure() -> eframe::Result {
        Err(eframe::Error::OpenGL("unsupported".to_owned().into()))
    }

    #[test]
    fn healthy_glow_and_unrelated_errors_do_not_retry() {
        let mut calls = 0;
        for healthy in [true, false] {
            let result = launch(
                |backend, _| {
                    calls += 1;
                    assert_eq!(backend, Backend::Glow);
                    if healthy {
                        Ok(())
                    } else {
                        Err(eframe::Error::AppCreation("startup".into()))
                    }
                },
                || panic!("unexpected graphics warning"),
            );
            assert_eq!(result.is_ok(), healthy);
        }
        assert_eq!(calls, 2);
    }

    #[test]
    fn retries_only_before_app_creation() {
        for created in [false, true] {
            let mut attempts = vec![];
            let result = launch(
                |backend, flag| {
                    attempts.push(backend);
                    if backend == Backend::Glow {
                        flag.set(created);
                        return gl_failure();
                    }
                    flag.set(true);
                    Ok(())
                },
                || panic!("unexpected graphics warning"),
            );
            assert_eq!(result.is_ok(), !created);
            assert_eq!(attempts.len(), if created { 1 } else { 2 });
        }
    }

    #[test]
    fn second_failure_returns_error_and_warns_only_before_creation() {
        for created in [false, true] {
            let mut attempts = vec![];
            let mut warned = false;
            let result = launch(
                |backend, flag| {
                    attempts.push(backend);
                    flag.set(created && backend == Backend::Dx12);
                    gl_failure()
                },
                || warned = true,
            );
            assert!(result.is_err());
            assert_eq!(attempts, [Backend::Glow, Backend::Dx12]);
            assert_eq!(warned, !created);
        }
    }
}
