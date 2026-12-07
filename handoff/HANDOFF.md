# JunimoBox — Complete Agent Handoff Specification (v3.8.0)

## 1. Project Overview
- **Product Name**: **JunimoBox**（祝尼魔 BOX — 星露谷物语助手）
- **Tech Stack**:
  - **Primary Native App**: Rust (`edition = 2021`, `eframe`/`egui` 0.31, `ureq`, `zip`, `json5`, `rfd`, `image`, `serde`) + embedded C# SMAPI helper mods (`gmcm_bridge/`, `embedded_mods/Profiler/`, `embedded_mods/DebugMode/`).
  - **Secondary Built-in Minimal Theme (`themes/minimal-shadcn/`)**: React 18 + TypeScript + Vite + Tailwind CSS + **shadcn/ui** (`@radix-ui/*`, `lucide-react`, `components.json`), served via zero-Electron standard-library HTTP bridge (`src/theme_bridge.rs`) — both native Rust/egui UI and React shadcn/ui UI coexist cleanly.
- **Performance Profile (`Cargo.toml`)**: Rust maximum-performance release profile:
  - `opt-level = 3`, `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `strip = "symbols"`.
- **Target Platforms**:
  1. **macOS (Apple Silicon `aarch64-apple-darwin`)** — primary dev machine: MacBook Air M2 (8GB RAM), uses external SSDs (`/Volumes/*`) for Steam games.
  2. **Windows (`x86_64-pc-windows-msvc`)** — 1:1 UI parity with macOS, with every macOS-only OS mechanism natively rewritten for Windows (zero forced compatibility).

---

## 2. Complete Chronological User Requirements

### Core Mod Management, Storage & Virtual File Tree (v1.0–v3.4)
1. **Central Mod Library + Zero-Copy Profile Isolation**:
   - Store all Mods in a central library (`~/.junimobox/library` on macOS, `%APPDATA%\JunimoBox\library` on Windows, or portable `JunimoBoxData/`).
   - Materialize per-save/per-profile isolated `Mods/` directories via **Unix symlinks** on macOS and **NTFS Directory Junctions (`mklink /J`, zero admin required)** on Windows; pass via SMAPI `--mods-path` and `SMAPI_MODS_PATH`.
   - Support multiple Mod Libraries, multiple Steam/GOG/Xbox/Standalone game directories (including external SSDs), and multiple extra save directories.
2. **File-Level Virtual File Tree — VFS Beta (`src/vfs.rs`, opt-in in Settings)**:
   - Clean-room cross-platform alternative inspired conceptually by Mod Organizer 2 (ZERO GPL code, ZERO DLL injection; SIP-safe on macOS, zero antivirus false positives on Windows).
   - Priority-ordered in-memory virtual file tree + zero-copy file projection (`hard_link` → file symlink → cross-volume copy fallback) + `.junimobox_vfs_manifest.json` tracking + automatic post-exit Copy-on-Write sync-back of modified `config.json` to owning mods and capture of newly generated runtime files into `profiles/<id>/Overwrite/`.
3. **MOD Library UI & Large-Collection Virtualization**:
   - **3-Row Compact Header** + 4 equal KPI Metro tiles (`Mod 总数` / `已开启` / `异常/冲突` / `可更新`).
   - **Viewport Culling Virtualization (v3.4.1)**: Both Grid Mode and List Mode cull off-screen rows (±320px), keeping 500–2,000+ Mod Collections locked at 60fps; Nexus cover thumbnails are fetched lazily only for visible rows and GPU texture caches are strictly capped (`thumb_textures <= 96`, `wiki.textures <= 48`, `smart_alerts <= 300`).
   - **Hide SMAPI Built-in Mods**, **Discreet System Framework Drawer**, **Merged Chinese Translations**, **Inline Horizontal Dependency Flowchart**, **Content Patcher Skin Preview**, and **Streaming `content.json` Conflict Scanner** (auto-switches to streaming line scan for >4 MB expansion `content.json` files).
4. **Import, Nexus Mods, Vortex (`nxm://`) & Bilingual Translation**:
   - Unified「添加」modal, dedicated macOS `JunimoBoxNxmHandler.app` AppleEvent helper (main `assets/Info.plist` MUST NOT declare `nxm`), Windows `HKCU\Software\Classes\nxm` + Win32 named mutex.
   - Optional Google → Microsoft Edge Translator fallback retaining original English text in warm brown (`#8A6038`).

### Onboarding, Silent Environment Check, SMAPI & Essential Base Mods (v3.8.0)
5. **Mandatory 5-Step Onboarding Wizard** (supports importing an existing JunimoBox `config.json` backup):
   - Step 1: Game & multi-save directory detection/addition (re-triggers silent env check on game path change).
   - Step 2: SMAPI auto-detection + 1-click silent install/update.
   - Step 3: Essential Base Framework Mods Auto-Installer (`Content Patcher`, `SpaceCore`, `FTM`, `AT`, `FS`, `MFM`, `Custom Companions`, `MEEP`).
   - Step 4: Backup tier + Nexus API Key & NXM registration.
   - Step 5 (**v3.5.0「5. 性能体检」** — `src/env_check.rs`): Background silent hardware & external drive check (CPU cores, RAM, external USB/Thunderbolt protocol & negotiated link speed via macOS `diskutil` + `system_profiler SPUSBDataType` / Windows `Get-Disk`, `sync_all()` physical write speed probe, POSIX `df -P -k` free space). Zero interruption when healthy; displays「你的电脑性能没有问题」when clean, or prioritized bottlenecks + optimization advice when issues exist.

### Built-in Stardew Valley Wiki, Dual-Engine Theme System & SMAPI Shortlink (v3.3–v3.5)
6. **Built-in Lightweight Stardew Valley Wiki Reader (`src/wiki.rs`, Sidebar「百科」)**:
   - Zero Electron / zero embedded browser engine: queries MediaWiki Action API directly (`zh.stardewvalleywiki.com/mediawiki/api.php` default + 1-click switch to `stardewvalleywiki.com/mediawiki/api.php` via `langlinks`).
   - Pure-Rust HTML → rich-text AST parser (Infobox, TOC, headings, bold/italic/code, clickable internal links, lists, quotes, native tables, images) + persistent 7-day local disk cache (`~/.junimobox/wiki_cache/`).
7. **Dual-Engine Theme System + React shadcn/ui Minimal Theme + Theme Standard v1.0**:
   - **Default Theme (`stardew-native`)**: Always opens on launch in native Rust + egui Stardew Valley pixel theme.
   - **Built-in Minimal Theme (`minimal-shadcn`, `themes/minimal-shadcn/`)**: Strips all Stardew elements while preserving 1:1 layout parity; built strictly with React 18 + Tailwind + **shadcn/ui** components (`Button`, `Card`, `Badge`, `Input`, `Switch`, `Tabs`, `Separator`, `Progress`, `ScrollArea`, `Table`), served by zero-Electron stdlib HTTP bridge (`src/theme_bridge.rs` with full `Content-Length` TCP loop + socket timeouts).
   - **Open Theme Standard v1.0 (`src/theme_registry.rs`, `docs/THEME_STANDARD.md`)**: Supports both `native-egui` (live JSON color/radius token packs) and `web-bridge` (arbitrary Web/React bundles) installable via `.zip` or folder in Settings.
8. **SMAPI Log One-Click Shortlink (`src/smapi_shortlink.rs`)**:
   - Auto-locates local `SMAPI-crash.txt` / `SMAPI-latest.txt` (with bounded 12 MB tail reader for huge crash logs + live console fallback), uploads directly via `POST https://smapi.io/log` (`redirects(0)`), extracts `https://smapi.io/log/<id>`, copies to clipboard, and opens on demand.

### Home Dashboard, Live Runtime, GMCM, Profiler, Co-op, Backup & Self-Update
9. **Home Asymmetric Metro Dashboard**, **Embedded GMCM Bridge** (`127.0.0.1:24649`), **Auto-Switch English IME**, **Visual Mod Profiler** (MIT `SinZ.Profiler`), **Debug Mode** (MIT `Pathoschild.DebugMode`), **Clean-Room P2P Co-op + Mod Sync (`JBMD`/`JBMA`)**, **Streaming `io::copy` Save/Mod-Data Backups**, **Skeuomorphic God Editor**, **Overwrite Self-Update**, and **Open-Source Licenses**.

---

## 3. Source Code Map (`junimobox/src/` & `themes/`)
- `src/main.rs` — Entry point, `nxm://` CLI arg & Windows single-instance handoff, `eframe` window setup.
- `src/app.rs` — Main `JunimoApp` state machine, all 8 views (`Home`, `Mods`, `Presets`, `P2p`, `Backup`, `Editor`, `Wiki`, `Guide`), 5-step onboarding, viewport-culled MOD library, zero `.unwrap()`.
- `src/wiki.rs` — Pure-Rust MediaWiki API client, HTML→AST parser, local disk cache, capped GPU image loader.
- `src/theme_registry.rs` & `src/theme_bridge.rs` — Theme Standard v1.0 manifest validator, `.zip`/folder installer, stdlib HTTP bridge (`/api/v1/*`) with full TCP body framing & timeouts.
- `src/smapi_shortlink.rs` — Cross-platform SMAPI log locator, 12 MB tail reader, direct `smapi.io/log` shortlink uploader.
- `src/vfs.rs` — Clean-room file-level VFS (Beta) builder, zero-copy hardlink/symlink projector, Overwrite exit sync-back, safe non-following directory cleaner.
- `src/env_check.rs` — Silent hardware, external USB/Thunderbolt link speed, `sync_all()` I/O probe, and POSIX `df -P -k` free-space checker.
- `src/theme.rs`, `src/pixel_icons.rs`, `src/macos_menu.rs`, `src/mods.rs`, `src/profiles.rs`, `src/config.rs`, `src/smapi.rs`, `src/smapi_log.rs`, `src/gmcm.rs`, `src/profiler_debug.rs`, `src/perf.rs`, `src/p2p.rs`, `src/nexus.rs`, `src/nexus_thumbs.rs`, `src/updates.rs`, `src/translate.rs`, `src/backup.rs`, `src/editor.rs`, `src/presets.rs`, `src/cp_preview.rs`, `src/diagnostics.rs`, `src/self_update.rs`.
- `themes/minimal-shadcn/` — Complete React 18 + Vite + TypeScript + Tailwind + shadcn/ui minimal theme source & prebuilt `dist/`.
- `docs/THEME_STANDARD.md` — Open Theme Standard v1.0 specification.
- `assets/Info.plist` — Valid macOS bundle Info.plist (v3.8.0, zero `nxm` declaration).
- `build_macos.command`, `scripts/package_macos.sh`, `scripts/package_windows.ps1` — One-click macOS `.app`/`.dmg` and Windows `.exe`/`.zip` packaging scripts.

---

## 4. Build & Packaging Commands
- **macOS (Apple Silicon / Intel `.app` & `.dmg`)**:
  ```zsh
  chmod +x build_macos.command scripts/package_macos.sh && ./build_macos.command
  ```
- **Windows (PowerShell Max-Perf Release + Portable ZIP)**:
  ```powershell
  .\scripts\package_windows.ps1
  ```
- **GitHub Actions CI**: `.github/workflows/release-all.yml` builds both `macos-14` (`.dmg`) and `windows-latest` (`.zip`/`.exe`).

### Unified Companion Mod, Real-Time Floating Dashboard & UpdateTicked God Editor (v3.8.0)
10. **Unified Single-Channel Companion Mod (`companion_mod/`, `src/companion.rs`)**:
    - Single SMAPI mod (`JunimoBox.Companion`) installed directly into `<game_dir>/Mods/JunimoBox.Companion` (with automatic zero-copy profile link on launch and conflict-free GMCM UniqueID auto-negotiation).
    - Explained clearly in Onboarding Step 2, hidden from MOD Library (`is_smapi_builtin_mod`), and controlled exclusively in「系统设置」.
    - Single local Keep-Alive HTTP gateway (`http://127.0.0.1:24649/v1/*` + loopback Push receiver) unifying GMCM takeover, live state telemetry, in-game floating HUD (`F7`), screenshot capture (`/v1/screenshot`), and `GameLoop.UpdateTicked` real-time commands.
    - **Strict Performance Split**: C# Companion Mod performs zero business logic (raw Stardew API reads + lock-free `Volatile.Read` pre-serialized UTF-8 snapshot + `304 Not Modified`); all analytics, Chinese localization, bundle grouping, NPC sorting, and save-mtime caching execute in pure Rust.
11. **Real-Time & Save-MTIME Cached Dashboard (`ActiveView::Dashboard`)**:
    - Tracks daily luck, today/tomorrow/Ginger Island weather, shipping bin revenue estimate, farm todos (crops, machines, animals), Community Center bundles & missing items, NPC friendships/birthdays, and active quests; supports always-on-top floating window mode + in-game HUD toggle.
    - Persists snapshots to `~/.junimobox/companion_cache/` keyed by save folder and validated against save file `mtime` — when the save file hasn't changed, offline dashboards open instantly without launching the game.
12. **Real-Time God Editor (`GameLoop.UpdateTicked`)**:
    - Automatically switches to live mode when a save is loaded, applying gold, skills (with XP sync), max stamina/health, vital refill, backpack size, time jump/freeze, Qi gems, and tomorrow weather on the very next `UpdateTicked` frame, while keeping offline XML editing seamlessly available when the game is closed.
