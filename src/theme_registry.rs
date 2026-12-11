use crate::config::AppConfig;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const THEME_SCHEMA_VERSION: u32 = 1;
pub const DEFAULT_THEME_ID: &str = "stardew-native";
pub const MINIMAL_SHADCN_THEME_ID: &str = "minimal-shadcn";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ThemeEngine {
    /// Native Rust + egui renderer (uses `native_tokens` for live color/radius/font overrides).
    NativeEgui,
    /// Lightweight local web-bridge renderer (React + shadcn/ui or any user Web theme, zero Electron).
    WebBridge,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NativeThemeTokens {
    pub desk_bg: Option<String>,
    pub panel_bg: Option<String>,
    pub card_bg: Option<String>,
    pub sidebar_bg: Option<String>,
    pub ink_primary: Option<String>,
    pub ink_muted: Option<String>,
    pub accent_primary: Option<String>,
    pub accent_warn: Option<String>,
    pub border_color: Option<String>,
    pub corner_radius: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemeManifest {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    #[serde(default)]
    pub description: String,
    pub engine: ThemeEngine,
    /// For `web-bridge` themes: relative entry directory (e.g. `"dist"`) or HTML file (`"dist/index.html"`).
    #[serde(default)]
    pub entry: Option<String>,
    /// For `native-egui` themes: optional live color/radius token overrides.
    #[serde(default)]
    pub native_tokens: Option<NativeThemeTokens>,
    #[serde(default)]
    pub tags: Vec<String>,
}

fn default_schema_version() -> u32 {
    THEME_SCHEMA_VERSION
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledTheme {
    pub manifest: ThemeManifest,
    pub builtin: bool,
    pub root_dir: Option<PathBuf>,
}

pub fn user_themes_dir() -> PathBuf {
    let dir = AppConfig::data_root_dir().join("themes");
    let _ = fs::create_dir_all(&dir);
    dir
}

/// Locate bundled `themes/minimal-shadcn/dist` next to executable, macOS `.app/Contents/Resources`, or workspace root.
pub fn resolve_builtin_minimal_shadcn_dir() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("themes/minimal-shadcn/dist"));
            candidates.push(dir.join("../Resources/themes/minimal-shadcn/dist"));
            candidates.push(dir.join("../../themes/minimal-shadcn/dist"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("themes/minimal-shadcn/dist"));
    }
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("themes/minimal-shadcn/dist"));
    candidates.into_iter().find(|p| p.join("index.html").is_file())
}

pub fn builtin_themes() -> Vec<InstalledTheme> {
    vec![
        InstalledTheme {
            manifest: ThemeManifest {
                schema_version: THEME_SCHEMA_VERSION,
                id: DEFAULT_THEME_ID.to_string(),
                name: "星露谷主题（默认）".to_string(),
                version: "3.3.0".to_string(),
                author: "JunimoBox".to_string(),
                description: "经典星露谷木纹与羊皮纸像素风，Rust + egui 原生极速渲染。".to_string(),
                engine: ThemeEngine::NativeEgui,
                entry: None,
                native_tokens: None,
                tags: vec!["默认".into(), "星露谷".into(), "Rust 原生".into()],
            },
            builtin: true,
            root_dir: None,
        },
        InstalledTheme {
            manifest: ThemeManifest {
                schema_version: THEME_SCHEMA_VERSION,
                id: MINIMAL_SHADCN_THEME_ID.to_string(),
                name: "简约主题".to_string(),
                version: "3.3.0".to_string(),
                author: "JunimoBox".to_string(),
                description: "去除全部星露谷元素，保持相同布局，基于 React + shadcn/ui 组件构建。".to_string(),
                engine: ThemeEngine::WebBridge,
                entry: Some("dist/index.html".to_string()),
                native_tokens: None,
                tags: vec!["简约".into(), "React".into(), "shadcn/ui".into()],
            },
            builtin: true,
            root_dir: resolve_builtin_minimal_shadcn_dir().and_then(|d| d.parent().map(|p| p.to_path_buf())),
        },
    ]
}

pub fn list_all_themes() -> Vec<InstalledTheme> {
    let mut themes = builtin_themes();
    let dir = user_themes_dir();
    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let manifest_path = path.join("theme.json");
            if !manifest_path.is_file() {
                continue;
            }
            if let Ok(raw) = fs::read_to_string(&manifest_path) {
                if let Ok(manifest) = serde_json::from_str::<ThemeManifest>(&raw) {
                    if validate_manifest(&manifest, Some(&path)).is_ok()
                        && !themes.iter().any(|t| t.manifest.id == manifest.id)
                    {
                        themes.push(InstalledTheme {
                            manifest,
                            builtin: false,
                            root_dir: Some(path),
                        });
                    }
                }
            }
        }
    }
    themes
}

pub fn find_theme(id: &str) -> InstalledTheme {
    let all = list_all_themes();
    all.iter()
        .find(|t| t.manifest.id == id)
        .cloned()
        .unwrap_or_else(|| all[0].clone())
}

pub fn validate_manifest(manifest: &ThemeManifest, theme_root: Option<&Path>) -> Result<(), String> {
    if manifest.schema_version != THEME_SCHEMA_VERSION {
        return Err(format!(
            "不支持的主题标准版本 v{}（当前支持 v{}）",
            manifest.schema_version, THEME_SCHEMA_VERSION
        ));
    }
    if manifest.id.trim().is_empty()
        || !manifest
            .id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("主题 id 只能包含字母、数字、- 和 _".to_string());
    }
    if manifest.name.trim().is_empty() {
        return Err("主题缺少 name 字段".to_string());
    }
    if manifest.engine == ThemeEngine::WebBridge {
        let entry = manifest
            .entry
            .as_deref()
            .ok_or_else(|| "web-bridge 类型主题必须声明 entry 字段（如 dist/index.html）".to_string())?;
        let entry_path = Path::new(entry);
        let mut has_component = false;
        for comp in entry_path.components() {
            if !matches!(comp, std::path::Component::Normal(_)) {
                return Err("主题 entry 路径不合法".to_string());
            }
            has_component = true;
        }
        if !has_component {
            return Err("主题 entry 路径不合法".to_string());
        }
        if let Some(root) = theme_root {
            if !root.join(entry).is_file() {
                return Err(format!("找不到主题入口文件: {entry}"));
            }
        }
    }
    Ok(())
}

/// Install a third-party theme from either a `.zip` package or an unpacked folder containing `theme.json`.
pub fn install_theme_from_path(src: &Path) -> Result<ThemeManifest, String> {
    if src.is_file()
        && src
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("zip"))
            .unwrap_or(false)
    {
        install_theme_from_zip(src)
    } else if src.is_dir() {
        install_theme_from_folder(src)
    } else {
        Err("请选择包含 theme.json 的主题文件夹或 .zip 主题包".to_string())
    }
}

fn install_theme_from_folder(folder: &Path) -> Result<ThemeManifest, String> {
    let manifest_path = folder.join("theme.json");
    if !manifest_path.is_file() {
        return Err("所选目录根部缺少 theme.json 清单文件".to_string());
    }
    let raw = fs::read_to_string(&manifest_path).map_err(|e| format!("读取 theme.json 失败: {e}"))?;
    let manifest: ThemeManifest =
        serde_json::from_str(&raw).map_err(|e| format!("theme.json 格式错误: {e}"))?;

    if manifest.id == DEFAULT_THEME_ID || manifest.id == MINIMAL_SHADCN_THEME_ID {
        return Err(format!("主题 id「{}」为系统保留标识，请更换其他 id", manifest.id));
    }
    validate_manifest(&manifest, Some(folder))?;

    let dest = user_themes_dir().join(&manifest.id);
    if dest.exists() {
        let _ = fs::remove_dir_all(&dest);
    }
    crate::util::copy_dir_recursive(folder, &dest)?;
    Ok(manifest)
}

fn install_theme_from_zip(zip_path: &Path) -> Result<ThemeManifest, String> {
    let file = fs::File::open(zip_path).map_err(|e| format!("打开主题包失败: {e}"))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("解析 zip 主题包失败: {e}"))?;

    let tmp_dir = crate::util::unique_temp_path("junimobox_theme_import", "tmp");
    let _guard = crate::util::TempPathGuard::new(tmp_dir.clone());
    let _ = fs::create_dir_all(&tmp_dir);

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| format!("读取压缩项失败: {e}"))?;
        let Some(rel) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            continue;
        };
        let out_path = tmp_dir.join(rel);
        if entry.is_dir() {
            let _ = fs::create_dir_all(&out_path);
        } else {
            if let Some(parent) = out_path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let mut out_file = fs::File::create(&out_path).map_err(|e| format!("解压文件失败: {e}"))?;
            std::io::copy(&mut entry, &mut out_file).map_err(|e| format!("写入解压文件失败: {e}"))?;
        }
    }

    // Locate theme.json at root or one subdirectory deep
    let theme_root = if tmp_dir.join("theme.json").is_file() {
        tmp_dir.clone()
    } else {
        fs::read_dir(&tmp_dir)
            .ok()
            .and_then(|mut it| {
                it.find_map(|e| {
                    let p = e.ok()?.path();
                    if p.is_dir() && p.join("theme.json").is_file() {
                        Some(p)
                    } else {
                        None
                    }
                })
            })
            .ok_or_else(|| "主题压缩包内未找到 theme.json".to_string())?
    };

    install_theme_from_folder(&theme_root)
}

pub fn uninstall_user_theme(id: &str) -> Result<(), String> {
    if id == DEFAULT_THEME_ID || id == MINIMAL_SHADCN_THEME_ID {
        return Err("系统内置主题不可卸载".to_string());
    }
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err("主题 id 不合法".to_string());
    }
    let dir = user_themes_dir().join(id);
    if dir.is_dir() {
        fs::remove_dir_all(&dir).map_err(|e| format!("删除主题目录失败: {e}"))?;
    }
    Ok(())
}

/// Parse `#RRGGBB` into `egui::Color32` for `native-egui` third-party token themes.
pub fn parse_hex_color(hex: &str) -> Option<egui::Color32> {
    let h = hex.trim().trim_start_matches('#');
    if h.len() != 6 || !h.is_ascii() {
        return None;
    }
    let r = u8::from_str_radix(&h[0..2], 16).ok()?;
    let g = u8::from_str_radix(&h[2..4], 16).ok()?;
    let b = u8::from_str_radix(&h[4..6], 16).ok()?;
    Some(egui::Color32::from_rgb(r, g, b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_theme_is_stardew_native() {
        let themes = builtin_themes();
        assert_eq!(themes[0].manifest.id, DEFAULT_THEME_ID);
        assert_eq!(themes[0].manifest.engine, ThemeEngine::NativeEgui);
        assert_eq!(themes[1].manifest.id, MINIMAL_SHADCN_THEME_ID);
        assert_eq!(themes[1].manifest.engine, ThemeEngine::WebBridge);
    }

    #[test]
    fn validates_theme_manifest_rules() {
        let valid = ThemeManifest {
            schema_version: 1,
            id: "nord-clean".into(),
            name: "Nord Clean".into(),
            version: "1.0.0".into(),
            author: "Community".into(),
            description: "Nord palette".into(),
            engine: ThemeEngine::NativeEgui,
            entry: None,
            native_tokens: None,
            tags: vec![],
        };
        assert!(validate_manifest(&valid, None).is_ok());

        let bad_id = ThemeManifest {
            id: "../escape".into(),
            ..valid.clone()
        };
        assert!(validate_manifest(&bad_id, None).is_err());
    }

    #[test]
    fn rejects_traversal_and_absolute_theme_paths() {
        let mut m = ThemeManifest {
            schema_version: THEME_SCHEMA_VERSION,
            id: "my-theme".into(),
            name: "My Theme".into(),
            version: "1.0.0".into(),
            author: "dev".into(),
            description: String::new(),
            engine: ThemeEngine::WebBridge,
            entry: Some("/etc/passwd".into()),
            native_tokens: None,
            tags: Vec::new(),
        };
        assert!(validate_manifest(&m, None).is_err());
        m.entry = Some("../secret.html".into());
        assert!(validate_manifest(&m, None).is_err());
        m.entry = Some("dist/index.html".into());
        assert!(validate_manifest(&m, None).is_ok());
        assert!(uninstall_user_theme("../escape").is_err());
    }
}
