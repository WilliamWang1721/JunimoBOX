//! The writer gate and the running-app lease serve different purposes.
//! Ordinary launches must pass the gate. During a swap only the intended
//! replacement can join, and it still has to acquire a real running lease.
//! Neither a successful spawn nor a live PID is a readiness signal.
use super::*;
use crate::self_update::UpdateTransaction;
use std::{
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        OnceLock,
    },
    time::Instant,
};

const ARG: &str = "--junimobox-verify-update=";
const OFFER: &str = "launch.pending";
const CLAIM: &str = "launch.claimed";
const READY: &str = "launch.ready";
const DEADLINE: Duration = Duration::from_secs(45);
const POLL: Duration = Duration::from_millis(50);

static FIRST_FRAME: OnceLock<FrameAck> = OnceLock::new();

fn busy(file: &File) -> bool {
    match file.try_lock() {
        Err(std::fs::TryLockError::WouldBlock) => true,
        Err(_) => false,
        Ok(()) => {
            let _ = file.unlock();
            false
        }
    }
}

fn proof(store: &Store, token: &str, version: &str, stage: &str) -> String {
    let installation = sha256(store.target.as_os_str().as_encoded_bytes());
    sha256(
        format!(
            "{stage}\n{token}\n{version}\n{}\n{installation}",
            store.package
        )
        .as_bytes(),
    )
}

struct Ticket<'a> {
    store: &'a Store,
    argument: String,
    receipt: String,
}

impl<'a> Ticket<'a> {
    // Hold the exclusive writer gate before arming; the nonce is never read
    // from disk. Tokens from other app installs or attempts cannot be replayed.
    fn issue(store: &'a Store, version: &str) -> io::Result<Self> {
        let mut random = [0u8; 32];
        SystemRandom::new()
            .fill(&mut random)
            .map_err(|_| io::Error::other("randomness unavailable"))?;
        let token = sha256(&random);
        for name in [OFFER, CLAIM, READY] {
            store.remove(name)?;
        }
        atomic_write_private(
            &store.dir.join(OFFER),
            proof(store, &token, version, "start"),
        )?;
        Ok(Self {
            store,
            argument: format!("{ARG}{token}"),
            receipt: proof(store, &token, version, "ready"),
        })
    }

    fn acknowledged(&self) -> bool {
        self.store.read(READY).as_deref() == Some(self.receipt.as_bytes())
    }
}

impl Drop for Ticket<'_> {
    fn drop(&mut self) {
        for name in [OFFER, CLAIM, READY] {
            let _ = self.store.remove(name);
        }
    }
}

struct FrameAck {
    store: Store,
    claim: String,
    receipt: String,
    sent: AtomicBool,
}

impl FrameAck {
    fn join(store: &Store, argument: &str, version: &str) -> io::Result<(File, Self)> {
        let token = argument
            .strip_prefix(ARG)
            .filter(|t| t.len() == 64 && t.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or_else(|| io::Error::other("invalid launch token"))?;
        let gate = store.lock_file("handoff.lock")?;
        let claim = proof(store, token, version, "start");
        if !busy(&gate)
            || !recovery::pending(&store.target)
            || store.read(OFFER).as_deref() != Some(claim.as_bytes())
        {
            return Err(io::Error::other("no matching active update"));
        }
        let lease = store.lock_file("running.lock")?;
        lease
            .try_lock_shared()
            .map_err(|_| io::Error::other("app lease unavailable"))?;
        // The rename consumes one offer even if the same arguments are replayed.
        fs::rename(store.dir.join(OFFER), store.dir.join(CLAIM))?;
        if store.read(CLAIM).as_deref() != Some(claim.as_bytes()) || !busy(&gate) {
            return Err(io::Error::other("launch authorization expired"));
        }
        Ok((
            lease,
            Self {
                store: store.clone(),
                claim,
                receipt: proof(store, token, version, "ready"),
                sent: AtomicBool::new(false),
            },
        ))
    }

    fn acknowledge(&self) -> io::Result<()> {
        let gate = self.store.lock_file("handoff.lock")?;
        if !busy(&gate)
            || !recovery::pending(&self.store.target)
            || self.store.read(CLAIM).as_deref() != Some(self.claim.as_bytes())
        {
            return Err(io::Error::other("no pending launch to acknowledge"));
        }
        atomic_write_private(&self.store.dir.join(READY), &self.receipt)
    }
}

pub(super) fn replacement_start(store: Option<&Store>) -> Option<Startup> {
    let mut args = std::env::args_os().skip(1);
    let first = args.next()?;
    let arg = first
        .to_str()?
        .starts_with(ARG)
        .then_some(first.to_str()?)?;
    if args.next().is_some() {
        return Some(Startup::Busy);
    }
    Some(
        match store.and_then(|s| FrameAck::join(s, arg, env!("CARGO_PKG_VERSION")).ok()) {
            Some((lease, ack)) => {
                if FIRST_FRAME.set(ack).is_ok() {
                    Startup::Continue(Some(lease))
                } else {
                    Startup::Busy
                }
            }
            _ => Startup::Busy,
        },
    )
}

/// Only a subsequent UI frame can report that the first was processed. Do not
/// acknowledge from main(), the renderer factory, or a still-blocked constructor.
pub(crate) fn acknowledge_frame(ctx: &egui::Context, previous_frame_rendered: bool) {
    let Some(ack) = FIRST_FRAME.get() else {
        return;
    };
    if ack.sent.load(Ordering::Relaxed) {
        return;
    }
    // eframe reports previous-frame CPU usage only after rendering. An
    // extra egui layout pass in the same frame is not evidence of rendering.
    if !previous_frame_rendered {
        ctx.request_repaint();
    } else if ack.acknowledge().is_ok() {
        ack.sent.store(true, Ordering::Relaxed);
    } else {
        ctx.request_repaint_after(POLL);
    }
}

enum Launch {
    Ready,
    Stopped(String),
    Uncertain(String),
}

// Never authorize rollback while the replacement might still have resources
// open. An AppImage runtime can itself be an outer process: require both exit
// of our child and exclusive access to the app-session lock.
fn stop_child(child: &mut Child, running: &File, reason: &str) -> Launch {
    if !matches!(child.try_wait(), Ok(Some(_))) {
        let _ = child.kill();
    }
    let until = Instant::now() + Duration::from_secs(4);
    loop {
        if matches!(child.try_wait(), Ok(Some(_))) && running.try_lock().is_ok() {
            return Launch::Stopped(reason.into());
        }
        if Instant::now() >= until {
            return Launch::Uncertain(reason.into());
        }
        thread::sleep(POLL);
    }
}

fn supervise(
    store: &Store,
    version: &str,
    mut command: Command,
    target: &Path,
    timeout: Duration,
) -> Launch {
    let running = match store.lock_file("running.lock") {
        Ok(file) => file,
        Err(e) => return Launch::Stopped(format!("No application lease: {e}")),
    };
    let ticket = match Ticket::issue(store, version) {
        Ok(ticket) => ticket,
        Err(e) => return Launch::Stopped(format!("Could not prepare startup check: {e}")),
    };
    command
        .arg(&ticket.argument)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut retries = if cfg!(windows) { 5 } else { 0 };
    let mut child = loop {
        match command.spawn() {
            Ok(c) => break c,
            Err(_) if retries > 0 => {
                retries -= 1;
                thread::sleep(Duration::from_millis(200));
            }
            Err(e) => return Launch::Stopped(format!("Could not start the update: {e}")),
        }
    };
    let until = Instant::now() + timeout;
    let reason = loop {
        if !plain_file(target) {
            break "Updated executable missing";
        }
        match child.try_wait() {
            Ok(None) => {}
            Ok(Some(_)) => break "Updated app exited before confirming startup",
            Err(_) => break "Could not monitor the updated app",
        }
        if ticket.acknowledged() && busy(&running) {
            return Launch::Ready;
        }
        if Instant::now() >= until {
            break "Timed out waiting for the updated app's first frame";
        }
        thread::sleep(POLL);
    };
    // Revoke authorization before waiting: a delayed wrapper must never start
    // a second app after rollback has begun.
    drop(ticket);
    stop_child(&mut child, &running, reason)
}

pub(in crate::self_update) fn activate_checked(
    prepared: &Prepared<'_>,
    txn: &mut UpdateTransaction,
    target: &Path,
    mv: &impl Fn(&Path, &Path) -> Result<(), String>,
) -> Result<(), String> {
    let mut command = Command::new(target);
    if let Some(dir) = target.parent() {
        command.current_dir(dir);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    if crate::process_ctrl::stardew_process_status() != Some(false) {
        return Err("Game status changed while preparing the update".into());
    }
    complete_transaction(prepared, txn, target, mv, command, DEADLINE)
}

fn complete_transaction(
    prepared: &Prepared<'_>,
    txn: &mut UpdateTransaction,
    target: &Path,
    mv: &impl Fn(&Path, &Path) -> Result<(), String>,
    command: Command,
    timeout: Duration,
) -> Result<(), String> {
    // A lockfile replaced during extraction no longer gates ordinary starts.
    // Confirm that we still own the current gate and no other app slipped in.
    let gate = prepared
        .store
        .lock_file("handoff.lock")
        .map_err(|e| e.to_string())?;
    let same_gate = || -> io::Result<bool> {
        Ok(same_file::Handle::from_file(gate.try_clone()?)?
            == same_file::Handle::from_file(prepared.gate.try_clone()?)?)
    };
    if !same_gate().unwrap_or(false) || !busy(&gate) {
        return Err("Update launch gate changed".into());
    }
    let idle = prepared
        .store
        .lock_file("running.lock")
        .map_err(|e| e.to_string())?;
    idle.try_lock()
        .map_err(|_| "Another app started while staging")?;
    drop(idle);
    if prepared.store.target != target {
        return Err("Mismatched installation".into());
    }
    let journal =
        recovery::Journal::begin(target, txn).map_err(|e| format!("Cannot protect update: {e}"))?;
    let resolve = |txn: &mut UpdateTransaction, committed| {
        journal.resolve(txn, committed).map_err(|e| {
            prepared.blocked.set(true);
            format!("Update recovery could not be finalized: {e}")
        })
    };
    let outcome = match txn.activate(mv) {
        Ok(()) => supervise(
            prepared.store,
            &prepared.release.version,
            command,
            target,
            timeout,
        ),
        Err(e) => Launch::Stopped(e),
    };
    match outcome {
        Launch::Ready => {
            #[cfg(windows)]
            txn.commit();
            resolve(txn, true)
        }
        Launch::Stopped(reason) => {
            let error = txn.abort(reason, mv);
            if txn
                .entries
                .iter()
                .any(|entry| entry.original_saved || entry.installed)
            {
                prepared.blocked.set(true);
            } else {
                resolve(txn, false)?;
            }
            Err(error)
        }
        Launch::Uncertain(reason) => {
            txn.dir.disarm();
            prepared.blocked.set(true);
            Err(format!(
                "{reason}; recovery copies retained in {}",
                txn.dir.path().display()
            ))
        }
    }
}

#[cfg(test)]
mod tests;
