use super::super::tests::fixture;
use super::*;
use std::{cell::Cell, env};

const MODE: &str = "JUNIMOBOX_TEST_SUPERVISOR_MODE";
const VERSION: &str = env!("CARGO_PKG_VERSION");

// Re-enter this test binary as a separate OS process. We exercise the actual
// admission, lock and receipt code rather than using a "sleep means ready"
// executable. The command line carries exactly the production launch nonce.
#[test]
fn managed_child() {
    let Ok(mode) = env::var(MODE) else {
        return; // ordinary cargo test invocation
    };
    let dir = PathBuf::from(env::var_os("JUNIMOBOX_TEST_SUPERVISOR_DIR").unwrap());
    let package = match env::var("JUNIMOBOX_TEST_PACKAGE").unwrap().as_str() {
        "JunimoBOX-Linux-x86_64.tar.gz" => "JunimoBOX-Linux-x86_64.tar.gz",
        "JunimoBOX-x86_64.AppImage" => "JunimoBOX-x86_64.AppImage",
        "JunimoBox-Windows-x64.zip" => "JunimoBox-Windows-x64.zip",
        _ => panic!("unexpected test package"),
    };
    let target = PathBuf::from(env::var_os("JUNIMOBOX_TEST_TARGET").unwrap());
    assert!(recovery::pending(&target));
    let store = Store::open_at(dir.clone(), package, target).unwrap();
    let argument = env::args().next_back().unwrap();
    // Both the initial and subsequent launch must be excluded while swapping.
    assert!(matches!(
        start_session(&store, true, |_| panic!("unexpected concurrent installer")),
        Startup::Busy
    ));
    assert!(FrameAck::join(&store, &argument, "0.0.1").is_err());
    let (lease, ack) = FrameAck::join(&store, &argument, VERSION).unwrap();
    assert!(FrameAck::join(&store, &argument, VERSION).is_err());
    assert!(busy(&store.lock_file("running.lock").unwrap()));
    assert!(matches!(
        start_session(&store, false, |_| panic!("unexpected concurrent activity")),
        Startup::Busy
    ));
    let previous = PathBuf::from(env::var_os("JUNIMOBOX_TEST_OLD").unwrap());
    assert_eq!(fs::read(previous).unwrap(), b"old-exe");
    fs::write(dir.join("joined"), b"lease acquired").unwrap();
    match mode.as_str() {
        "exit-zero" => return,
        "hang" => thread::sleep(Duration::from_secs(10)),
        "forged" => {
            fs::write(dir.join(READY), b"wrong-receipt").unwrap();
            thread::sleep(Duration::from_secs(10));
        }
        "lease-lost" => {
            drop(lease);
            ack.acknowledge().unwrap();
            thread::sleep(Duration::from_secs(10));
            return;
        }
        "ready" => {
            assert!(FIRST_FRAME.set(ack).is_ok());
            let ctx = egui::Context::default();
            let _ = ctx.run(Default::default(), |ctx| acknowledge_frame(ctx, false));
            assert!(store.read(READY).is_none());
            let _ = ctx.run(Default::default(), |ctx| acknowledge_frame(ctx, true));
            let gate = store.lock_file("handoff.lock").unwrap();
            let until = Instant::now() + Duration::from_secs(8);
            while busy(&gate) && Instant::now() < until {
                thread::sleep(Duration::from_millis(10));
            }
        }
        _ => panic!("unexpected test mode"),
    }
    drop(lease);
    fs::write(dir.join("finished"), b"ok").unwrap();
}

fn run(
    store: &Store,
    txn: &mut UpdateTransaction,
    target: &Path,
    prepared: &Prepared<'_>,
    mode: &str,
) -> Result<(), String> {
    let mut command = Command::new(env::current_exe().unwrap());
    command
        .args([
            "--exact",
            "self_update::automatic::handoff::tests::managed_child",
            "--",
        ])
        .env(MODE, mode)
        .env("JUNIMOBOX_TEST_PACKAGE", store.package)
        .env("JUNIMOBOX_TEST_TARGET", target)
        .env("JUNIMOBOX_TEST_SUPERVISOR_DIR", &store.dir)
        .env("JUNIMOBOX_TEST_OLD", &txn.entries.last().unwrap().backup);
    let mv = |from: &Path, to: &Path| fs::rename(from, to).map_err(|e| e.to_string());
    let timeout = if matches!(mode, "ready" | "exit-zero") {
        Duration::from_secs(8)
    } else {
        // Longer than either legacy PID-only probe, shorter than a stuck child.
        Duration::from_secs(2)
    };
    let result = complete_transaction(prepared, txn, target, &mv, command, timeout);
    assert!(store.dir.join("joined").is_file(), "{mode}: {result:?}");
    assert!(!prepared.blocked.get(), "{mode}: {result:?}");
    assert!(recovery::interrupted(target).is_none(), "{mode}");
    for path in [CLAIM, OFFER, READY] {
        assert!(store.read(path).is_none());
    }
    if mode == "ready" {
        assert!(busy(&store.lock_file("running.lock").unwrap()));
        prepared.gate.unlock().unwrap();
        let until = Instant::now() + Duration::from_secs(4);
        while !store.dir.join("finished").is_file() && Instant::now() < until {
            thread::sleep(Duration::from_millis(10));
        }
        assert!(store.dir.join("finished").is_file());
    } else {
        assert!(!busy(&store.lock_file("running.lock").unwrap()));
    }
    result
}

#[test]
fn only_the_confirmed_ui_with_a_live_lease_can_commit_a_swap() {
    for mode in ["ready", "exit-zero", "hang", "forged", "lease-lost"] {
        let (_guard, store, _, mut release) = fixture();
        release.version = VERSION.into();
        let dir = &store.dir;
        let gate = store.lock_file("handoff.lock").unwrap();
        gate.try_lock().unwrap();
        let target = dir.join("JunimoBox.exe");
        let source = dir.join("candidate");
        fs::write(&target, b"old-exe").unwrap();
        fs::write(&source, b"new-exe").unwrap();
        fs::write(dir.join("keep"), b"keep").unwrap();
        let mut txn = UpdateTransaction::new(dir).unwrap();
        for (name, bytes) in [("Companion", "old-dll"), ("candidate-dir", "new-dll")] {
            fs::create_dir(dir.join(name)).unwrap();
            fs::write(dir.join(name).join("JunimoBox.Companion.dll"), bytes).unwrap();
        }
        txn.stage(&dir.join("candidate-dir"), &dir.join("Companion"))
            .unwrap();
        txn.stage(&source, &target).unwrap();
        let prepared = Prepared {
            store: &store,
            release: &release,
            file: File::open(&source).unwrap(),
            gate: &gate,
            blocked: &Cell::new(false),
        };
        let result = run(&store, &mut txn, &target, &prepared, mode);
        assert_eq!(result.is_ok(), mode == "ready", "{mode}: {result:?}");
        if matches!(mode, "hang" | "forged" | "lease-lost") {
            assert!(result.unwrap_err().contains("Timed out"));
        }
        let expected = if mode == "ready" { "new" } else { "old" };
        assert_eq!(
            fs::read_to_string(&target).unwrap(),
            format!("{expected}-exe")
        );
        assert_eq!(
            fs::read_to_string(dir.join("Companion/JunimoBox.Companion.dll")).unwrap(),
            format!("{expected}-dll")
        );
        assert_eq!(fs::read_to_string(dir.join("keep")).unwrap(), "keep");
    }
}

#[test]
fn stale_launch_token_and_release_identity_cannot_bypass_the_gate() {
    let (_guard, store, _, _) = fixture();
    let mut txn = UpdateTransaction::new(&store.dir).unwrap();
    let source = store.dir.join("candidate");
    fs::write(&source, "new").unwrap();
    txn.stage(&source, &store.target).unwrap();
    let journal = recovery::Journal::begin(&store.target, &mut txn).unwrap();
    let ticket = Ticket::issue(&store, VERSION).unwrap();
    assert!(FrameAck::join(&store, &ticket.argument, VERSION).is_err());
    let old = ticket.argument.clone();
    drop(ticket);
    let gate = store.lock_file("handoff.lock").unwrap();
    gate.try_lock().unwrap();
    let active = Ticket::issue(&store, VERSION).unwrap();
    let other = Store::open(store.dir.clone(), "another-package").unwrap();
    assert!(FrameAck::join(&other, &active.argument, VERSION).is_err());
    assert!(FrameAck::join(&store, &old, VERSION).is_err());
    assert!(FrameAck::join(&store, &active.argument, VERSION).is_ok());
    journal.resolve(&mut txn, false).unwrap();
}

#[cfg(target_os = "linux")]
#[test]
fn linux_automatic_swap_rehashes_the_handle_and_preserves_old_files_until_ready() {
    use std::os::unix::fs::PermissionsExt;
    for image in [false, true] {
        for mode in ["tamper", "exit-zero", "ready"] {
            let (_guard, mut store, _, mut release) = fixture();
            release.version = VERSION.into();
            let dir = &store.dir;
            let gate = store.lock_file("handoff.lock").unwrap();
            gate.try_lock().unwrap();
            store.package = if image {
                "JunimoBOX-x86_64.AppImage"
            } else {
                "JunimoBOX-Linux-x86_64.tar.gz"
            };
            let payload = dir.join(store.package);
            let target = dir.join(if image {
                "JunimoBOX.AppImage"
            } else {
                "JunimoBOX"
            });
            store.target = target.clone();
            fs::write(&target, b"old-exe").unwrap();
            fs::write(dir.join("custom-data"), b"keep").unwrap();
            let old = same_file::Handle::from_path(&target).unwrap();
            if image {
                fs::write(&payload, b"new-exe").unwrap();
            } else {
                let name = store.package.strip_suffix(".tar.gz").unwrap();
                let source = dir.join(name);
                fs::create_dir(&source).unwrap();
                fs::write(source.join("JunimoBOX"), b"new-exe").unwrap();
                for (root, marker) in [(dir, "old"), (&source, "new")] {
                    fs::create_dir(root.join("Companion")).unwrap();
                    fs::create_dir(root.join("FFmpeg")).unwrap();
                    for file in [
                        "Companion/manifest.json",
                        "Companion/JunimoBox.Companion.dll",
                        "FFmpeg/NOTICE.txt",
                        "FFmpeg/ffmpeg",
                    ] {
                        fs::write(root.join(file), marker).unwrap();
                    }
                }
                assert!(Command::new("/usr/bin/tar")
                    .arg("-czf")
                    .arg(&payload)
                    .arg("-C")
                    .arg(dir)
                    .arg(name)
                    .status()
                    .unwrap()
                    .success());
            }
            let bytes = fs::read(&payload).unwrap();
            release.asset_sha256 = Some(sha256(&bytes));
            release.asset_size = bytes.len() as u64;
            let file = store.verified_file(&release).unwrap();
            if mode == "tamper" {
                fs::write(&payload, vec![0; bytes.len()]).unwrap();
            } else {
                // The installer must use only the verified original descriptor.
                fs::rename(&payload, dir.join("old-name")).unwrap();
                fs::write(&payload, b"wrong-replacement").unwrap();
            }
            let mut txn = UpdateTransaction::new(dir).unwrap();
            let prepared = Prepared {
                store: &store,
                release: &release,
                file,
                gate: &gate,
                blocked: &Cell::new(false),
            };
            let stage = super::super::linux::stage(&prepared, &mut txn, &target, image);
            if mode == "tamper" {
                assert!(stage.is_err());
                assert_eq!(fs::read(&target).unwrap(), b"old-exe");
                continue;
            }
            stage.unwrap();
            let result = run(&store, &mut txn, &target, &prepared, mode);
            assert_eq!(result.is_ok(), mode == "ready", "{mode}: {result:?}");
            let expected = if mode == "ready" { "new" } else { "old" };
            assert_eq!(
                fs::read_to_string(&target).unwrap(),
                format!("{expected}-exe")
            );
            assert_eq!(
                old == same_file::Handle::from_path(&target).unwrap(),
                mode != "ready"
            );
            if mode == "ready" {
                assert_eq!(
                    fs::metadata(&target).unwrap().permissions().mode() & 0o777,
                    0o755
                );
            }
            if !image {
                for file in [
                    "Companion/manifest.json",
                    "Companion/JunimoBox.Companion.dll",
                    "FFmpeg/NOTICE.txt",
                    "FFmpeg/ffmpeg",
                ] {
                    assert_eq!(fs::read_to_string(dir.join(file)).unwrap(), expected);
                }
                if mode == "ready" {
                    assert_eq!(
                        fs::metadata(dir.join("FFmpeg/ffmpeg"))
                            .unwrap()
                            .permissions()
                            .mode()
                            & 0o777,
                        0o755
                    );
                }
            }
            assert_eq!(fs::read(dir.join("custom-data")).unwrap(), b"keep");
        }
    }
}

fn interrupted_install(store: &Store, release: &ReleaseInfo, failure: &str) -> PathBuf {
    let dir = store.target.parent().unwrap();
    let gate = store.lock_file("handoff.lock").unwrap();
    gate.try_lock().unwrap();
    let mut txn = UpdateTransaction::new(dir).unwrap();
    let txn_dir = txn.dir.path().to_owned();
    let source = dir.join("incoming");
    fs::write(&source, "new-exe").unwrap();
    fs::write(&store.target, "old-exe").unwrap();
    for (sub, version) in [("Companion", "old"), ("next-companion", "new")] {
        fs::create_dir(dir.join(sub)).unwrap();
        fs::write(dir.join(sub).join("manifest.json"), version).unwrap();
    }
    txn.stage(&dir.join("next-companion"), &dir.join("Companion"))
        .unwrap();
    txn.stage(&source, &store.target).unwrap();
    let prepared = Prepared {
        store,
        file: File::open(&source).unwrap(),
        gate: &gate,
        release,
        blocked: &Cell::new(false),
    };
    let mv = |from: &Path, to: &Path| {
        assert!(
            recovery::pending(&store.target),
            "every install and rollback move needs a durable journal"
        );
        let from_name = from.file_name().unwrap();
        if failure == "rollback" && (from_name == "next-1" || from_name == "previous-0") {
            return Err("injected move failure".to_string());
        }
        fs::rename(from, to).map_err(|e| e.to_string())?;
        if from_name == "next-0" {
            match failure {
                "abrupt" => std::process::exit(23),
                "unwind" => panic!("injected interruption"),
                _ => {}
            }
        }
        Ok(())
    };
    let command = Command::new(dir.join("never-spawn"));
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        complete_transaction(
            &prepared,
            &mut txn,
            &store.target,
            &mv,
            command,
            Duration::from_secs(1),
        )
    }));
    match failure {
        "rollback" => {
            assert!(outcome.unwrap().is_err());
            assert!(prepared.blocked.get());
        }
        "unwind" => assert!(outcome.is_err()),
        _ => panic!("the interruption did not occur"),
    }
    txn_dir
}

#[test]
fn abrupt_exit_child() {
    let Some(dir) = env::var_os("JUNIMOBOX_TEST_INTERRUPTED_INSTALL") else {
        return;
    };
    let dir = PathBuf::from(dir);
    let (_guard, _, _, release) = fixture();
    let store = Store::open_at(
        dir.join("old-cache"),
        "JunimoBox-Windows-x64.zip",
        dir.join("JunimoBox.exe"),
    )
    .unwrap();
    interrupted_install(&store, &release, "abrupt");
}

#[test]
fn real_abrupt_exit_unwind_or_partial_rollback_prevents_a_mixed_cold_start() {
    for failure in ["abrupt", "unwind", "rollback"] {
        let (guard, store, _, release) = fixture();
        let dir = guard.path();
        let tx = if failure == "abrupt" {
            let status = Command::new(env::current_exe().unwrap())
                .args([
                    "--exact",
                    "self_update::automatic::handoff::tests::abrupt_exit_child",
                ])
                .env("JUNIMOBOX_TEST_INTERRUPTED_INSTALL", dir)
                .env("TMPDIR", dir)
                .env("TEMP", dir)
                .env("TMP", dir)
                .stdout(Stdio::null())
                .status()
                .unwrap();
            assert_eq!(status.code(), Some(23));
            fs::read_dir(dir)
                .unwrap()
                .flatten()
                .find(|entry| {
                    entry
                        .file_name()
                        .to_string_lossy()
                        .starts_with(".junimobox-update-")
                })
                .unwrap()
                .path()
        } else {
            interrupted_install(&store, &release, failure)
        };
        assert!(recovery::pending(&store.target));
        assert_eq!(
            fs::read(tx.join("previous-0/manifest.json")).unwrap(),
            b"old"
        );
        assert_eq!(fs::read(&store.target).unwrap(), b"old-exe");
        if failure != "rollback" {
            assert_eq!(
                fs::read(dir.join("Companion/manifest.json")).unwrap(),
                b"new"
            );
        }
        // Simulate a later launch after every in-process flag and even the
        // entire profile/cache have been lost. Deep links must also stop.
        let fresh =
            Store::open_at(dir.join("fresh-cache"), store.package, store.target.clone()).unwrap();
        for normal in [true, false] {
            assert!(
                matches!(start_session(&fresh,normal,|_|panic!("must not retry")),Startup::Recovery(ref t) if *t==store.target)
            );
        }
        let other = Store::open(dir.join("other-install"), store.package).unwrap();
        assert!(matches!(
            start_session(&other, true, |_| panic!()),
            Startup::Continue(Some(_))
        ));
        assert!(recovery::interrupted(&dir.join("other.AppImage")).is_none());
        assert_eq!(
            fs::read(tx.join("previous-0/manifest.json")).unwrap(),
            b"old"
        );
    }
}

#[test]
fn durable_marker_cannot_be_overwritten_or_substituted_to_clear_another_update() {
    let (_guard, store, _, _) = fixture();
    let mut first = UpdateTransaction::new(&store.dir).unwrap();
    let mut other = UpdateTransaction::new(&store.dir).unwrap();
    let source = store.dir.join("source");
    fs::write(&source, "new").unwrap();
    first.stage(&source, &store.target).unwrap();
    other.stage(&source, &store.target).unwrap();
    let journal = recovery::Journal::begin(&store.target, &mut first).unwrap();
    assert!(recovery::Journal::begin(&store.target, &mut other).is_err());
    let marker = fs::read_dir(&store.dir)
        .unwrap()
        .flatten()
        .find(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with(".junimobox-recovery-")
        })
        .unwrap()
        .path();
    fs::rename(&marker, store.dir.join("saved-marker")).unwrap();
    fs::write(&marker, b"../never-follow").unwrap();
    assert!(journal.resolve(&mut first, false).is_err());
    assert_eq!(fs::read(&marker).unwrap(), b"../never-follow");
    assert!(matches!(
        start_session(&store, true, |_| panic!()),
        Startup::Recovery(_)
    ));
}

#[test]
fn an_exited_wrapper_is_not_sufficient_while_the_application_lease_is_live() {
    let (_guard, store, _, _) = fixture();
    let live = store.lock_file("running.lock").unwrap();
    live.try_lock_shared().unwrap();
    let proof = store.lock_file("running.lock").unwrap();
    let mut wrapper = Command::new(env::current_exe().unwrap())
        .args([
            "--list",
            "--exact",
            "self_update::automatic::handoff::tests::managed_child",
        ])
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    assert!(wrapper.wait().unwrap().success());
    assert!(matches!(
        stop_child(&mut wrapper, &proof, "no proof"),
        Launch::Uncertain(_)
    ));
    drop(live);
    assert!(matches!(
        stop_child(&mut wrapper, &proof, "now stopped"),
        Launch::Stopped(_)
    ));
}
