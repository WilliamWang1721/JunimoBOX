//! A verdict belongs to one primary child, never the combined console or a file on disk.
use super::*;
use crate::bisect::{BisectSession, BisectStatus};
use crate::theme::{classic_modal, ClassicModalSpec};
use std::sync::mpsc::TryRecvError;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Profile {
    pub id: String,
    pub enabled: Vec<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Round {
    profile: String,
    number: usize,
    tested: Vec<String>,
    paused: Vec<String>,
    pub active: Vec<String>,
}

impl Round {
    pub fn new(s: &BisectSession, active: Vec<String>) -> Self {
        Self {
            profile: s.profile_id.clone(),
            number: s.round,
            tested: s.current_test_half.clone(),
            paused: s.current_disabled_half.clone(),
            active,
        }
    }
    pub fn matches(&self, s: &BisectSession) -> bool {
        s.status == BisectStatus::Testing
            && s.profile_id == self.profile
            && s.round == self.number
            && s.current_test_half == self.tested
            && s.current_disabled_half == self.paused
    }
    fn isolated(&self) -> bool {
        // Dependency expansion can bring the other half back into this test.
        !self.tested.is_empty()
            && !self.paused.is_empty()
            && self.tested.iter().all(|m| self.active.contains(m))
            && self.paused.iter().all(|m| !self.active.contains(m))
    }
}

#[derive(Debug)]
pub(super) enum Purpose {
    Normal(Profile),
    Trial(Round),
    Verify,
}

struct Run {
    pid: u32,
    purpose: Purpose,
    fatal: bool,
    quit: bool,
    exited: Option<Instant>,
}

#[derive(Default)]
pub(super) struct Monitor {
    run: Option<Run>,
    auto_failed: bool,
    pub feedback: Option<Round>,
    offer: Option<Profile>,
}

impl Monitor {
    pub fn begin(&mut self, pid: u32, purpose: Purpose) {
        *self = Self {
            run: Some(Run {
                pid,
                purpose,
                fatal: false,
                quit: false,
                exited: None,
            }),
            ..Default::default()
        };
    }
    pub fn is_test(&self) -> bool {
        matches!(
            self.run.as_ref().map(|r| &r.purpose),
            Some(Purpose::Trial(_) | Purpose::Verify)
        )
    }
    pub fn active_round(&self) -> Option<&Round> {
        match self.run.as_ref().map(|r| &r.purpose) {
            Some(Purpose::Trial(r)) => Some(r),
            _ => self.feedback.as_ref(),
        }
    }
    pub fn stopped(&mut self) {
        if let Some(Run {
            purpose: Purpose::Trial(round),
            ..
        }) = self.run.take()
        {
            self.feedback = Some(round);
        }
    }
    fn observe(&mut self, pid: u32, line: &str) {
        let Some(run) = self.run.as_mut().filter(|r| r.pid == pid) else {
            return;
        };
        let Some((source, msg)) = line
            .trim_start()
            .strip_prefix('[')
            .and_then(|s| s.split_once("] "))
        else {
            return;
        };
        // Only the runner's own explicit terminal diagnostics, never a Mod's
        // ERROR, a skipped dependency, a scene callback or a copied traceback.
        if !matches!(
            source.trim(),
            "SMAPI" | "game" | "ERROR SMAPI" | "ERROR game"
        ) {
            return;
        }
        run.quit |= msg.starts_with("Game has ended.")
            || msg.starts_with("Shutting down...")
            || msg.starts_with("Exiting game")
            || msg.starts_with("Game exited normally");
        run.fatal |= [
            "The game has crashed:",
            "The game crashed:",
            "The game failed to launch:",
            "SMAPI failed to initialize:",
            "SMAPI failed to start:",
            "An error occurred in the game's startup:",
        ]
        .iter()
        .any(|prefix| msg.starts_with(prefix));
    }

    // Child::try_wait can beat the two reader threads. Keep the handle for
    // a bounded drain without sleeping on the UI thread or waiting on a grandchild.
    pub fn poll(
        &mut self,
        child: &mut SmapiProcess,
        lines: &mut Vec<String>,
    ) -> Option<Option<i32>> {
        let pid = child.pid();
        let drained = loop {
            match child.rx.try_recv() {
                Ok(RunnerEvent::Line(line)) => {
                    self.observe(pid, &line);
                    lines.push(line);
                }
                Err(TryRecvError::Empty) => break false,
                Err(TryRecvError::Disconnected) => break true,
            }
        };
        let code = child.try_poll_exit()?;
        if self.finish(pid, code, drained, Instant::now()) {
            Some(code)
        } else {
            None
        }
    }

    fn finish(&mut self, pid: u32, code: Option<i32>, drained: bool, now: Instant) -> bool {
        let Some(run) = self.run.as_mut() else {
            return true;
        };
        if pid != run.pid {
            self.run = None;
            return true;
        }
        let since = *run.exited.get_or_insert(now);
        if !drained && now.duration_since(since) < Duration::from_millis(600) {
            return false;
        }
        let run = self.run.take().unwrap();
        let failed = drained
            && run.fatal
            && !run.quit
            && !matches!(code, None | Some(0 | 130 | 137 | 143 | -1073741510));
        match run.purpose {
            Purpose::Normal(p) if failed && p.enabled.len() >= 2 => self.offer = Some(p),
            Purpose::Trial(round) => {
                self.auto_failed = failed && round.isolated();
                self.feedback = Some(round);
            }
            _ => {}
        }
        true
    }

    pub fn take_failure(&mut self, session: Option<&BisectSession>) -> bool {
        if !std::mem::take(&mut self.auto_failed) {
            return false;
        }
        let result = self.feedback.take();
        matches!((result,session),(Some(r),Some(s)) if r.matches(s))
    }

    pub fn pending(&self) -> bool {
        self.offer.is_some()
    }
}

impl JunimoApp {
    pub(super) fn render_bisect_offer(&mut self, ctx: &egui::Context) {
        let Some(offer) = self.bisect_monitor.offer.take() else {
            return;
        };
        let profile = self.profiles.active();
        if self.bisect_session.is_some()
            || profile.id != offer.id
            || profile.enabled_mods != offer.enabled
            || self.smapi_proc.is_some()
            || self.smapi_proc_second.is_some()
            || self.pending_second_launch_at.is_some()
        {
            return;
        }
        // Offer temporarily removed so this dialog doesn't block itself.
        if self.is_fullscreen_or_modal_active() {
            self.bisect_monitor.offer = Some(offer);
            return;
        }
        let mut accept = false;
        let mut decline = false;
        let close = classic_modal(
            ctx,
            egui::Id::new("bisect_crash_offer"),
            ClassicModalSpec {
                title: &i18n::localize_str("游戏意外退出"),
                subtitle: Some(&profile.name),
                icon: PixelIcon::Alert,
                width: 440.0,
                body_height: 120.0,
            },
            |ui| {
                ui.label(i18n::localize_str("分组测试 Mod，不会更改原方案。").as_ref());
                ui.horizontal_wrapped(|ui| {
                    accept = pixel_button(ui, "开始二分排查", PixelBtnStyle::Green).clicked();
                    decline = pixel_button(ui, "暂不", PixelBtnStyle::Parchment).clicked();
                });
            },
        );
        if accept && !close {
            self.view = ActiveView::Mods;
            self.mods_sub_tab = 3;
            self.begin_bisect();
        } else if !close && !decline {
            self.bisect_monitor.offer = Some(offer);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const FATAL: &str = "[SMAPI] The game has crashed: fixture";
    fn session() -> BisectSession {
        serde_json::from_value(serde_json::json!({
            "profile_id":"test","profile_name":"Farm","original_enabled_mods":["A","B","C","D"],
            "auto_pin_dependencies":true,"pinned_mods":["D"],"suspects":["A","B","C"],
            "cleared_mods":[],"current_test_half":["A"],"current_disabled_half":["B","C"],
            "round":1,"initial_suspect_count":3,"status":"Testing"
        }))
        .unwrap()
    }
    fn trial(m: &mut Monitor, s: &BisectSession) {
        m.begin(
            31,
            Purpose::Trial(Round::new(s, s.active_mods_for_current_round(&[]))),
        );
    }

    #[cfg(unix)]
    #[test]
    fn reads_both_live_child_streams_before_terminal_decision() {
        let s = session();
        let mut m = Monitor::default();
        let mut child = SmapiProcess::spawn_bisect_fixture().unwrap();
        m.begin(
            child.pid(),
            Purpose::Trial(Round::new(&s, s.active_mods_for_current_round(&[]))),
        );
        let mut output = vec![];
        let deadline = Instant::now() + Duration::from_secs(4);
        loop {
            if let Some(code) = m.poll(&mut child, &mut output) {
                assert_eq!(code, Some(1));
                break;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(output.len(), 2);
        assert!(m.take_failure(Some(&s)));
        assert!(!m.take_failure(Some(&s)));
    }

    #[test]
    fn dismissing_offer_is_final_and_leaves_profile_untouched() {
        let ctx = egui::Context::default();
        let mut app = JunimoApp::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
        app.show_onboarding = false;
        app.tour = None;
        app.bisect_session = None;
        app.profiles.active_mut().enabled_mods = vec!["A".into(), "B".into()];
        let original = app.profiles.active().enabled_mods.clone();
        app.bisect_monitor.offer = Some(Profile {
            id: app.profiles.active().id.clone(),
            enabled: original.clone(),
        });
        app.show_lang_modal = true;
        let draw = |app: &mut JunimoApp, events| {
            ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| app.render_bisect_offer(ctx),
            )
        };
        let _ = draw(&mut app, vec![]);
        assert!(app.bisect_monitor.pending());
        app.show_lang_modal = false;
        let _ = draw(&mut app, vec![]);
        let _ = draw(&mut app, vec![]);
        let _ = draw(
            &mut app,
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        let _ = draw(&mut app, vec![]);
        assert!(!app.bisect_monitor.pending());
        assert!(app.smapi_proc.is_none() && app.bisect_session.is_none());
        assert_eq!(app.profiles.active().enabled_mods, original);
    }

    #[test]
    fn stale_or_ambiguous_evidence_never_advances() {
        let s = session();
        let mut m = Monitor::default();
        for (pid, line, exit) in [
            (32, FATAL, Some(1)),
            (31, FATAL, Some(0)),
            (31, FATAL, None),
            (31, FATAL, Some(130)),
            (31, "[Some Mod] The game has crashed: fixture", Some(1)),
            (31, "[SMAPI] Skipped mods", Some(1)),
            (31, "[ERROR SMAPI] This mod failed", Some(1)),
            (31, "[WARN game] failed to draw", Some(1)),
            (31, "", Some(1)),
        ] {
            trial(&mut m, &s);
            m.observe(pid, line);
            assert!(m.finish(31, exit, true, Instant::now()));
            assert!(!m.take_failure(Some(&s)));
            assert!(m.feedback.is_some());
        }
        trial(&mut m, &s);
        m.observe(31, FATAL);
        m.stopped();
        assert!(m.finish(31, Some(1), true, Instant::now()));
        assert!(!m.take_failure(Some(&s)));
        trial(&mut m, &s);
        m.observe(31, FATAL);
        m.observe(31, "[SMAPI] Game has ended.");
        m.finish(31, Some(1), true, Instant::now());
        assert!(!m.take_failure(Some(&s)));
    }

    #[test]
    fn only_finalized_same_round_failure_is_consumed_once() {
        let mut s = session();
        let mut m = Monitor::default();
        let now = Instant::now();
        trial(&mut m, &s);
        assert!(!m.finish(31, Some(1), false, now));
        m.observe(31, FATAL);
        assert!(m.finish(31, Some(1), true, now + Duration::from_millis(60)));
        assert!(m.take_failure(Some(&s)));
        assert!(!m.take_failure(Some(&s)));
        trial(&mut m, &s);
        m.observe(31, FATAL);
        m.finish(31, Some(1), true, now);
        s.round += 1;
        assert!(!m.take_failure(Some(&s)));
        trial(&mut m, &s);
        m.observe(31, FATAL);
        assert!(!m.finish(31, Some(1), false, now));
        assert!(m.finish(31, Some(1), false, now + Duration::from_secs(1)));
        assert!(!m.take_failure(Some(&s)));
        m.begin(
            31,
            Purpose::Trial(Round::new(&s, s.original_enabled_mods.clone())),
        );
        m.observe(31, FATAL);
        m.finish(31, Some(1), true, now);
        assert!(!m.take_failure(Some(&s)));
    }

    #[test]
    fn ordinary_crash_offers_once_and_verification_never_advances() {
        let mut m = Monitor::default();
        let s = session();
        m.begin(
            99,
            Purpose::Normal(Profile {
                id: s.profile_id.clone(),
                enabled: s.original_enabled_mods.clone(),
            }),
        );
        m.observe(99, "[SMAPI] SMAPI failed to initialize: fatal");
        m.finish(99, Some(1), true, Instant::now());
        assert!(m.offer.take().is_some());
        m.finish(99, Some(1), true, Instant::now());
        assert!(!m.pending());
        m.begin(100, Purpose::Verify);
        m.observe(100, FATAL);
        m.finish(100, Some(1), true, Instant::now());
        assert!(!m.pending() && !m.take_failure(Some(&s)) && m.feedback.is_none());
    }

    #[test]
    fn verdict_buttons_only_after_a_real_round_exits() {
        let old = i18n::active_lang();
        let s = session();
        for (lang, width) in [(i18n::AppLang::ZhHans, 320.0), (i18n::AppLang::En, 850.0)] {
            i18n::set_active_lang(lang);
            let ctx = egui::Context::default();
            let frame = |monitor: &Monitor| {
                let out = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            Vec2::new(width, 720.0),
                        )),
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            super::super::bisect_panel::render_bisect_wizard_panel(
                                ui,
                                Some(&s),
                                "Farm",
                                &s.original_enabled_mods,
                                &[],
                                &mut true,
                                monitor.is_test(),
                                true,
                                monitor,
                            );
                        });
                    },
                );
                out.shapes
                    .iter()
                    .filter_map(|shape| match &shape.shape {
                        egui::Shape::Text(t) => Some(t.galley.text().to_owned()),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            };
            let mut m = Monitor::default();
            let bad = i18n::localize_str("出现问题").into_owned();
            let launch = i18n::localize_str("启动本轮测试").into_owned();
            let initial = frame(&m);
            assert!(
                initial.contains(&launch) && !initial.contains(&bad),
                "{initial:?}"
            );
            trial(&mut m, &s);
            let running = frame(&m);
            assert!(!running.contains(&launch) && !running.contains(&bad));
            m.finish(31, Some(0), true, Instant::now());
            let feedback = frame(&m);
            assert!(
                feedback.contains(&bad)
                    && feedback.contains(&i18n::localize_str("正常").into_owned()),
                "{feedback:?}"
            );
        }
        i18n::set_active_lang(old);
    }
}
