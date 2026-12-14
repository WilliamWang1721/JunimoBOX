# Security & Audit Guide / 安全审计导览

JunimoBOX is a Stardew Valley mod manager (~76k lines of Rust, plus a C# companion mod and a small Go helper). Nobody reads that much code, so this page is an **audit index**: where the network egress is, what listens locally, where secrets live, and what is off by default. A Rust/C# developer can spot-check every claim below in about 5 minutes with the commands at the end.

本页是一张**审计索引**：网络出口在哪、本地监听什么、凭证存在哪、什么默认关闭。每条声明都可以用文末的命令在 5 分钟内抽查。

> Everything here is checked against the source at the time of writing. CI fails if a new outbound host appears in `src/` without being listed here (`scripts/audit_security_md.py`), and a unit test pins the opt-in defaults (`config::opt_in_defaults_tests`).

## 1. Verify your download / 校验下载

Release files are built by GitHub Actions from this repository and carry a GitHub-signed build provenance attestation. Each release also ships `SHA256SUMS.txt`, and the Nexus page uses the same files.

```
gh attestation verify <file> --repo WilliamWang1721/JunimoBOX
scripts/verify_release.sh <tag> <file>...     # sha256 vs. the release + attestation
```

**Unattended updates.** On opt-in, the app checks the selected channel using the GitHub API over verified HTTPS. A complete matching GitHub SHA-256 is mandatory before queuing an official package. It checks the channel, version, current authenticated metadata and the local file again on the next ordinary launch, before any game starts. Offline, unknown process status or a running game defers installation. The per-user .junimobox-updates directory (under LocalAppData on Windows and home elsewhere) stores local approval and a disposable cache, separately from synced settings. Disabling automatic updates or changing channels revokes that approval. A failed installation is not repeatedly launched.

Unattended updates are for a personal installation used by a single desktop account. App sessions are tracked per account, not across multiple users of a shared installation. On Windows and Linux a single writer guards the swap. The replacement must take a live application lease, consume a one-time launch challenge for the expected package and version, and acknowledge a completed UI frame within 45 seconds. A live process alone never commits the update. If startup fails, the updater restores the previous files only after confirming the new process stopped and no app is using those files. If that cannot be confirmed, it retains the recovery copies. Linux unattended updates are limited to AppImage installations with atomic same-volume exchange support. A TAR installation can span shared directories without a file-ownership manifest, so it retains manual updates and optional checks. Older pending TAR offers are never installed automatically; interrupted transactions are still guarded. Before changing installed files, an exclusive .junimobox-recovery-* marker is flushed beside that executable. Only confirmed commit or full rollback removes it. An interrupted transaction blocks ordinary launches and deep links even if the download cache disappears. Keep the original folder (including hidden recovery copies and portable data) and install a complete package in a separate folder; never use marker contents as a restore command.

The client trusts GitHub's release metadata and TLS, not a checksum supplied by the cache. This is **not** independent publisher signature or Sigstore verification. The official release workflow checks build attestations separately; see the manual verification commands above. On macOS the automatic installer also checks the mounted app's ad-hoc code-signing seal, not a Developer ID identity.

## 2. No telemetry / 不收集遥测

There is no analytics, crash-reporting, or usage-tracking code, and no account system. `Cargo.toml` has no telemetry dependency; the only HTTP client is `ureq` (plus a `curl` child process for user-configured WebDAV sync). Every outbound request is in the table below. Search for `telemetry|analytics|sentry` in `src/`: the hits are local CPU/RAM readouts and the name of the companion mod's local game-state snapshots.

## 3. Network egress index / 网络出口索引

All HTTP goes through `ureq` in these files. Hosts are literals in the source unless noted. "Trigger" says what causes the request.

| File | Hosts | What is sent / received | Trigger |
|---|---|---|---|
| `src/nexus.rs` | `api.nexusmods.com`, `www.nexusmods.com`, `api.github.com` | Your Nexus API key (header) to validate / list files / get download links; GitHub "latest release" lookups for mods that distribute on GitHub. Download URLs come from the Nexus API or a link you paste. | You use Nexus features / paste a link |
| `src/nexus_thumbs.rs` | `api.nexusmods.com`, `staticdelivery.nexusmods.com` | Visible Mod IDs and your key to the API only; official Stardew cover path to the image host. No redirects. | Only in Gallery view on cache miss, with a configured Nexus key |
| `src/collections.rs` | `api.nexusmods.com`, `next.nexusmods.com`, `www.nexusmods.com` | Collection GraphQL / file lists | You open or import a collection |
| src/self_update.rs, src/self_update/automatic.rs | api.github.com; github.com; release-assets.githubusercontent.com, objects.githubusercontent.com | App release metadata; requested platform package. Unattended downloads allow only the official release URL and one HTTPS GitHub CDN redirect under this repository ID. | Startup check (default on) or manual check. Automatic downloads and next-launch installs are a separate, per-installation and per-channel opt-in (default off). |
| `src/app/game_care.rs` | `api.steampowered.com`; external browser links to `help.steampowered.com` / `support.gog.com` | Fixed public Stardew Valley announcement query (app 413150); no local files, versions, IDs, credentials or paths sent | Manual check or separate startup opt-in (default off), only for recognized Steam stable installs with version evidence. Platform help opens on click only. |
| `src/smapi.rs` | `api.github.com` (Pathoschild/SMAPI latest release) | SMAPI release metadata and installer | Startup, or you click install |
| `src/updates.rs` | `smapi.io` | The same batch query SMAPI itself makes: your mods' unique IDs and installed versions (+ game/SMAPI version) to get update info | Startup and on reload / "check updates" |
| `src/compat_db.rs` | `raw.githubusercontent.com` | Downloads the public SMAPI compatibility list; nothing about you is sent | Every `compat_sync_interval_hours` (default 24h; 0 disables) |
| `src/smapi_log.rs`, `src/smapi_shortlink.rs` | `smapi.io` (`www.smapi.io` links are normalised to it) | Downloads a `smapi.io/log/<id>` log you ask to open. JunimoBOX never uploads logs | You open a smapi.io log link |
| `src/wiki.rs`, `src/wiki_webview.rs` | `stardewvalleywiki.com`, `zh.stardewvalleywiki.com`, `stardewvalley.fandom.com`, `stardewvalleyexpanded.wiki.gg`, `ridgesidevillage.wiki.gg`, `stardewmodding.wiki.gg`, `wiki.biligame.com`, `patchwiki.biligame.com` and wikis you add yourself | Page / image requests. SVE and Ridgeside are opt-in. Image hosts are checked against this allow-list (`is_allowed_wiki_image_url`, with tests for look-alike domains). Optional proxy URL setting | You browse the wiki tab |
| `src/translate.rs` | `translate.googleapis.com`, `api-edge.cognitive.microsofttranslator.com`, `edge.microsoft.com` | Public Mod names (`auto_translate_zh`) and static settings labels (`auto_translate_mod_labels`); no settings values, paths, or IDs. The same client also translates public release notes. | Mod names and settings have separate opt-ins (both off by default); a library scan or active game can warm the cache. Release notes are independent. |
| `src/cloud_sync.rs` | A WebDAV/FTP/SMB target **you** configure (e.g. `dav.jianguoyun.com`); iCloud/OneDrive/Drive modes only copy into the local sync folder | Save / mod / config archives via a `curl` child process; credentials go through `curl -K -` on stdin, not argv | You press sync |
| `src/p2p.rs`, `src/p2p/stun.rs` | `stun.l.google.com:19302`, `stun.cloudflare.com:3478` (UDP) plus session fallbacks `stun1.l.google.com:19302`, `stun2.l.google.com:19302` and the peer you connect to | DNS and up to two 20-byte STUN requests per server on the room socket, with a six-second discovery deadline. Fallbacks only if fewer than two independent responses; late DNS results discarded. Encrypted peer traffic | When you start a co-op session in STUN/P2P mode |
| `src/p2p/preflight.rs`, `src/p2p/stun.rs` | `stun.l.google.com:19302`, `stun.cloudflare.com:3478` (UDP) | DNS and up to two 20-byte STUN binding requests per provider. Providers see your public address; no peer contact, room data, mods or saves. No mapped address persisted. | Manual retest or explicit startup opt-in only. Default co-op precheck uses local socket bind and OS route selection only (no DNS or payload). |
| `src/p2p/candidates.rs` | Only addresses supplied in a direct room invite: up to two public IPv4 mappings and one private host on the same /24 with a matching public mapping | A room code contains the public mappings, a LAN hint (not confidential), ephemeral public key and invitation secret. Share privately. Each attempt sends up to five small authenticated UDP probes per path on the room socket within five seconds; no names or Mod data in probes. Only one verified path proceeds to the normal encrypted handshake and admission. | Explicit Join; up to two silent retries of the same invite before verification. Legacy codes still work; the host can explicitly copy one for older clients, without the path proof or room-key pin. No automatic downgrade or relay. |
| `src/tailscale.rs`, `tsnet_helper/` | Tailscale's control plane / peers, handled by the Tailscale client | Tailscale login and tunnel traffic. Uses the system Tailscale CLI or the embedded `tsnet` sidecar (BSD-3-Clause `tailscale.com/tsnet`) | Only when you pick the Tailscale transport and sign in |

Not network egress, but listed so nothing is a surprise: `src/live_photo.rs` and `src/fomod.rs` mention `ns.adobe.com` / `www.w3.org` only as XML namespace strings.

## 4. Local listeners / 本地监听

| Port | Owner | Bound to | Purpose | When |
|---|---|---|---|---|
| `24649` (TCP) | Companion Mod (`companion_mod/ModEntry.cs`, `HttpListener`) | `127.0.0.1` only | Game state, commands and screenshots between the game and JunimoBOX | Only while the game runs **and** the Companion Mod is installed |
| ephemeral (TCP) | `src/companion.rs` | `127.0.0.1:0` | Receives state pushes from the companion mod. The mod only accepts a loopback push URL (`invalid loopback pushUrl` check). Opened by the companion client at app start; unreachable from the network | While JunimoBOX runs |
| ephemeral (TCP) | `src/theme_bridge.rs` | `127.0.0.1:0` | Local theme editor bridge. Origin check rejects look-alikes such as `127.0.0.1.evil.com` (unit-tested) | While a web theme / theme editor bridge is running (started on demand) |
| ephemeral (TCP) | `src/wiki_webview.rs` | `127.0.0.1` | Chromium remote-debugging port for the embedded wiki view | While the wiki webview is open |
| `24650` (UDP, ephemeral fallback) | `src/app/coop_friends.rs`, `src/p2p.rs` | `0.0.0.0` | Passive invitation socket. Can reply to a saved friend's matching challenge. Legacy signaling is gated to co-op view or session. | App running after onboarding, independent of preflight |
| `24648` (UDP) | `src/p2p.rs` (`LanRoomScanner`) | `0.0.0.0` | Listens for LAN room beacons so the Co-op page can list nearby rooms. The search lasts at most 15 seconds | Explicit LAN search |
| UDP ephemeral | `src/p2p/preflight.rs` | `0.0.0.0` | Disposable IPv4 socket; no peer listener. Online checks have a six-second result deadline; system DNS may finish later. | Startup, manual retest or local refresh of a stale result on the route screen |
| UDP ephemeral | `src/p2p.rs` | `0.0.0.0` | LAN / P2P co-op endpoint. Payloads use X25519 + ChaCha20-Poly1305 (`src/coop_crypto.rs`) | Only during a co-op session you started |
| `24643` (UDP) | `src/p2p.rs` | `127.0.0.1` | Local proxy port the game joins on the guest side | Only during a co-op session |

The non-loopback UDP sockets above are scoped to a check, search, invitation service or session. Everything else is bound to `127.0.0.1`.

## 5. Opt-in components / 默认关闭的高敏组件

Pinned by the unit test `config::opt_in_defaults_tests`.

| Component | Default | How it is enabled |
|---|---|---|
| Companion Mod (injected into the game's Mods folder, local gateway) | **Off** | The helper switch in onboarding, or the Companion toggle in settings |
| Companion Live Photo | **Off** | Settings, after the companion is on |
| God mode / live editor | **Off** | Settings |
| Debug mode | **Off** | Settings |
| Mod name and setting label translation (Google/Microsoft; separate switches) | **Off** | Settings |
| Online P2P startup check | **Off** | Host route selection checkbox; preference stored separately in `coop-online-preflight` in app support storage |
| P2P / LAN co-op, Tailscale / tsnet | Not started | You start a session on the Co-op page |
| Cloud sync (WebDAV etc.) | Runs only on button press | You configure a target and press sync |

Default-on, read-only metadata calls (disclosed in §3): app update check (toggle: "check updates on launch"), SMAPI release check, batch mod update query to `smapi.io`, compatibility list sync (interval setting). Nexus cover requests require selecting Gallery view.

A no-co-op, no-companion "Core/Lite" build (compile-time feature flags) is a good idea but not shipped yet; until then every component above can be left unused.

## 6. Where secrets live / 凭证存放位置

| Secret | Location | Notes |
|---|---|---|
| Nexus API key | `config.json` in the app data dir (`AppConfig::data_root_dir()`, `src/config.rs`), plain text | Written with owner-only permissions (0600) on macOS/Linux. Sent only to the Nexus hosts in §3 |
| WebDAV username / password | Same `config.json` | Passed to `curl` over stdin (`-K -`), never on the command line |
| Tailscale login state | `tsnet_state/` in the app data dir (embedded sidecar) or the system Tailscale client | Managed by Tailscale code |
| Co-op session keys | Memory, per session (`src/coop_crypto.rs`) | Not written to disk |

There is no OS keychain integration yet; the app data dir should be treated as sensitive. Portable mode keeps everything beside the executable.

## 7. Spot-check recipes / 5 分钟抽查

```bash
# every URL literal outside tests (compare against §3)
grep -rnoE 'https?://[A-Za-z0-9._-]+' src | grep -v -E 'example|evil|localhost|127\.0\.0\.1|w3\.org|ns\.(adobe|google)'

# every network client / socket
grep -rnE 'ureq::|TcpListener::bind|UdpSocket::bind|TcpStream::connect|Command::new\("curl"' src

# every process spawn
grep -rn 'Command::new' src

# the companion's listener (must be 127.0.0.1)
grep -n 'Prefixes.Add\|GatewayPort' companion_mod/ModEntry.cs

# secrets
grep -rn 'nexus_api_key\|cloud_sync.password' src
```

Updater trust boundary: `src/self_update.rs` (host check `https://github.com/`, SHA-256 comparison). VFS / archive extraction path safety: `src/vfs.rs`, `src/mods.rs`, `src/xnb.rs`. Local protocol hardening: `src/coop_crypto.rs`, `src/theme_bridge.rs`.

If you review any of this and want to say so publicly, a short "I checked network + injection layer, it is clean" note on the Nexus page or the GitHub issue tracker is very welcome; so are corrections.

## 8. Reporting a vulnerability / 漏洞报告

Please use GitHub's private vulnerability reporting on this repository (Security → Report a vulnerability) rather than a public issue. Include the version, platform, and reproduction steps. Reports are acknowledged as soon as possible; fixes ship in the next release and are credited if you wish.
