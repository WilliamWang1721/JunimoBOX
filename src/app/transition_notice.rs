//! One release only. This opt-in is baked into the binary, never read from the
//! user's environment, preferences or selected update channel.
use super::JunimoApp;
use crate::theme::{classic_modal_with_action, ClassicModalSpec, INK_PRIMARY};
use crate::{i18n, pixel_icons::PixelIcon};

const TAG: &str = "v4.3.5-nightly.20261218";
const VERSION: &str = "4.3.5-nightly.20261218";

fn notice_for_build(build_tag: Option<&str>, package: &str, acknowledged: &str) -> bool {
    build_tag == Some(TAG) && package == VERSION && acknowledged != VERSION
}

impl JunimoApp {
    pub(super) fn transition_notice_due(&self, previous_frame_rendered: bool) -> bool {
        notice_for_build(
            option_env!("JUNIMO_TRANSITION_NIGHTLY"),
            env!("CARGO_PKG_VERSION"),
            &self.config.acknowledged_companion_notice_version,
        ) && previous_frame_rendered
            && !self.exit_gate.closing
            && !self.coop_auto.writing()
            && !self.command_palette.open
            && !self.has_other_blocking_dialog()
    }

    pub(super) fn render_transition_notice(&mut self, ctx: &egui::Context) {
        let title = i18n::localize_str("伴生模组更新说明");
        let dismissed = classic_modal_with_action(
            ctx,
            egui::Id::new(("companion_transition_notice", VERSION)),
            ClassicModalSpec {
                title: &title,
                subtitle: None,
                icon: PixelIcon::Junimo,
                width: 464.0,
                body_height: 120.0,
            },
            Some("OK"),
            |ui| {
                let body = i18n::localize_str("此 Nightly 沿用上一版伴生模组。新版伴生模组请等待下一次更新。");
                ui.add(egui::Label::new(egui::RichText::new(body.as_ref()).size(14.0).color(INK_PRIMARY)).wrap());
            },
        );
        if dismissed {
            self.transition_notice_open = false;
            self.config.acknowledged_companion_notice_version = VERSION.into();
            if !cfg!(test) {
                self.config.save();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_opted_in_nightly_prompts_once() {
        assert!(notice_for_build(Some(TAG), VERSION, ""));
        assert!(!notice_for_build(Some(TAG), VERSION, VERSION));
        for version in ["4.3.5", "4.3.5-preview.1", "4.3.5-nightly.20261219"] {
            assert!(!notice_for_build(Some(TAG), version, ""));
        }
        for tag in [None, Some(""), Some("1"), Some("v4.3.5-nightly.20261219")] {
            assert!(!notice_for_build(tag, VERSION, ""));
        }
    }
}
