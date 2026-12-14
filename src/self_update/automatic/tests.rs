use super::*;
use crate::util::TempPathGuard;
use std::cell::Cell;

const PACKAGE: &str = "JunimoBox-Windows-x64.zip";
const BYTES: &[u8] = b"approved release";

pub(super) fn fixture() -> (TempPathGuard, Store, Consent, ReleaseInfo) {
    let dir = crate::util::unique_temp_path("junimo-auto-update", "");
    let store = Store::open(dir.clone(), PACKAGE).unwrap();
    let channel = UpdateChannel::Stable;
    assert!(store.consent().is_none());
    let consent = store.enroll(channel).unwrap();
    let release = ReleaseInfo {
        requested_channel: channel,
        channel,
        version: "999.0.0".into(),
        prerelease: false,
        body: String::new(),
        html_url: String::new(),
        asset_size: BYTES.len() as u64,
        asset_url: format!("https://github.com/{GITHUB_REPO}/releases/download/v999.0.0/{PACKAGE}"),
        asset_name: PACKAGE.into(),
        asset_sha256: Some(sha256(BYTES)),
    };
    (TempPathGuard::new(dir), store, consent, release)
}

fn fixture_bytes(_: &ReleaseInfo) -> io::Result<Box<dyn Read>> {
    Ok(Box::new(BYTES))
}

fn queue(store: &Store, consent: Consent, release: &ReleaseInfo) {
    store
        .stage(consent, release, fixture_bytes, |_, _| true)
        .unwrap();
    assert_eq!(
        store.read(QUEUED),
        Some(identity(consent, PACKAGE, release).unwrap().into_bytes())
    );
}

fn never_install(_: &Path, _: File, _: &ReleaseInfo) -> bool {
    panic!("an unverified or unsafe package reached the installer")
}

#[test]
fn identity_requires_exact_official_asset_channel_digest_and_upgrade() {
    let (_dir, _cache, consent, release) = fixture();
    assert!(identity(consent, PACKAGE, &release).is_ok());
    for key in 0..12 {
        let mut bad = release.clone();
        match key {
            0 => bad.asset_url = bad.asset_url.replace(GITHUB_REPO, "WilliamWang1721/Other"),
            1 => bad.asset_url.push_str("?alternate"),
            2 => bad.asset_sha256 = None,
            3 => bad.asset_sha256 = Some("f".repeat(63)),
            4 => bad.asset_sha256 = Some("g".repeat(64)),
            5 => bad.asset_size = LIMIT + 1,
            6 => bad.asset_size = 0,
            7 => {
                bad.asset_name = "JunimoBOX-Setup.exe".into();
                bad.asset_url = bad.asset_url.replace(PACKAGE, &bad.asset_name);
            }
            8 => bad.requested_channel = UpdateChannel::Preview,
            9 => bad.channel = UpdateChannel::Nightly,
            10 => bad.asset_url = bad.asset_url.replace("v999.0.0", "v998.0.0"),
            _ => {
                bad.version = "1.0.0".into();
                bad.asset_url = bad.asset_url.replace("v999.0.0", "v1.0.0");
            }
        }
        assert!(identity(consent, PACKAGE, &bad).is_err(), "case {key}");
    }
    let mut leak = release;
    leak.channel = UpdateChannel::Nightly;
    leak.prerelease = true;
    leak.version.push_str("-nightly.1");
    leak.asset_url = leak.asset_url.replace("999.0.0", &leak.version);
    assert!(identity(consent, PACKAGE, &leak).is_err());
}

#[test]
fn real_github_cdn_shape_is_accepted_without_allowing_offsite_or_multiple_redirects() {
    let (_dir, _cache, _consent, release) = fixture();
    // Public redirect shape observed on this repo's v4.3.5-nightly.20261213.
    // The signed query is intentionally synthetic; never store a real token.
    let cdn = "https://release-assets.githubusercontent.com/github-production-release-asset/1486546543/618f9b2f-2c71-45d0-9d98-c123daba21d1?sp=r&sig=fake%2B%3D";
    let redirect = |url: &str| {
        format!("HTTP/1.1 302 Found\r\nLocation: {url}\r\n\r\n")
            .parse::<ureq::Response>()
            .unwrap()
    };
    let mut calls = 0;
    let mut reader = download_response(&release, |url| {
        calls += 1;
        if calls == 1 {
            assert_eq!(url, release.asset_url);
            Ok(redirect(cdn))
        } else {
            assert_eq!(url, cdn);
            Ok(ureq::Response::new(200, "OK", "approved release").unwrap())
        }
    })
    .unwrap();
    assert_eq!(calls, 2);
    copy_verified(&mut reader, io::sink(), &release, |_, _| true).unwrap();
    for invalid in [
        cdn.replace("https:", "http:"),
        cdn.replace("githubusercontent.com", "githubusercontent.com.example.org"),
        cdn.replace("1486546543", "1111111"),
        cdn.replace("1486546543/", "1486546543/../"),
        cdn.replace("1486546543/", "1486546543/%2e%2e/"),
    ] {
        let mut calls = 0;
        assert!(download_response(&release, |_| {
            calls += 1;
            Ok(redirect(&invalid))
        })
        .is_err());
        assert_eq!(calls, 1);
    }
    assert!(download_response(&release, |_| Ok(redirect(cdn))).is_err());
    assert!(download_response(&release, |_| Ok(
        ureq::Response::new(206, "Partial", "app").unwrap()
    ))
    .is_err());
    assert!(download_response(&release, |_| Ok(
        "HTTP/1.1 200 OK\r\nContent-Length: 12\r\n\r\nwrong-length"
            .parse()
            .unwrap()
    ))
    .is_err());
}

#[test]
fn corrupt_oversize_truncated_cancelled_or_interrupted_files_never_commit() {
    let (_dir, store, consent, release) = fixture();
    for bytes in [
        b"".as_slice(),
        b"short",
        b"tampered release",
        b"approved release+suffix",
    ] {
        assert!(store
            .stage(consent, &release, |_| Ok(Box::new(bytes)), |_, _| true)
            .is_err());
        assert!(store.read(QUEUED).is_none());
        assert!(!store.dir.join(PART).exists());
        assert!(!store.dir.join(PACKAGE).exists());
    }
    struct Interrupt;
    impl Read for Interrupt {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::new(io::ErrorKind::ConnectionReset, "offline"))
        }
    }
    assert!(store
        .stage(
            consent,
            &release,
            |_| Ok(Box::new(b"appr".as_slice().chain(Interrupt))),
            |_, _| true
        )
        .is_err());
    assert!(store
        .stage(consent, &release, fixture_bytes, |_, _| false)
        .is_err());
    fs::write(store.dir.join(PART), b"orphan after power loss").unwrap();
    assert!(!try_pending(
        &store,
        |_| true,
        |_| panic!("no receipt, no fetch"),
        never_install
    ));
    queue(&store, consent, &release);
    assert!(!store.dir.join(PART).exists());
    store
        .stage(
            consent,
            &release,
            |_| panic!("duplicate download"),
            |_, _| true,
        )
        .unwrap();
}

#[test]
fn offline_or_game_activity_defers_even_if_game_starts_during_verification() {
    let (_dir, store, consent, release) = fixture();
    queue(&store, consent, &release);
    assert!(!try_pending(
        &store,
        |_| false,
        |_| panic!("not safe"),
        never_install
    ));
    assert!(!try_pending(&store, |_| true, |_| None, never_install));
    let checks = Cell::new(0);
    assert!(!try_pending(
        &store,
        |_| {
            checks.set(checks.get() + 1);
            checks.get() < 3
        },
        |_| Some(UpdateCheckEvent::UpdateAvailable(release.clone())),
        never_install
    ));
    assert_eq!(checks.get(), 3);
    assert!(store.read(QUEUED).is_some());
    assert!(try_pending(
        &store,
        |_| true,
        |_| Some(UpdateCheckEvent::UpdateAvailable(release.clone())),
        |path, mut file, digest| {
            assert_eq!(path, store.dir.join(PACKAGE));
            assert_eq!(digest.asset_sha256, Some(sha256(BYTES)));
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes).unwrap();
            assert_eq!(bytes, BYTES);
            assert!(store.read(QUEUED).is_none(), "must claim before handoff");
            true
        }
    ));
    assert!(!try_pending(
        &store,
        |_| true,
        |_| panic!("already consumed"),
        never_install
    ));
}

#[test]
fn local_rehash_fresh_digest_withdrawal_and_rollback_are_independent_gates() {
    let (_dir, store, consent, release) = fixture();
    queue(&store, consent, &release);
    let mut changed = release.clone();
    changed.asset_sha256 = Some(sha256(b"tampered release"));
    assert!(!store.consume(consent, &changed, || true, never_install));
    fs::write(store.dir.join(PACKAGE), b"tampered release").unwrap();
    assert!(!store.consume(consent, &release, || true, never_install));
    assert!(store.read(QUEUED).is_none());
    queue(&store, consent, &release);
    fs::write(
        store.dir.join(QUEUED),
        identity(consent, PACKAGE, &changed).unwrap(),
    )
    .unwrap();
    fs::write(store.dir.join(PACKAGE), b"tampered release").unwrap();
    assert!(!store.consume(consent, &release, || true, never_install));
    assert!(!try_pending(
        &store,
        |_| true,
        |channel| Some(UpdateCheckEvent::NoCompatibleRelease { channel }),
        never_install
    ));
    assert!(store.read(QUEUED).is_none());
    queue(&store, consent, &release);
    let called = Cell::new(false);
    assert!(!store.consume(
        consent,
        &release,
        || true,
        |_, _, _| {
            called.set(true);
            false
        }
    ));
    assert!(called.get());
    assert!(store
        .stage(
            consent,
            &release,
            |_| panic!("do not loop after rollback"),
            |_, _| true
        )
        .is_err());
    assert!(store.read(QUEUED).is_none());
}

#[test]
fn consent_change_during_download_and_aba_cannot_rearm_an_old_receipt() {
    let (_dir, store, consent, release) = fixture();
    assert!(store
        .stage(consent, &release, fixture_bytes, |_, _| {
            store.revoke().unwrap();
            true
        })
        .is_err());
    assert!(store.read(QUEUED).is_none());
    let next = store.enroll(consent.channel).unwrap();
    assert_ne!(consent, next);
    assert!(store
        .stage(consent, &release, |_| panic!("stale download"), |_, _| true)
        .is_err());
    queue(&store, next, &release);
    store.enroll(UpdateChannel::Preview).unwrap();
    let next_again = store.enroll(consent.channel).unwrap();
    assert!(!store.consume(next_again, &release, || true, never_install));
    assert!(!store.consume(next, &release, || true, never_install));
}

#[test]
fn concurrent_windows_launch_arguments_and_active_transfers_exclude_installation() {
    let (_dir, store, consent, release) = fixture();
    queue(&store, consent, &release);
    let Startup::Continue(Some(first)) = start_session(&store, false, |_| panic!("deep link"))
    else {
        panic!("missing shared lease")
    };
    let Startup::Continue(Some(second)) = start_session(&store, true, |_| panic!("another app"))
    else {
        panic!("missing second lease")
    };
    drop(first);
    assert!(matches!(
        start_session(&store, true, |_| panic!("second still running")),
        Startup::Continue(_)
    ));
    drop(second);
    let transfer = store.lock_file("transfer.lock").unwrap();
    transfer.try_lock().unwrap();
    assert!(!store.consume(consent, &release, || true, never_install));
    drop(transfer);
    assert!(matches!(
        start_session(&store, true, |_| true),
        Startup::HandedOff
    ));
}

#[cfg(unix)]
#[test]
fn symlinked_cache_or_payload_never_reads_writes_or_deletes_the_target() {
    use std::os::unix::fs::symlink;
    let (guard, store, consent, release) = fixture();
    let unrelated = guard.path().join("unrelated");
    fs::write(&unrelated, BYTES).unwrap();
    let linked_dir = guard.path().join("linked");
    symlink(guard.path(), &linked_dir).unwrap();
    assert!(private_directory(&linked_dir).is_err());
    symlink(&unrelated, store.dir.join(PART)).unwrap();
    assert!(store
        .stage(consent, &release, fixture_bytes, |_, _| true)
        .is_err());
    fs::remove_file(store.dir.join(PART)).unwrap();
    queue(&store, consent, &release);
    fs::remove_file(store.dir.join(PACKAGE)).unwrap();
    symlink(&unrelated, store.dir.join(PACKAGE)).unwrap();
    assert!(!store.consume(consent, &release, || true, never_install));
    store.revoke().unwrap();
    assert_eq!(fs::read(&unrelated).unwrap(), BYTES);
}

#[test]
fn background_worker_only_stages_and_next_ordinary_launch_consumes_once() {
    let (_dir, store, consent, release) = fixture();
    let mut app = Automatic::from_store(Some(store.clone()), consent.channel, true);
    let session = start_session(&store, true, |_| panic!("nothing pending"));
    assert!(matches!(session, Startup::Continue(Some(_))));
    let (started, wait) = mpsc::channel();
    let (go, blocked) = mpsc::channel();
    app.start_with(release.clone(), move |r| {
        started.send(thread::current().id()).unwrap();
        blocked.recv_timeout(Duration::from_secs(5)).unwrap();
        fixture_bytes(r)
    });
    assert_ne!(
        wait.recv_timeout(Duration::from_secs(5)).unwrap(),
        thread::current().id()
    );
    assert!(app.downloading() && store.read(QUEUED).is_none());
    go.send(()).unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        match app.poll() {
            Some(Stage::Queued) => break,
            Some(Stage::Failed) => panic!("failed to stage"),
            _ => {
                assert!(std::time::Instant::now() < deadline);
                thread::sleep(Duration::from_millis(10));
            }
        }
    }
    assert!(!app.downloading());
    assert!(store.read(QUEUED).is_some());
    assert!(matches!(
        start_session(&store, true, |_| panic!("session still active")),
        Startup::Continue(_)
    ));
    drop(session);
    assert!(matches!(
        start_session(&store, true, |_| try_pending(
            &store,
            |_| true,
            |_| Some(UpdateCheckEvent::UpdateAvailable(release)),
            |_, _, _| true
        )),
        Startup::HandedOff
    ));
    assert!(matches!(
        start_session(&store, true, |_| panic!("already consumed")),
        Startup::Continue(_)
    ));
}

#[test]
fn config_requires_completed_onboarding_and_matching_explicit_settings() {
    let (dir, _store, _consent, _release) = fixture();
    let path = dir.path().join("config.json");
    let stable = UpdateChannel::Stable;
    assert!(!config_allows(&path, stable));
    for invalid in [
        "{}",
        "{",
        r#"{"auto_check_updates":true,"update_channel":"stable"}"#,
        r#"{"auto_check_updates":false,"onboarding_dismissed":true,"update_channel":"stable"}"#,
        r#"{"auto_check_updates":true,"onboarding_dismissed":false,"update_channel":"stable"}"#,
        r#"{"auto_check_updates":true,"onboarding_dismissed":true,"update_channel":"nightly"}"#,
    ] {
        fs::write(&path, invalid).unwrap();
        assert!(!config_allows(&path, stable));
    }
    let cfg = AppConfig {
        onboarding_dismissed: true,
        update_channel: stable,
        auto_check_updates: true,
        ..Default::default()
    };
    fs::write(&path, serde_json::to_vec(&cfg).unwrap()).unwrap();
    assert!(config_allows(&path, stable));
    assert!(!config_allows(&path, UpdateChannel::Preview));
}

#[cfg(unix)]
#[test]
fn replacement_of_cache_directory_or_part_file_cannot_authorize_or_destroy_other_data() {
    let (root, store, consent, release) = fixture();
    let part = store.dir.join(PART);
    let old = store.dir.join("renamed");
    let unrelated = part.join("must-stay");
    assert!(store
        .stage(consent, &release, fixture_bytes, |_, _| {
            fs::rename(&part, &old).unwrap();
            fs::create_dir(&part).unwrap();
            fs::write(&unrelated, b"keep me").unwrap();
            false
        })
        .is_err());
    assert_eq!(fs::read(&unrelated).unwrap(), b"keep me");
    assert!(store.read(QUEUED).is_none());
    let nested = Store::open(root.path().join("cache"), PACKAGE).unwrap();
    let c = nested.enroll(consent.channel).unwrap();
    queue(&nested, c, &release);
    fs::rename(&nested.dir, root.path().join("replaced")).unwrap();
    let new = Store::open(nested.dir.clone(), PACKAGE).unwrap();
    fs::write(new.dir.join(PACKAGE), BYTES).unwrap();
    fs::write(new.dir.join(CONSENT), serde_json::to_vec(&c).unwrap()).unwrap();
    fs::write(
        new.dir.join(QUEUED),
        identity(c, PACKAGE, &release).unwrap(),
    )
    .unwrap();
    assert!(!nested.consume(c, &release, || true, never_install));
    assert!(nested.revoke().is_err());
    assert_eq!(fs::read(new.dir.join(PACKAGE)).unwrap(), BYTES);
}

#[cfg(unix)]
#[test]
fn mount_snapshot_rechecks_the_verified_handle_not_a_swapped_cache_path() {
    use std::os::unix::fs::PermissionsExt;
    let (_dir, store, consent, release) = fixture();
    queue(&store, consent, &release);
    let cached = store.dir.join(PACKAGE);
    let payload = store.verified_file(&release).unwrap();
    fs::remove_file(&cached).unwrap();
    fs::write(&cached, b"tampered release").unwrap();
    let snapshot = store.image_for_mount(payload, &release).unwrap();
    let temp = snapshot.0.clone();
    assert_ne!(temp, cached);
    assert_eq!(fs::read(&temp).unwrap(), BYTES);
    assert_eq!(
        fs::metadata(&temp).unwrap().permissions().mode() & 0o777,
        0o400
    );
    drop(snapshot);
    assert!(!temp.exists());
    assert!(store
        .image_for_mount(File::open(&cached).unwrap(), &release)
        .is_err());
    assert!(!fs::read_dir(&store.dir)
        .unwrap()
        .flatten()
        .any(|e| e.path().extension().is_some_and(|ext| ext == "dmg")));
}

#[test]
fn tar_approval_from_an_older_build_cannot_stage_or_install() {
    let (_root, mut store, consent, mut release) = fixture();
    for package in [
        "JunimoBOX-Linux-x86_64.tar.gz",
        "JunimoBOX-Linux-aarch64.tar.gz",
    ] {
        store.package = package;
        release.asset_name = package.into();
        release.asset_url =
            format!("https://github.com/{GITHUB_REPO}/releases/download/v999.0.0/{package}");
        // Reconstruct a fully matching pre-policy offer, not just malformed data.
        let receipt = sha256(
            &serde_json::to_vec(&(
                consent,
                env!("CARGO_PKG_VERSION"),
                release.channel,
                &release.version,
                package,
                release.asset_size,
                &release.asset_sha256,
            ))
            .unwrap(),
        );
        fs::write(store.dir.join(package), BYTES).unwrap();
        fs::write(store.dir.join(QUEUED), &receipt).unwrap();
        let mut settings = Automatic::from_store(Some(store.clone()), consent.channel, true);
        assert!(!settings.supported() && !settings.enabled(consent.channel));
        assert!(!settings.set(consent.channel, true));
        settings.start_with(release.clone(), |_| panic!("unsupported download"));
        assert!(!settings.downloading());
        assert!(store.enroll(consent.channel).is_err());
        assert!(store
            .stage(
                consent,
                &release,
                |_| panic!("unexpected fetch"),
                |_, _| true
            )
            .is_err());
        assert!(!store.consume(consent, &release, || true, never_install));
        assert!(matches!(
            start_session(&store, true, |_| panic!(
                "TAR must not start a network check or install"
            )),
            Startup::Continue(Some(_))
        ));
        assert_eq!(store.read(QUEUED).unwrap(), receipt.as_bytes());
        assert_eq!(fs::read(store.dir.join(package)).unwrap(), BYTES);
        assert!(store.read(TRIED).is_none());
    }
}

#[cfg(target_os = "linux")]
#[test]
fn manual_tar_still_enforces_interrupted_transaction_recovery() {
    let (root, mut store, _, release) = fixture();
    store.package = "JunimoBOX-Linux-x86_64.tar.gz";
    store.target = root.path().join("JunimoBOX");
    fs::write(&store.target, b"original").unwrap();
    let staged = root.path().join("new");
    fs::write(&staged, BYTES).unwrap();
    let gate = store.lock_file("handoff.lock").unwrap();
    gate.try_lock().unwrap();
    let prepared = Prepared {
        file: File::open(&staged).unwrap(),
        gate: &gate,
        store: &store,
        release: &release,
        blocked: &Cell::new(false),
    };
    for image in [false, true] {
        assert!(linux::apply(&prepared, &store.target, image)
            .unwrap_err()
            .contains("AppImage"));
    }
    drop(gate);
    let mut transaction = super::super::UpdateTransaction::new(root.path()).unwrap();
    transaction.stage(&staged, &store.target).unwrap();
    drop(recovery::Journal::begin(&store.target, &mut transaction).unwrap());
    drop(transaction);
    let fresh = Store::open_at(
        root.path().join("clean-cache"),
        store.package,
        store.target.clone(),
    )
    .unwrap();
    for normal in [true, false] {
        assert!(matches!(
            start_session(&fresh, normal, |_| panic!("must not update")),
            Startup::Recovery(ref path) if path == &store.target
        ));
    }
    assert_eq!(fs::read(&store.target).unwrap(), b"original");
}

#[test]
fn appimage_still_queues_and_consumes_an_approved_offer() {
    for package in ["JunimoBOX-x86_64.AppImage", "JunimoBOX-aarch64.AppImage"] {
        let (_root, mut store, _, mut release) = fixture();
        store.package = package;
        release.asset_name = package.into();
        release.asset_url =
            format!("https://github.com/{GITHUB_REPO}/releases/download/v999.0.0/{package}");
        let consent = store.enroll(release.channel).unwrap();
        let settings = Automatic::from_store(Some(store.clone()), release.channel, true);
        assert!(settings.supported() && settings.enabled(release.channel));
        store
            .stage(consent, &release, fixture_bytes, |_, _| true)
            .unwrap();
        assert!(matches!(
            start_session(&store, true, |_| try_pending(
                &store,
                |_| true,
                |_| Some(UpdateCheckEvent::UpdateAvailable(release.clone())),
                |path, _, _| fs::read(path).unwrap() == BYTES,
            )),
            Startup::HandedOff
        ));
    }
}
