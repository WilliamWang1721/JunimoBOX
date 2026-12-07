# JunimoBox — Mandatory Engineering, UI/UX & Licensing Rules

Any agent continuing development on JunimoBox MUST strictly follow these rules:

## 1. UI / UX & Visual Design Rules
1. **True Windows Metro Tile Layout**:
   - Every row across all views and modals MUST snap flush to **100% of `available_width()`** with uniform `8px` gutters and **exact equal tile heights within a row**.
   - Asymmetric rows MUST fill 100% width using intentional ratios (`3:2`, `2:3`, `4:1`, `1:4`) — NEVER leave half-empty `1:1` gaps.
   - Always use `metro_tile(ui, width, height, ...)` (which enforces a `top_down` child `UiBuilder` and `set_clip_rect`) — NEVER put `stardew_mod_card` directly inside `ui.horizontal_top` without locking layout direction, or text will squish vertically and overflow right!
2. **Platform-Native Menu Bars**:
   - **macOS**: NEVER render an in-window fake menu bar! Use native macOS system top `NSMenu` (`src/macos_menu.rs`).
   - **Windows**: Render the standard Windows top menu bar (`#[cfg(target_os = "windows")]`) with `Ctrl+` shortcuts.
3. **No System Dialogs for Save Selection / Alerts**:
   - Always use custom Stardew dimmed-backdrop modals with full-width flush inner tiles for save selection (`show_save_picker_modal`), add-mod drag-and-drop (`show_add_mod_popup`), important notices (`important_modal`), essential frameworks (`show_essentials_modal`), and licenses (`show_licenses_modal`).
4. **No Resize White Flash**:
   - Keep `eframe::App::clear_color` returning `DESK_BG.to_normalized_gamma_f32()`.
5. **Typography & Bilingual Translation**:
   - Keep `assets/pixel.ttf` (`fusion-pixel-12px-proportional-zh_hans.ttf`) at font index 0 so Chinese and Latin share an exact baseline.
   - When translation is enabled, ALWAYS keep the original English text visible in a distinct muted accent color (`Color32::from_rgb(138, 96, 56)`) alongside the Chinese translation.
   - Translation MUST automatically fall back from Google Translate to Microsoft Edge Translator for users in mainland China.
6. **Natural, Plain Chinese Naming**:
   - Avoid chuunibyou / overly dramatic AI-sounding labels (e.g., NO "清风护航", "丰收守护", "实时调参").
   - Use plain, game-matched Chinese labels (`轻量` / `标准` / `高频`, `模组设置`, `联机`, `底层前置框架`).
7. **Hide Low-Signal Clutter**:
   - Keep `SaveBackup`, `ConsoleCommands`, and internal bridge/profiler/debug mods hidden from the MOD Library.
   - Keep `ModCategory::Framework` mods inside the discreet collapsed bottom drawer in「MOD 库」.
   - Keep the SMAPI terminal hidden by default on Home (expandable via button).

## 2. Architecture, Performance & Cross-Platform Rules
1. **Rust Maximum Performance**:
   - Keep `[profile.release]` at `opt-level = 3`, `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `strip = "symbols"`.
   - Prefer lean, minimal-necessity (YAGNI) zero-dependency FFI over heavy crates where practical.
2. **Native OS Rewrites Only (No Forced Compatibility)**:
   - Never use `HOME` directly without Windows `%USERPROFILE%` / `%APPDATA%` support (`config::user_home_dir()`).
   - On Windows, use NTFS Junctions (`mklink /J`) + `fs::remove_dir` (NEVER `remove_dir_all` on a junction!), `CREATE_NO_WINDOW` (`0x0800_0000`) on all helper subprocesses, `Unblock-File` instead of `xattr`, `HKCU\Software\Classes\nxm` instead of `lsregister`, and Win32 `LoadKeyboardLayoutW("00000409")` instead of Carbon TIS.
   - On macOS, NEVER declare `nxm` in main `Info.plist` — only `JunimoBoxNxmHandler.app` claims `nxm://`.
3. **Strict Licensing Compliance**:
   - Only embed permissively licensed (MIT / Apache-2.0 / BSD / SIL OFL) third-party code (`GMCM API`, `SinZ.Profiler`, `Pathoschild.DebugMode`, `Fusion Pixel Font`).
   - **NEVER** copy code from GPL-3.0 projects (such as Multiplayer Mod Checker); implement equivalent features cleanly from scratch and keep「开源协议与第三方致谢」updated.

## 3. Terminal Command Delivery Rule
- Whenever giving macOS `zsh` commands to the user, **NEVER include `#` comments** inside pasted `zsh` commands (macOS interactive `zsh` throws `command not found: #` by default). Keep commands clean and single-line/paste-ready.
