use crate::{config, i18n, p2p::preflight::{self, DirectCheck}};
use std::{sync::{mpsc, Arc, atomic::{AtomicBool, Ordering}}, time::{Duration, Instant}};

const TTL: Duration = Duration::from_secs(60);

struct Job {
    result: mpsc::Receiver<DirectCheck>,
    cancel: Arc<AtomicBool>,
    deadline: Instant,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

#[derive(Default)]
pub(super) struct CoopPreflight {
    current: Option<(Instant, DirectCheck)>,
    job: Option<Job>,
    auto_online: bool,
    save_error: bool,
}

fn preference() -> Option<std::path::PathBuf> {
    config::AppConfig::app_support_dir().map(|p| p.join("coop-online-preflight"))
}

impl CoopPreflight {
    pub(super) fn startup() -> Self {
        let mut state = Self::default();
        if !cfg!(test) {
            state.auto_online = preference().and_then(|p| std::fs::read(p).ok()).as_deref() == Some(b"1");
            state.start(state.auto_online);
        }
        state
    }

    fn start(&mut self, online: bool) {
        if self.job.is_some() || cfg!(test) { return; }
        let (tx, result) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let token = cancel.clone();
        let deadline = Instant::now() + preflight::TIME_LIMIT;
        if std::thread::Builder::new().name("coop-check".to_string()).spawn(move || {
            let _ = tx.send(preflight::check(online, &token, deadline));
        }).is_ok() {
            self.job = Some(Job {result, cancel, deadline});
        } else {
            self.current = Some((Instant::now(), DirectCheck::Uncertain));
        }
    }

    pub(super) fn poll(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.job else { return };
        let now = Instant::now();
        // OS DNS resolution cannot be interrupted. Retain its slot until the
        // worker exits; never queue more workers or apply a late observation.
        if now >= job.deadline && !job.cancel.swap(true, Ordering::AcqRel) {
            self.current = Some((now, DirectCheck::Uncertain));
        }
        let value = match job.result.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Disconnected) => DirectCheck::Uncertain,
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(if now >= job.deadline { 1000 } else { 150 }));
                return;
            }
        };
        if !job.cancel.load(Ordering::Acquire) {
            self.current = Some((now, value));
        }
        self.job = None;
    }

    fn fresh(&self) -> Option<DirectCheck> {
        self.current.filter(|(t, _)| t.elapsed() < TTL).map(|(_, v)| v)
    }

    pub(super) fn blocked(&self) -> bool {
        self.fresh().is_some_and(DirectCheck::unavailable)
    }

    pub(super) fn explanation(&self) -> &'static str {
        match self.fresh() {
            Some(DirectCheck::BindFailed) => "本机无法使用 UDP。请重新检测，或试试 Tailscale。",
            Some(DirectCheck::NoRoute) => "本机没有可用的 IPv4 网络。请联网后重试。",
            Some(DirectCheck::VariableMapping) => "网络地址会变化，直连可能失败。可改用 Tailscale。",
            Some(DirectCheck::StableMapping) => "已检测到公网映射，能否直连还取决于好友的网络。",
            Some(DirectCheck::Uncertain) => "暂时无法判断，仍可尝试直连。",
            _ => "不在同一个网络时可先试，双方网络都需要允许直连。",
        }
    }

    pub(super) fn controls(&mut self, ui: &mut egui::Ui) {
        if self.fresh().is_none() { self.start(false); }
        if let Some((at, _)) = self.current {
            let remaining = TTL.saturating_sub(at.elapsed());
            if !remaining.is_zero() {
                ui.ctx().request_repaint_after(remaining);
            }
        }
        if self.job.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(150));
        }
        let busy = self.job.as_ref().is_some_and(|j| !j.cancel.load(Ordering::Acquire));
        if busy {
            ui.weak(i18n::localize_str("检测中").as_ref());
        } else if ui.add_enabled(self.job.is_none(), egui::Button::new(
            i18n::localize_str("重新检测（Google 和 Cloudflare）").as_ref())).clicked() {
            self.start(true);
        }
        let mut next = self.auto_online;
        if ui.checkbox(&mut next, i18n::localize_str("启动时通过 Google 和 Cloudflare 检测直连").as_ref()).changed() {
            self.save_error = !preference().is_some_and(|p| {
                config::atomic_write_private(&p, if next { b"1" } else { b"0" }).is_ok()
            });
            if !self.save_error {
                self.auto_online = next;
                if !next {
                    if let Some(job) = &self.job { job.cancel.store(true, Ordering::Release); }
                }
            }
        }
        if self.save_error {
            ui.label(i18n::localize_str("未能保存设置，请重试。").as_ref());
        }
    }

    #[cfg(test)]
    pub(super) fn test_result(&mut self, value: DirectCheck) {
        self.current = Some((Instant::now(), value));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stale_failure_and_uncertain_mapping_do_not_block() {
        let mut state = CoopPreflight::default();
        assert!(!state.auto_online);
        state.test_result(DirectCheck::NoRoute);
        assert!(state.blocked());
        state.current = Some((Instant::now() - TTL, DirectCheck::BindFailed));
        assert!(!state.blocked());
        for value in [DirectCheck::LocalOnly, DirectCheck::Uncertain, DirectCheck::StableMapping, DirectCheck::VariableMapping] {
            state.test_result(value);
            assert!(!state.blocked());
        }
    }

    #[test]
    fn expired_result_ignored_even_when_dns_finishes_late() {
        let mut state = CoopPreflight::default();
        let (tx, result) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        state.job = Some(Job {result, cancel: cancel.clone(), deadline: Instant::now()});
        let ctx = egui::Context::default();
        state.poll(&ctx);
        assert!(cancel.load(Ordering::Acquire));
        assert!(state.job.is_some());
        tx.send(DirectCheck::BindFailed).unwrap();
        state.poll(&ctx);
        assert_eq!(state.fresh(), Some(DirectCheck::Uncertain));
        assert!(state.job.is_none());
    }
}
