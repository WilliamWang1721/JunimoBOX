# JunimoBox — Unit Test Suite Inventory & Verification Report (v3.8.0)

All **32 Rust unit tests** were executed on `junimobox v3.8.0` via `cargo test --offline` and **32/32 PASSED (0 failed, 0 ignored)** in `0.01s`.
The React + shadcn/ui minimal theme (`themes/minimal-shadcn/`) passed `tsc -b && vite build` with **0 errors** (`dist/` bundle ~84 kB gzipped).

## Test Inventory

| # | Test Name | Source File | Verified Behavior | Status |
|---|---|---|---|---|
| 1 | `backup::tests::backs_up_prunes_and_restores_saves` | `src/backup.rs` | Creates timestamped streaming `io::copy` save snapshots, prunes old backups beyond `max_keep`, and restores saves cleanly | PASS |
| 2 | `backup::tests::backs_up_and_restores_mod_data_configs_without_assets` | `src/backup.rs` | Backs up and restores Mod `config.json`/data files independently without copying heavy image/asset files | PASS |
| 3 | `editor::tests::edits_stardew_save_xml_money_and_skills_safely` | `src/editor.rs` | Safely parses and modifies Stardew Valley XML save fields (money, skills) | PASS |
| 4 | `env_check::tests::env_check_runs_silently_and_cleans_probe_file` | `src/env_check.rs` | Runs silent CPU/RAM/storage/I/O probe and verifies `.junimobox_io_probe.tmp` is deleted immediately | PASS |
| 5 | `gmcm::tests::deserializes_live_gmcm_mod_schema_json` | `src/gmcm.rs` | Deserializes live GMCM bridge HTTP IPC JSON schema (`GmcmModSchema` & `GmcmOption`) | PASS |
| 6 | `mods::tests::parses_json5_manifest_and_nexus_update_key` | `src/mods.rs` | Parses JSON5 `manifest.json` (comments + trailing commas) and extracts `Nexus:<id>` update key | PASS |
| 7 | `mods::tests::imports_mod_folder_recursively_skipping_macos_junk` | `src/mods.rs` | Recursively imports Mod folders while skipping `.DS_Store` and `__MACOSX` artifacts | PASS |
| 8 | `mods::tests::detects_content_patcher_conflict_and_dependency_chain` | `src/mods.rs` | Detects Content Patcher `Target` overwrite conflicts and computes upstream/downstream dependency chains | PASS |
| 9 | `nexus::tests::parses_nexus_nxm_url_with_key_and_expires` | `src/nexus.rs` | Parses `nxm://stardewvalley/mods/<id>/files/<fid>?key=...&expires=...` Vortex links | PASS |
| 10 | `nexus::tests::parses_nexus_ids_and_github_repos` | `src/nexus.rs` | Parses raw Nexus IDs (`1915`, `#1915`, `Nexus:1915`) and GitHub `owner/repo` / release URLs | PASS |
| 11 | `nexus::tests::parses_nexus_web_page_url` | `src/nexus.rs` | Extracts Nexus Mod ID from full `nexusmods.com/stardewvalley/mods/<id>` web URLs | PASS |
| 12 | `nexus::tests::maps_common_prerequisites_to_nexus_id` | `src/nexus.rs` | Resolves known prerequisite framework names/UniqueIDs to verified Nexus IDs | PASS |
| 13 | `p2p::tests::encodes_and_decodes_p2p_share_code` | `src/p2p.rs` | Round-trips `JBOXCOOP:` share codes and raw `IP:Port` addresses | PASS |
| 14 | `p2p::tests::parses_rfc5389_xor_mapped_address` | `src/p2p.rs` | Decodes RFC 5389 STUN `XOR-MAPPED-ADDRESS` responses | PASS |
| 15 | `presets::tests::roundtrips_preset_share_code` | `src/presets.rs` | Encodes and decodes `JUNIMO_PRESET_V1:` compressed Base64 Mod Preset share codes | PASS |
| 16 | `profiles::tests::isolates_profiles_via_zero_copy_symlinks` | `src/profiles.rs` | Materializes isolated profile `Mods/` via zero-copy symlinks without mutating central library | PASS |
| 17 | `smapi_log::tests::tracks_active_and_skipped_mods_and_generates_autofix` | `src/smapi_log.rs` | Parses SMAPI console stream for loaded/skipped mods and generates localized Chinese alerts + 1-click auto-fix | PASS |
| 18 | `smapi_log::tests::parses_mod_update_list_with_nexus_id` | `src/smapi_log.rs` | Extracts updatable Mods and Nexus IDs from SMAPI update summary logs | PASS |
| 19 | `smapi_shortlink::tests::normalizes_smapi_shortlink_variants` | `src/smapi_shortlink.rs` | Validates and normalizes `smapi.io/log/<id>` redirects while rejecting invalid hosts/paths | PASS |
| 20 | `smapi_shortlink::tests::bounded_log_tail_reads_safely` | `src/smapi_shortlink.rs` | Reads bounded tail of oversized SMAPI logs without OOM | PASS |
| 21 | `theme_registry::tests::default_theme_is_stardew_native` | `src/theme_registry.rs` | Verifies `stardew-native` is default and `minimal-shadcn` is registered as `web-bridge` | PASS |
| 22 | `theme_registry::tests::validates_theme_manifest_rules` | `src/theme_registry.rs` | Validates Theme Standard v1.0 schema rules and rejects path traversal IDs | PASS |
| 23 | `vfs::tests::vfs_projects_files_and_syncs_overwrite_safely` | `src/vfs.rs` | Projects file-level VFS, writes modified `config.json` back to owning mod, and collects new runtime files into `Overwrite/` | PASS |
| 25 | `companion::tests::computes_derived_dashboard_analytics_in_rust` | `src/companion.rs` | Pure-Rust derived analytics for luck tiers, weather, calendar, bundle room grouping, missing items, and birthday-first NPC sorting | PASS |
| 26 | `companion::tests::caches_telemetry_and_validates_save_mtime_offline` | `src/companion.rs` | Persists telemetry cache and validates offline freshness against save XML `mtime` | PASS |
| 32 | `i18n::tests::switches_between_zh_hans_zh_hant_and_english` | `src/i18n.rs` | Verifies instant i18n switching across Simplified Chinese, Traditional Chinese, and English | PASS |
| 31 | `backup::tests::rolls_back_stardew_save_to_yesterday_old_snapshot` | `src/backup.rs` | Detects native `_old` yesterday save and safely rolls back with pre-rollback snapshot protection | PASS |
| 30 | `checkup::tests::parses_save_xml_for_checkup_perfection_and_grandpa` | `src/checkup.rs` | Parses local Stardew save XML for 100% Perfection Tracker, Grandpa's Evaluation (21 pts), and Battery/Keg calculators | PASS |
| 29 | `app_log::tests::records_errors_and_exports_developer_bundle` | `src/app_log.rs` | Records app errors/recoveries into ring buffer & disk log and supports developer bundle export | PASS |
| 28 | `diagnostics::tests::matches_wiki_403_and_other_preset_bug_solutions` | `src/diagnostics.rs` | Matches Wiki 403, Companion 24649, and other errors to structured visual step-flow solutions | PASS |
| 27 | `companion::tests::installs_and_uninstalls_companion_mod_directly_in_game_dir` | `src/companion.rs` | Installs/uninstalls `JunimoBox.Companion` directly in `<game_dir>/Mods` with conflict-free GMCM UniqueID auto-detection | PASS |
| 24 | `wiki::tests::parses_mediawiki_infobox_headings_links_and_tables` | `src/wiki.rs` | Parses MediaWiki HTML into Infobox, headings, internal links, lists, images, and tables | PASS |

## Recommended Manual QA on Target Hardware
- **macOS (Apple Silicon M2)**:
  1. Run `./build_macos.command` and verify `dist/JunimoBox.app` and `dist/JunimoBox-arm64.dmg` launch cleanly.
  2. Verify Onboarding Step 5「性能体检」on both internal SSD and external `/Volumes/*` SSD (including volume names with spaces).
  3. Verify Sidebar「百科」loads Chinese Wiki via MediaWiki API and switches cleanly to English via `langlinks`.
  4. Verify Settings「外观与主题」defaults to Stardew Native and switches smoothly to React + shadcn/ui「简约主题」and back.
  5. Verify Home「生成日志短链」uploads `SMAPI-latest.txt` to `smapi.io/log` and copies the shortlink.
- **Windows 10/11 (x64)**:
  1. Run `.\scripts\package_windows.ps1` and verify `JunimoBox.exe` bundles `themes\minimal-shadcn\dist` and launches without console window.
  2. Verify NTFS Junction profile isolation (`mklink /J`) and VFS Beta hardlink projection + Overwrite sync-back.
  3. Verify PowerShell `Get-Disk` external drive detection and `Win32_ComputerSystem` RAM check in Onboarding Step 5.
