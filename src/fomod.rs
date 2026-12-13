use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FomodStepChoice {
    pub name: String,
    #[serde(default)]
    pub groups: Vec<FomodGroupChoice>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FomodGroupChoice {
    pub name: String,
    #[serde(default)]
    pub choices: Vec<FomodPluginChoice>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FomodPluginChoice {
    pub name: String,
    #[serde(default)]
    pub idx: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupType {
    SelectExactlyOne,
    SelectAtMostOne,
    SelectAtLeastOne,
    SelectAll,
    SelectAny,
}

impl GroupType {
    fn from_xml(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "selectexactlyone" => Self::SelectExactlyOne,
            "selectatmostone" => Self::SelectAtMostOne,
            "selectatleastone" => Self::SelectAtLeastOne,
            "selectall" => Self::SelectAll,
            _ => Self::SelectAny,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginType {
    Required,
    Recommended,
    Optional,
    NotUsable,
    CouldBeUsable,
}

impl PluginType {
    fn from_xml(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "required" => Self::Required,
            "recommended" => Self::Recommended,
            "notusable" => Self::NotUsable,
            "couldbeusable" => Self::CouldBeUsable,
            _ => Self::Optional,
        }
    }
}

#[derive(Debug, Clone)]
pub struct FileInstall {
    pub source: String,
    pub destination: String,
    pub is_folder: bool,
    pub priority: i32,
}

#[derive(Debug, Clone)]
pub struct FlagSetter {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DepOperator {
    And,
    Or,
}

#[derive(Debug, Clone)]
pub enum DependencyNode {
    Flag { name: String, value: String },
    Composite { op: DepOperator, children: Vec<DependencyNode> },
}

impl DependencyNode {
    pub fn evaluate(&self, flags: &HashMap<String, String>) -> bool {
        match self {
            Self::Flag { name, value } => {
                let actual = flags
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case(name))
                    .map(|(_, v)| v.as_str())
                    .unwrap_or("");
                actual.eq_ignore_ascii_case(value)
            }
            Self::Composite { op, children } => {
                if children.is_empty() {
                    return true;
                }
                match op {
                    DepOperator::And => children.iter().all(|c| c.evaluate(flags)),
                    DepOperator::Or => children.iter().any(|c| c.evaluate(flags)),
                }
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct FomodPlugin {
    pub name: String,
    pub description: String,
    pub image_path: Option<String>,
    pub files: Vec<FileInstall>,
    pub condition_flags: Vec<FlagSetter>,
    pub default_type: PluginType,
}

#[derive(Debug, Clone)]
pub struct FomodGroup {
    pub name: String,
    pub group_type: GroupType,
    pub plugins: Vec<FomodPlugin>,
}

#[derive(Debug, Clone)]
pub struct FomodStep {
    pub name: String,
    pub visible: Option<DependencyNode>,
    pub groups: Vec<FomodGroup>,
}

#[derive(Debug, Clone)]
pub struct ConditionalInstallPattern {
    pub dependencies: DependencyNode,
    pub files: Vec<FileInstall>,
}

#[derive(Debug, Clone)]
pub struct FomodConfig {
    pub module_name: String,
    pub module_image: Option<String>,
    pub required_files: Vec<FileInstall>,
    pub steps: Vec<FomodStep>,
    pub conditional_installs: Vec<ConditionalInstallPattern>,
}

/// Interactive or preset-driven FOMOD selection state.
#[derive(Debug, Clone)]
pub struct FomodWizardState {
    pub config: FomodConfig,
    /// Per step -> per group -> selected plugin indices.
    pub selections: Vec<Vec<Vec<usize>>>,
    pub current_visible_pos: usize,
    pub preview_plugin: Option<(usize, usize, usize)>,
}

impl FomodWizardState {
    pub fn new(config: FomodConfig) -> Self {
        let mut selections = Vec::with_capacity(config.steps.len());
        for step in &config.steps {
            let mut step_sel = Vec::with_capacity(step.groups.len());
            for group in &step.groups {
                let mut picked = Vec::new();
                match group.group_type {
                    GroupType::SelectAll => {
                        for (idx, p) in group.plugins.iter().enumerate() {
                            if p.default_type != PluginType::NotUsable {
                                picked.push(idx);
                            }
                        }
                    }
                    GroupType::SelectExactlyOne | GroupType::SelectAtLeastOne => {
                        if let Some(idx) = group
                            .plugins
                            .iter()
                            .position(|p| matches!(p.default_type, PluginType::Required | PluginType::Recommended))
                            .or_else(|| {
                                group
                                    .plugins
                                    .iter()
                                    .position(|p| p.default_type != PluginType::NotUsable)
                            })
                        {
                            picked.push(idx);
                        }
                    }
                    GroupType::SelectAtMostOne => {
                        if let Some(idx) = group
                            .plugins
                            .iter()
                            .position(|p| matches!(p.default_type, PluginType::Required | PluginType::Recommended))
                        {
                            picked.push(idx);
                        }
                    }
                    GroupType::SelectAny => {
                        for (idx, p) in group.plugins.iter().enumerate() {
                            if matches!(p.default_type, PluginType::Required | PluginType::Recommended) {
                                picked.push(idx);
                            }
                        }
                    }
                }
                step_sel.push(picked);
            }
            selections.push(step_sel);
        }
        Self {
            config,
            selections,
            current_visible_pos: 0,
            preview_plugin: None,
        }
    }

    /// Apply Nexus Collection author presets (`choices.options` from `collection.json`).
    pub fn apply_collection_choices(&mut self, presets: &[FomodStepChoice]) {
        for (step_idx, step) in self.config.steps.iter().enumerate() {
            let preset_step = presets
                .iter()
                .find(|ps| ps.name.trim().eq_ignore_ascii_case(step.name.trim()))
                .or_else(|| presets.get(step_idx));
            let Some(ps) = preset_step else {
                continue;
            };
            for (group_idx, group) in step.groups.iter().enumerate() {
                let preset_group = ps
                    .groups
                    .iter()
                    .find(|pg| pg.name.trim().eq_ignore_ascii_case(group.name.trim()))
                    .or_else(|| ps.groups.get(group_idx));
                let Some(pg) = preset_group else {
                    continue;
                };
                let mut picked = Vec::new();
                for ch in &pg.choices {
                    let matched = group
                        .plugins
                        .iter()
                        .position(|p| p.name.trim().eq_ignore_ascii_case(ch.name.trim()))
                        .or_else(|| ch.idx.filter(|&i| i < group.plugins.len()));
                    if let Some(idx) = matched {
                        if !picked.contains(&idx) {
                            picked.push(idx);
                        }
                    }
                }
                if group.group_type == GroupType::SelectAll {
                    picked = (0..group.plugins.len()).collect();
                } else if matches!(group.group_type, GroupType::SelectExactlyOne | GroupType::SelectAtMostOne)
                    && picked.len() > 1
                {
                    picked.truncate(1);
                }
                if matches!(group.group_type, GroupType::SelectExactlyOne | GroupType::SelectAtLeastOne)
                    && picked.is_empty()
                    && !group.plugins.is_empty()
                {
                    picked.push(0);
                }
                self.selections[step_idx][group_idx] = picked;
            }
        }
    }

    pub fn compute_flags_up_to(&self, up_to_step_exclusive: usize) -> HashMap<String, String> {
        let mut flags = HashMap::new();
        for (s_idx, step) in self.config.steps.iter().enumerate().take(up_to_step_exclusive) {
            if let Some(vis) = &step.visible {
                if !vis.evaluate(&flags) {
                    continue;
                }
            }
            for (g_idx, group) in step.groups.iter().enumerate() {
                for &p_idx in &self.selections[s_idx][g_idx] {
                    if let Some(plugin) = group.plugins.get(p_idx) {
                        for f in &plugin.condition_flags {
                            flags.insert(f.name.clone(), f.value.clone());
                        }
                    }
                }
            }
        }
        flags
    }

    pub fn compute_all_flags(&self) -> HashMap<String, String> {
        self.compute_flags_up_to(self.config.steps.len())
    }

    pub fn visible_step_indices(&self) -> Vec<usize> {
        let mut out = Vec::new();
        let mut flags = HashMap::new();
        for (s_idx, step) in self.config.steps.iter().enumerate() {
            let visible = step
                .visible
                .as_ref()
                .map(|v| v.evaluate(&flags))
                .unwrap_or(true);
            if !visible {
                continue;
            }
            out.push(s_idx);
            for (g_idx, group) in step.groups.iter().enumerate() {
                for &p_idx in &self.selections[s_idx][g_idx] {
                    if let Some(plugin) = group.plugins.get(p_idx) {
                        for f in &plugin.condition_flags {
                            flags.insert(f.name.clone(), f.value.clone());
                        }
                    }
                }
            }
        }
        out
    }

    pub fn toggle_plugin(&mut self, step_idx: usize, group_idx: usize, plugin_idx: usize) {
        let Some(group) = self
            .config
            .steps
            .get(step_idx)
            .and_then(|s| s.groups.get(group_idx))
        else {
            return;
        };
        if group
            .plugins
            .get(plugin_idx)
            .is_some_and(|p| p.default_type == PluginType::NotUsable)
        {
            return;
        }
        let sel = &mut self.selections[step_idx][group_idx];
        match group.group_type {
            GroupType::SelectAll => {
                *sel = (0..group.plugins.len()).collect();
            }
            GroupType::SelectExactlyOne => {
                sel.clear();
                sel.push(plugin_idx);
            }
            GroupType::SelectAtMostOne => {
                if sel.contains(&plugin_idx) {
                    sel.clear();
                } else {
                    sel.clear();
                    sel.push(plugin_idx);
                }
            }
            GroupType::SelectAtLeastOne | GroupType::SelectAny => {
                if let Some(pos) = sel.iter().position(|&i| i == plugin_idx) {
                    if group.group_type == GroupType::SelectAtLeastOne && sel.len() <= 1 {
                        return;
                    }
                    sel.remove(pos);
                } else {
                    sel.push(plugin_idx);
                }
            }
        }
        self.preview_plugin = Some((step_idx, group_idx, plugin_idx));
    }

    pub fn validate_step(&self, step_idx: usize) -> Option<String> {
        let step = self.config.steps.get(step_idx)?;
        for (g_idx, group) in step.groups.iter().enumerate() {
            let count = self.selections[step_idx][g_idx].len();
            match group.group_type {
                GroupType::SelectExactlyOne if count != 1 => {
                    return Some(format!("「{}」必须选择 1 项", group.name));
                }
                GroupType::SelectAtLeastOne if count == 0 => {
                    return Some(format!("「{}」至少需要选择 1 项", group.name));
                }
                GroupType::SelectAtMostOne if count > 1 => {
                    return Some(format!("「{}」最多只能选择 1 项", group.name));
                }
                _ => {}
            }
        }
        None
    }

    /// Export current selections back into `collection.json`-compatible choices.
    pub fn export_choices(&self) -> Vec<FomodStepChoice> {
        let mut out = Vec::new();
        for (s_idx, step) in self.config.steps.iter().enumerate() {
            let mut groups = Vec::new();
            for (g_idx, group) in step.groups.iter().enumerate() {
                let choices = self.selections[s_idx][g_idx]
                    .iter()
                    .filter_map(|&p_idx| {
                        group.plugins.get(p_idx).map(|p| FomodPluginChoice {
                            name: p.name.clone(),
                            idx: Some(p_idx),
                        })
                    })
                    .collect();
                groups.push(FomodGroupChoice {
                    name: group.name.clone(),
                    choices,
                });
            }
            out.push(FomodStepChoice {
                name: step.name.clone(),
                groups,
            });
        }
        out
    }

    pub fn collect_install_files(&self) -> Vec<FileInstall> {
        let mut files = self.config.required_files.clone();
        let visible_steps = self.visible_step_indices();
        for s_idx in visible_steps {
            let step = &self.config.steps[s_idx];
            for (g_idx, group) in step.groups.iter().enumerate() {
                for &p_idx in &self.selections[s_idx][g_idx] {
                    if let Some(plugin) = group.plugins.get(p_idx) {
                        files.extend(plugin.files.iter().cloned());
                    }
                }
            }
        }
        let all_flags = self.compute_all_flags();
        for pat in &self.config.conditional_installs {
            if pat.dependencies.evaluate(&all_flags) {
                files.extend(pat.files.iter().cloned());
            }
        }
        files.sort_by_key(|f| f.priority);
        files
    }
}

/// Detect `fomod/ModuleConfig.xml` inside an extracted archive directory (also handles single wrapper folder).
/// Returns `(content_root, module_config_xml_path)`.
pub fn detect_fomod_root(extracted_dir: &Path) -> Option<(PathBuf, PathBuf)> {
    if let Some(xml) = find_module_config_in(extracted_dir) {
        return Some((extracted_dir.to_path_buf(), xml));
    }
    let entries: Vec<PathBuf> = fs::read_dir(extracted_dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let n = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
            n != "__MACOSX" && n != ".DS_Store"
        })
        .collect();
    if entries.len() == 1 && entries[0].is_dir() {
        if let Some(xml) = find_module_config_in(&entries[0]) {
            return Some((entries[0].clone(), xml));
        }
    }
    None
}

fn find_module_config_in(root: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(root).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() && entry.file_name().to_string_lossy().eq_ignore_ascii_case("fomod") {
            if let Ok(sub) = fs::read_dir(&p) {
                for f in sub.flatten() {
                    if f.path().is_file()
                        && f.file_name()
                            .to_string_lossy()
                            .eq_ignore_ascii_case("ModuleConfig.xml")
                    {
                        return Some(f.path());
                    }
                }
            }
        }
    }
    None
}

/// Read raw bytes and decode UTF-8 / UTF-16LE / UTF-16BE (common in Windows FOMOD XMLs).
pub fn decode_xml_bytes(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let u16s: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&u16s)
    } else if bytes.starts_with(&[0xFE, 0xFF]) {
        let u16s: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&u16s)
    } else if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        String::from_utf8_lossy(&bytes[3..]).into_owned()
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

pub fn parse_fomod_file(path: &Path) -> Result<FomodConfig, String> {
    let bytes = fs::read(path).map_err(|e| format!("读取 FOMOD 配置失败: {e}"))?;
    let xml = decode_xml_bytes(&bytes);
    parse_fomod_xml(&xml)
}

pub fn parse_fomod_xml(xml: &str) -> Result<FomodConfig, String> {
    let root = parse_xml_document(xml).ok_or_else(|| "无法解析 FOMOD ModuleConfig.xml".to_string())?;
    let module_name = root
        .child("moduleName")
        .map(|n| n.text.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "FOMOD Mod".to_string());
    let module_image = root
        .child("moduleImage")
        .and_then(|n| n.attr("path"))
        .map(|s| s.to_string())
        .filter(|s| !s.trim().is_empty());

    let required_files = root
        .child("requiredInstallFiles")
        .map(parse_files_node)
        .unwrap_or_default();

    let mut steps = Vec::new();
    if let Some(steps_node) = root.child("installSteps") {
        for step_node in steps_node.children_named("installStep") {
            let name = step_node
                .attr("name")
                .unwrap_or("Step")
                .to_string();
            let visible = step_node.child("visible").and_then(parse_dependency_node);
            let mut groups = Vec::new();
            if let Some(groups_node) = step_node.child("optionalFileGroups") {
                for g_node in groups_node.children_named("group") {
                    let g_name = g_node.attr("name").unwrap_or("Options").to_string();
                    let group_type = g_node
                        .attr("type")
                        .map(GroupType::from_xml)
                        .unwrap_or(GroupType::SelectAny);
                    let mut plugins = Vec::new();
                    if let Some(plugins_node) = g_node.child("plugins") {
                        for p_node in plugins_node.children_named("plugin") {
                            let p_name = p_node.attr("name").unwrap_or("Option").to_string();
                            let description = p_node
                                .child("description")
                                .map(|d| d.text.trim().to_string())
                                .unwrap_or_default();
                            let image_path = p_node
                                .child("image")
                                .and_then(|i| i.attr("path"))
                                .map(|s| s.to_string())
                                .filter(|s| !s.trim().is_empty());
                            let files = p_node
                                .child("files")
                                .map(parse_files_node)
                                .unwrap_or_default();
                            let mut condition_flags = Vec::new();
                            if let Some(flags_node) = p_node.child("conditionFlags") {
                                for f_node in flags_node.children_named("flag") {
                                    if let Some(fname) = f_node.attr("name") {
                                        condition_flags.push(FlagSetter {
                                            name: fname.to_string(),
                                            value: f_node.text.trim().to_string(),
                                        });
                                    }
                                }
                            }
                            let default_type = p_node
                                .child("typeDescriptor")
                                .and_then(|td| {
                                    td.child("type")
                                        .and_then(|t| t.attr("name"))
                                        .or_else(|| {
                                            td.child("dependencyType")
                                                .and_then(|dt| dt.child("defaultType"))
                                                .and_then(|t| t.attr("name"))
                                        })
                                })
                                .map(PluginType::from_xml)
                                .unwrap_or(PluginType::Optional);

                            plugins.push(FomodPlugin {
                                name: p_name,
                                description,
                                image_path,
                                files,
                                condition_flags,
                                default_type,
                            });
                        }
                    }
                    groups.push(FomodGroup {
                        name: g_name,
                        group_type,
                        plugins,
                    });
                }
            }
            steps.push(FomodStep {
                name,
                visible,
                groups,
            });
        }
    }

    let mut conditional_installs = Vec::new();
    if let Some(ci_node) = root.child("conditionalFileInstalls") {
        if let Some(patterns_node) = ci_node.child("patterns") {
            for pat in patterns_node.children_named("pattern") {
                if let Some(dep) = pat.child("dependencies").and_then(parse_dependency_node) {
                    let files = pat.child("files").map(parse_files_node).unwrap_or_default();
                    conditional_installs.push(ConditionalInstallPattern {
                        dependencies: dep,
                        files,
                    });
                }
            }
        }
    }

    Ok(FomodConfig {
        module_name,
        module_image,
        required_files,
        steps,
        conditional_installs,
    })
}

fn parse_files_node(node: &XmlNode) -> Vec<FileInstall> {
    let mut out = Vec::new();
    for ch in &node.children {
        let is_folder = if ch.tag.eq_ignore_ascii_case("folder") {
            true
        } else if ch.tag.eq_ignore_ascii_case("file") {
            false
        } else {
            continue;
        };
        let Some(source) = ch.attr("source") else {
            continue;
        };
        let destination = ch.attr("destination").unwrap_or("").to_string();
        let priority = ch
            .attr("priority")
            .and_then(|p| p.parse::<i32>().ok())
            .unwrap_or(0);
        out.push(FileInstall {
            source: source.to_string(),
            destination,
            is_folder,
            priority,
        });
    }
    out
}

fn parse_dependency_node(node: &XmlNode) -> Option<DependencyNode> {
    if node.tag.eq_ignore_ascii_case("flagDependency") {
        let name = node.attr("flag")?.to_string();
        let value = node.attr("value").unwrap_or("").to_string();
        return Some(DependencyNode::Flag { name, value });
    }
    let op = match node
        .attr("operator")
        .unwrap_or("And")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "or" => DepOperator::Or,
        _ => DepOperator::And,
    };
    let mut children = Vec::new();
    for ch in &node.children {
        if ch.tag.eq_ignore_ascii_case("flagDependency")
            || ch.tag.eq_ignore_ascii_case("dependencies")
        {
            if let Some(dep) = parse_dependency_node(ch) {
                children.push(dep);
            }
        }
    }
    if children.is_empty() {
        None
    } else {
        Some(DependencyNode::Composite { op, children })
    }
}

/// Execute a FOMOD installation into `library_dir`, returning the primary installed folder name(s).
pub fn execute_fomod_install(
    content_root: &Path,
    state: &FomodWizardState,
    library_dir: &Path,
    fallback_mod_name: &str,
    policy: crate::mods::InstallPolicy,
) -> Result<Vec<String>, String> {
    let files = state.collect_install_files();
    if files.is_empty() {
        return Err("未选中任何可安装的 FOMOD 文件组件".into());
    }

    let stage_guard = crate::util::TempPathGuard::new(crate::util::unique_temp_path(
        "junimobox_fomod_stage",
        "",
    ));
    let stage_dir = stage_guard.path().to_path_buf();
    fs::create_dir_all(&stage_dir).map_err(|e| format!("创建 FOMOD 临时目录失败: {e}"))?;

    for item in &files {
        let src_rel = normalize_fomod_rel_path(&item.source);
        let dst_rel = normalize_fomod_rel_path(&item.destination);
        let src_path = resolve_case_insensitive(content_root, &src_rel)
            .ok_or_else(|| format!("找不到选中的 FOMOD 组件: {}", item.source))?;
        let target_base = if dst_rel.as_os_str().is_empty() {
            stage_dir.clone()
        } else {
            stage_dir.join(&dst_rel)
        };
        let meta = fs::symlink_metadata(&src_path).map_err(|e| format!("读取 Mod 文件失败: {e}"))?;
        if crate::util::is_symlink_or_reparse_point(&meta) {
            return Err(format!("Mod 包含不能安全替换的链接: {}", src_path.display()));
        }
        if meta.is_dir() {
            crate::mods::copy_mod_tree(&src_path, &target_base, 0)?;
        } else if meta.is_file() && !item.is_folder {
            let dst_file = if dst_rel.as_os_str().is_empty() {
                let fname = src_path
                    .file_name()
                    .unwrap_or_else(|| std::ffi::OsStr::new("file"));
                stage_dir.join(fname)
            } else if target_base.is_dir() || item.destination.ends_with('/') || item.destination.ends_with('\\') {
                let fname = src_path
                    .file_name()
                    .unwrap_or_else(|| std::ffi::OsStr::new("file"));
                target_base.join(fname)
            } else {
                target_base
            };
            if let Some(parent) = dst_file.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("创建目标目录失败: {e}"))?;
            }
            fs::copy(&src_path, &dst_file).map_err(|e| format!("复制 FOMOD 文件失败: {e}"))?;
        } else {
            return Err(format!("Mod 包含不支持的文件类型: {}", src_path.display()));
        }
    }

    // Decide how to place staged content into library_dir:
    // If stage_dir itself has manifest.json, wrap it in `fallback_mod_name`.
    // Otherwise if top-level entries are folders (each a SMAPI mod or pack), install each folder cleanly.
    let has_root_manifest = stage_dir.join("manifest.json").is_file();
    let mut top_entries: Vec<PathBuf> = fs::read_dir(&stage_dir)
        .and_then(|rd| rd.map(|e| e.map(|entry| entry.path())).collect::<std::io::Result<Vec<_>>>())
        .map_err(|e| format!("读取 FOMOD 装配结果失败: {e}"))?
        .into_iter()
        .filter(|p| {
            let n = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
            n != ".DS_Store" && n != "__MACOSX"
        })
        .collect();

    if top_entries.is_empty() {
        return Err("FOMOD 装配完成后未产出有效文件".into());
    }

    if !has_root_manifest && top_entries.iter().all(|p| p.is_dir()) {
        top_entries.sort();
        let mut folders = Vec::new();
        for dir in &top_entries {
            let name = dir.file_name().and_then(|n| n.to_str()).ok_or("无法识别文件夹名称")?;
            folders.push((dir.as_path(), name));
        }
        crate::mods::install_managed_folders(&folders, library_dir, policy)
    } else {
        let name = sanitize_folder_name(fallback_mod_name);
        crate::mods::install_managed_folders(&[(&stage_dir, &name)], library_dir, policy)
    }
}

pub fn resolve_preview_image_path(content_root: &Path, xml_image_path: &str) -> Option<PathBuf> {
    let rel = normalize_fomod_rel_path(xml_image_path);
    if rel.as_os_str().is_empty() {
        return None;
    }
    resolve_case_insensitive(content_root, &rel).filter(|p| p.is_file())
}

fn sanitize_folder_name(raw: &str) -> String {
    let clean: String = raw
        .trim()
        .trim_start_matches('.')
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();
    if clean.is_empty() || clean == "." || clean == ".." {
        "FomodMod".to_string()
    } else {
        clean
    }
}

fn normalize_fomod_rel_path(raw: &str) -> PathBuf {
    let replaced = raw.replace('\\', "/");
    let mut out = PathBuf::new();
    for comp in Path::new(&replaced).components() {
        if let Component::Normal(seg) = comp {
            let s = seg.to_string_lossy();
            if !s.is_empty() && s != "." {
                out.push(seg);
            }
        }
    }
    out
}

fn resolve_case_insensitive(root: &Path, rel: &Path) -> Option<PathBuf> {
    let direct = root.join(rel);
    if direct.exists() {
        return Some(direct);
    }
    let mut cur = root.to_path_buf();
    for comp in rel.components() {
        let Component::Normal(seg) = comp else {
            continue;
        };
        let seg_str = seg.to_string_lossy();
        let exact = cur.join(seg);
        if exact.exists() {
            cur = exact;
            continue;
        }
        let mut matched = None;
        if let Ok(rd) = fs::read_dir(&cur) {
            for e in rd.flatten() {
                if e.file_name().to_string_lossy().eq_ignore_ascii_case(&seg_str) {
                    matched = Some(e.path());
                    break;
                }
            }
        }
        cur = matched?;
    }
    Some(cur)
}

// ---------------------------------------------------------------------------
// Minimal, zero-dependency, pure-Rust XML DOM parser for FOMOD ModuleConfig.xml
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct XmlNode {
    tag: String,
    attrs: Vec<(String, String)>,
    text: String,
    children: Vec<XmlNode>,
}

impl XmlNode {
    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    fn child(&self, name: &str) -> Option<&XmlNode> {
        self.children
            .iter()
            .find(|c| c.tag.eq_ignore_ascii_case(name))
    }

    fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a XmlNode> {
        self.children
            .iter()
            .filter(move |c| c.tag.eq_ignore_ascii_case(name))
    }
}

struct XmlParser<'a> {
    src: &'a str,
    pos: usize,
}

impl<'a> XmlParser<'a> {
    fn new(src: &'a str) -> Self {
        Self { src, pos: 0 }
    }

    fn rest(&self) -> &'a str {
        &self.src[self.pos..]
    }

    fn skip_ws(&mut self) {
        while let Some(c) = self.rest().chars().next() {
            if c.is_whitespace() {
                self.pos += c.len_utf8();
            } else {
                break;
            }
        }
    }

    fn skip_misc(&mut self) {
        loop {
            self.skip_ws();
            if self.rest().starts_with("<!--") {
                if let Some(end) = self.rest().find("-->") {
                    self.pos += end + 3;
                    continue;
                } else {
                    self.pos = self.src.len();
                    break;
                }
            }
            if self.rest().starts_with("<?") {
                if let Some(end) = self.rest().find("?>") {
                    self.pos += end + 2;
                    continue;
                } else {
                    self.pos = self.src.len();
                    break;
                }
            }
            if self.rest().starts_with("<!DOCTYPE") || self.rest().starts_with("<!doctype") {
                if let Some(end) = self.rest().find('>') {
                    self.pos += end + 1;
                    continue;
                }
            }
            break;
        }
    }

    fn parse_name(&mut self) -> Option<String> {
        let start = self.pos;
        while let Some(c) = self.rest().chars().next() {
            if c.is_alphanumeric() || matches!(c, '_' | '-' | ':' | '.') {
                self.pos += c.len_utf8();
            } else {
                break;
            }
        }
        if self.pos > start {
            Some(self.src[start..self.pos].to_string())
        } else {
            None
        }
    }

    fn parse_attr_value(&mut self) -> String {
        self.skip_ws();
        let Some(quote) = self.rest().chars().next() else {
            return String::new();
        };
        if quote != '"' && quote != '\'' {
            return String::new();
        }
        self.pos += 1;
        let start = self.pos;
        while let Some(c) = self.rest().chars().next() {
            if c == quote {
                let raw = &self.src[start..self.pos];
                self.pos += 1;
                return unescape_xml(raw);
            }
            self.pos += c.len_utf8();
        }
        unescape_xml(&self.src[start..self.pos])
    }

    fn parse_element(&mut self) -> Option<XmlNode> {
        self.skip_misc();
        if !self.rest().starts_with('<') || self.rest().starts_with("</") {
            return None;
        }
        self.pos += 1;
        let tag = self.parse_name()?;
        let mut attrs = Vec::new();

        loop {
            self.skip_ws();
            if self.rest().starts_with("/>") {
                self.pos += 2;
                return Some(XmlNode {
                    tag,
                    attrs,
                    text: String::new(),
                    children: Vec::new(),
                });
            }
            if self.rest().starts_with('>') {
                self.pos += 1;
                break;
            }
            if self.rest().is_empty() {
                return Some(XmlNode {
                    tag,
                    attrs,
                    text: String::new(),
                    children: Vec::new(),
                });
            }
            let Some(k) = self.parse_name() else {
                self.pos += 1;
                continue;
            };
            self.skip_ws();
            let v = if self.rest().starts_with('=') {
                self.pos += 1;
                self.parse_attr_value()
            } else {
                String::new()
            };
            attrs.push((k, v));
        }

        let mut text = String::new();
        let mut children = Vec::new();

        while !self.rest().is_empty() {
            if self.rest().starts_with("<!--") {
                if let Some(end) = self.rest().find("-->") {
                    self.pos += end + 3;
                    continue;
                } else {
                    self.pos = self.src.len();
                    break;
                }
            }
            if self.rest().starts_with("<![CDATA[") {
                self.pos += 9;
                if let Some(end) = self.rest().find("]]>") {
                    text.push_str(&self.rest()[..end]);
                    self.pos += end + 3;
                    continue;
                } else {
                    text.push_str(self.rest());
                    self.pos = self.src.len();
                    break;
                }
            }
            if self.rest().starts_with("</") {
                self.pos += 2;
                let _close_tag = self.parse_name();
                if let Some(gt) = self.rest().find('>') {
                    self.pos += gt + 1;
                }
                break;
            }
            if self.rest().starts_with('<') {
                if let Some(ch) = self.parse_element() {
                    children.push(ch);
                    continue;
                } else {
                    self.pos += 1;
                    continue;
                }
            }
            if let Some(lt) = self.rest().find('<') {
                text.push_str(&unescape_xml(&self.rest()[..lt]));
                self.pos += lt;
            } else {
                text.push_str(&unescape_xml(self.rest()));
                self.pos = self.src.len();
            }
        }

        Some(XmlNode {
            tag,
            attrs,
            text,
            children,
        })
    }
}

fn parse_xml_document(src: &str) -> Option<XmlNode> {
    let mut parser = XmlParser::new(src);
    parser.parse_element()
}

fn unescape_xml(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp + 1..];
        if let Some(semi) = rest.find(';') {
            let ent = &rest[..semi];
            match ent {
                "amp" => out.push('&'),
                "lt" => out.push('<'),
                "gt" => out.push('>'),
                "quot" => out.push('"'),
                "apos" => out.push('\''),
                _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                    if let Some(c) = u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32) {
                        out.push(c);
                    }
                }
                _ if ent.starts_with('#') => {
                    if let Some(c) = ent[1..].parse::<u32>().ok().and_then(char::from_u32) {
                        out.push(c);
                    }
                }
                _ => {
                    out.push('&');
                    out.push_str(ent);
                    out.push(';');
                }
            }
            rest = &rest[semi + 1..];
        } else {
            out.push('&');
            break;
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<config xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
  <moduleName>Vibrant Recolor &amp; Patches</moduleName>
  <requiredInstallFiles>
    <folder source="Core" destination="VibrantRecolor" priority="0" />
  </requiredInstallFiles>
  <installSteps order="Explicit">
    <installStep name="Color Palette">
      <optionalFileGroups order="Explicit">
        <group name="Palette" type="SelectExactlyOne">
          <plugins order="Explicit">
            <plugin name="Warm Earth">
              <description>Classic warm tones</description>
              <conditionFlags>
                <flag name="palette">warm</flag>
              </conditionFlags>
              <files>
                <file source="Palettes\warm.png" destination="VibrantRecolor\assets\palette.png" priority="1" />
              </files>
              <typeDescriptor><type name="Recommended"/></typeDescriptor>
            </plugin>
            <plugin name="Pastel Dream">
              <description>Soft pastel tones</description>
              <conditionFlags>
                <flag name="palette">pastel</flag>
              </conditionFlags>
              <files>
                <file source="Palettes\pastel.png" destination="VibrantRecolor\assets\palette.png" priority="1" />
              </files>
              <typeDescriptor><type name="Optional"/></typeDescriptor>
            </plugin>
          </plugins>
        </group>
      </optionalFileGroups>
    </installStep>
  </installSteps>
  <conditionalFileInstalls>
    <patterns>
      <pattern>
        <dependencies operator="And">
          <flagDependency flag="palette" value="pastel" />
        </dependencies>
        <files>
          <file source="Patches\pastel_patch.json" destination="VibrantRecolor\patch.json" priority="2" />
        </files>
      </pattern>
    </patterns>
  </conditionalFileInstalls>
</config>"#;

    #[test]
    fn parses_fomod_and_applies_collection_preset_with_conditional_files() {
        let cfg = parse_fomod_xml(SAMPLE_XML).expect("parse fomod xml");
        assert_eq!(cfg.module_name, "Vibrant Recolor & Patches");
        assert_eq!(cfg.steps.len(), 1);
        assert_eq!(cfg.required_files.len(), 1);

        let mut state = FomodWizardState::new(cfg);
        // Default should select Recommended ("Warm Earth")
        assert_eq!(state.selections[0][0], vec![0]);
        assert_eq!(state.collect_install_files().len(), 2);

        // Apply collection author preset choosing "Pastel Dream"
        state.apply_collection_choices(&[FomodStepChoice {
            name: "Color Palette".into(),
            groups: vec![FomodGroupChoice {
                name: "Palette".into(),
                choices: vec![FomodPluginChoice {
                    name: "Pastel Dream".into(),
                    idx: Some(1),
                }],
            }],
        }]);
        assert_eq!(state.selections[0][0], vec![1]);
        let files = state.collect_install_files();
        assert_eq!(files.len(), 3);
        assert!(files.iter().any(|f| f.source.contains("pastel_patch.json")));
    }

    #[test]
    fn executes_fomod_install_into_library() {
        let base = crate::util::unique_temp_path("junimobox_fomod_test", "");
        let _guard = crate::util::TempPathGuard::new(base.clone());
        let src = base.join("extracted");
        let lib = base.join("library");
        fs::create_dir_all(src.join("Core")).unwrap();
        fs::create_dir_all(src.join("Palettes")).unwrap();
        fs::create_dir_all(src.join("Patches")).unwrap();
        fs::create_dir_all(&lib).unwrap();
        fs::write(src.join("Core/manifest.json"), r#"{"Name":"Vibrant"}"#).unwrap();
        fs::write(src.join("Palettes/pastel.png"), b"PNGDATA").unwrap();
        fs::write(src.join("Patches/pastel_patch.json"), b"{}").unwrap();

        let cfg = parse_fomod_xml(SAMPLE_XML).unwrap();
        let mut state = FomodWizardState::new(cfg);
        state.toggle_plugin(0, 0, 1);

        let dirs = execute_fomod_install(
            &src, &state, &lib, "VibrantRecolor", crate::mods::InstallPolicy::new(None, false),
        ).unwrap();
        assert_eq!(dirs, vec!["VibrantRecolor".to_string()]);
        assert!(lib.join("VibrantRecolor/manifest.json").is_file());
        assert!(lib.join("VibrantRecolor/assets/palette.png").is_file());
        assert!(lib.join("VibrantRecolor/patch.json").is_file());
    }

    #[test]
    fn decodes_utf16le_bom_xml() {
        let mut bytes = vec![0xFF, 0xFE];
        for u in "<config><moduleName>UTF16</moduleName></config>".encode_utf16() {
            bytes.extend_from_slice(&u.to_le_bytes());
        }
        let text = decode_xml_bytes(&bytes);
        let cfg = parse_fomod_xml(&text).unwrap();
        assert_eq!(cfg.module_name, "UTF16");
    }
}
