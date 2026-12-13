use crate::mods::{ModConflict, ModEntry};
use crate::profiler_debug::ModProfilerData;
use crate::smapi_log::{LogLine, RuntimeModStatus, SmartAlert};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[allow(clippy::too_many_arguments)]
pub fn export_full_error_report(
    game_dir: Option<&Path>,
    smapi_version: Option<&str>,
    library_dir: &Path,
    profile_name: &str,
    portable: bool,
    mods: &[ModEntry],
    conflicts: &[ModConflict],
    runtime_status: &RuntimeModStatus,
    alerts: &[SmartAlert],
    logs: &[LogLine],
    profiler: &ModProfilerData,
) -> Result<PathBuf, String> {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let out_dir = crate::config::user_home_dir()
        .map(|h| h.join("Desktop"))
        .filter(|d| d.is_dir())
        .unwrap_or_else(std::env::temp_dir);

    let report_path = out_dir.join(format!("JunimoBox-ErrorReport-{ts}.md"));

    let mut md = String::new();
    md.push_str("# JunimoBox 全量诊断与错误报告\n\n");
    md.push_str("## 1. 运行环境\n");
    md.push_str(&format!("- 平台架构: `{} / {}`\n", std::env::consts::OS, std::env::consts::ARCH));
    md.push_str(&format!("- 便携模式: `{}`\n", if portable { "已开启" } else { "关闭" }));
    md.push_str(&format!(
        "- 游戏目录: `{}`\n",
        game_dir
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "未配置".into())
    ));
    md.push_str(&format!(
        "- SMAPI 版本: `{}`\n",
        smapi_version.unwrap_or("未安装")
    ));
    md.push_str(&format!("- 当前 MOD 库: `{}`\n", library_dir.display()));
    md.push_str(&format!("- 当前存档隔离方案: `{profile_name}`\n\n"));

    md.push_str("## 2. 智能诊断问题清单\n");
    if alerts.is_empty() {
        md.push_str("- 本次未捕获到显著错误或警告。\n");
    } else {
        for a in alerts {
            md.push_str(&format!(
                "- **[{}]** `{}` — {}（建议：{}）\n",
                if a.resolved { "已处理" } else { "待处理" },
                a.mod_name,
                a.title,
                a.suggestion
            ));
        }
    }
    md.push('\n');

    md.push_str("## 3. MOD 排斥冲突与缺失前置\n");
    if conflicts.is_empty() {
        md.push_str("- 未检测到 MOD 排斥冲突。\n");
    } else {
        for c in conflicts {
            md.push_str(&format!(
                "- 冲突资源 `{}`: `{}` ⇄ `{}` ({})\n",
                c.target, c.mod_a, c.mod_b, c.kind
            ));
        }
    }
    for m in mods.iter().filter(|m| m.enabled && !m.missing_deps.is_empty()) {
        md.push_str(&format!(
            "- 缺少前置 `{}`: 需要 `{}`\n",
            m.name,
            m.missing_deps.join(", ")
        ));
    }
    md.push('\n');

    md.push_str("## 4. 本次启动激活与跳过清单\n");
    md.push_str(&format!(
        "- 已激活: {} 个 | 异常跳过: {} 个\n",
        runtime_status.active_mods.len(),
        runtime_status.skipped_mods.len()
    ));
    for s in &runtime_status.skipped_mods {
        md.push_str(&format!("- [跳过] `{}`: {}\n", s.name, s.reason));
    }
    md.push('\n');

    md.push_str("## 5. Mod 性能耗时分析 (Profiler · MIT)\n");
    let top_perf = profiler.top_mods(15);
    if top_perf.is_empty() {
        md.push_str("- 本次运行尚未采集到 Profiler 耗时数据。\n\n");
    } else {
        for (mid, ms) in top_perf {
            md.push_str(&format!("- `{mid}`: {ms:.2} ms\n"));
        }
        md.push('\n');
    }

    md.push_str("## 6. Debug Mode 与终端技术摘要\n");
    md.push_str(&format!("- 内置 Debug Mode（本次启动）: `{}`\n",
        if profiler.debug_mode_injected { "已注入，加载结果请查看 SMAPI 日志" } else { "未注入" }));
    if !profiler.debug_notes.is_empty() {
        for note in profiler.debug_notes.iter().take(25) {
            md.push_str(&format!("- `{note}`\n"));
        }
    }
    md.push('\n');

    md.push_str("## 7. 完整原始 SMAPI 日志\n```text\n");
    for line in logs {
        md.push_str(&line.raw);
        md.push('\n');
    }
    md.push_str("```\n");

    fs::write(&report_path, md).map_err(|e| format!("写入错误报告失败: {e}"))?;
    Ok(report_path)
}

// ==================== Preset Bug Solutions & Visual Step-Flow Knowledge Base ====================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BugFixAction {
    RetryWiki,
    SwitchWikiEn,
    OpenWikiInBrowser,
    RepairCompanionMod,
    TestCompanionGateway,
    InstallOrUpdateSmapi,
    OpenNexusKeyPage,
    OpenEssentialsInstaller,
    FilterModConflicts,
    ClearMacosQuarantine,
    OpenSystemSettings,
    RunEnvCheck,
}

impl BugFixAction {
    pub fn label(self) -> &'static str {
        match self {
            Self::RetryWiki => "用系统通道重试",
            Self::SwitchWikiEn => "切换英文 Wiki",
            Self::OpenWikiInBrowser => "在浏览器打开词条",
            Self::RepairCompanionMod => "安装 / 修复伴生 MOD",
            Self::TestCompanionGateway => "重新检测网关",
            Self::InstallOrUpdateSmapi => "一键安装 / 更新 SMAPI",
            Self::OpenNexusKeyPage => "打开 Nexus Key 页面",
            Self::OpenEssentialsInstaller => "安装基础前置框架",
            Self::FilterModConflicts => "前往 MOD 库排查冲突",
            Self::ClearMacosQuarantine => "清理系统安全拦截",
            Self::OpenSystemSettings => "打开系统设置",
            Self::RunEnvCheck => "重新运行性能体检",
        }
    }
}

#[derive(Debug, Clone)]
pub struct BugFlowStep {
    pub badge: &'static str,
    pub title: &'static str,
    pub detail: &'static str,
}

#[derive(Debug, Clone)]
pub struct BugSolution {
    pub id: &'static str,
    pub title: &'static str,
    pub category: &'static str,
    pub symptom_summary: &'static str,
    pub root_cause: &'static str,
    pub steps: Vec<BugFlowStep>,
    pub actions: Vec<BugFixAction>,
}

pub fn all_preset_bug_solutions() -> Vec<BugSolution> {
    vec![
        BugSolution {
            id: "wiki_403",
            title: "百科 Wiki API 返回 403 拒绝访问",
            category: "网络与百科",
            symptom_summary: "加载中文或英文星露谷 Wiki 时提示 status code 403",
            root_cause: "Cloudflare 防护拦截了非浏览器 TLS 指纹、代理节点出口 IP 或异常请求头。",
            steps: vec![
                BugFlowStep { badge: "步骤 1", title: "原生 WebView 闭环验证", detail: "点击「拉起原生 WebView 验证」完成人机校验后，自动在 WebView 内拉取 API 并回传渲染，同时保存 cf_clearance 会话。" },
                BugFlowStep { badge: "步骤 2", title: "切换直连模式或改用 BWIKI", detail: "可在「系统设置 → 网络、百科与更新」开启强制直连（绕过脏代理出口），或在聚合模式中直接阅读 BWIKI 中文版本。" },
                BugFlowStep { badge: "步骤 3", title: "浏览器直达兜底", detail: "一键在系统默认浏览器打开完整原词条页面。" },
            ],
            actions: vec![BugFixAction::RetryWiki, BugFixAction::SwitchWikiEn, BugFixAction::OpenWikiInBrowser],
        },
        BugSolution {
            id: "companion_gateway",
            title: "伴生 MOD 未连接或 24649 端口异常",
            category: "伴生网关",
            symptom_summary: "实时看板一直显示待机、实时上帝编辑未激活，或提示 127.0.0.1:24649 不可达",
            root_cause: "游戏尚未进入存档、伴生 MOD 未安装到当前游戏目录，或存在残留双开进程占用端口。",
            steps: vec![
                BugFlowStep { badge: "步骤 1", title: "校验游戏目录安装", detail: "确认 Mods/JunimoBox.Companion 已安装且包含编译好的 DLL。" },
                BugFlowStep { badge: "步骤 2", title: "确认已进入存档", detail: "标题界面不会推送农场数据，进入任意存档后自动建立实时连接。" },
                BugFlowStep { badge: "步骤 3", title: "重新探测单通道", detail: "点击下方按钮重新握手 127.0.0.1:24649 并注册推送。" },
            ],
            actions: vec![BugFixAction::RepairCompanionMod, BugFixAction::TestCompanionGateway, BugFixAction::OpenSystemSettings],
        },
        BugSolution {
            id: "smapi_missing",
            title: "SMAPI 未安装或版本过低",
            category: "运行环境",
            symptom_summary: "启动失败或 SMAPI 报错要求更新至更高 MinimumApiVersion",
            root_cause: "星露谷游戏目录缺少 SMAPI 启动器，或当前版本落后于新版 Mod 要求。",
            steps: vec![
                BugFlowStep { badge: "步骤 1", title: "核对游戏路径", detail: "在「系统设置」确认当前激活的游戏目录正确。" },
                BugFlowStep { badge: "步骤 2", title: "一键静默安装", detail: "直接点击下方按钮自动下载官方最新 SMAPI 并覆盖升级。" },
                BugFlowStep { badge: "步骤 3", title: "重新启动游戏", detail: "无需重装任何 Mod，原有隔离方案全部保留。" },
            ],
            actions: vec![BugFixAction::InstallOrUpdateSmapi, BugFixAction::OpenSystemSettings],
        },
        BugSolution {
            id: "nexus_auth_rate",
            title: "Nexus API 401 / 403 / 429 认证或限流",
            category: "Nexus 下载",
            symptom_summary: "使用 Nexus ID 或 nxm:// 下载时提示 Key 无效、无权限或请求过于频繁",
            root_cause: "Personal API Key 未填写/过期，或免费账号触发了 Nexus 非会员直链限制与小时配额。",
            steps: vec![
                BugFlowStep { badge: "步骤 1", title: "检查 API Key", detail: "前往 Nexus 账户 API 页面复制最新 Personal API Key 并保存。" },
                BugFlowStep { badge: "步骤 2", title: "使用网页 NXM 唤起", detail: "非会员账号请点击网页上的「Mod Manager Download」自动回传下载。" },
                BugFlowStep { badge: "步骤 3", title: "避开限流高峰", detail: "若返回 429，等待数分钟或改用本地压缩包拖拽导入。" },
            ],
            actions: vec![BugFixAction::OpenNexusKeyPage, BugFixAction::OpenSystemSettings],
        },
        BugSolution {
            id: "missing_prereq",
            title: "MOD 缺少底层前置框架（无法加载）",
            category: "MOD 依赖",
            symptom_summary: "SMAPI 跳过部分 Mod，提示 requires Content Patcher / SpaceCore / FTM 等",
            root_cause: "大型扩展或美化 Mod 依赖底层框架，当前方案未安装或未开启对应前置。",
            steps: vec![
                BugFlowStep { badge: "步骤 1", title: "打开前置清单", detail: "使用内置「基础前置框架」安装器一键勾选缺失框架。" },
                BugFlowStep { badge: "步骤 2", title: "确认方案已开启", detail: "在 MOD 库底部「底层前置框架」抽屉中确认开关为绿色。" },
                BugFlowStep { badge: "步骤 3", title: "重新启动验证", detail: "再次启动后首页激活清单将自动变为绿色打勾。" },
            ],
            actions: vec![BugFixAction::OpenEssentialsInstaller, BugFixAction::FilterModConflicts],
        },
        BugSolution {
            id: "mod_conflict",
            title: "MOD 重复安装或资源目标冲突",
            category: "MOD 冲突",
            symptom_summary: "提示 multiple copies / UniqueID 重复，或两个美化包覆盖同一张贴图",
            root_cause: "同一 Mod 存在新旧两份文件夹，或多个 Content Patcher 包同时修改相同 Target。",
            steps: vec![
                BugFlowStep { badge: "步骤 1", title: "筛选异常/冲突", detail: "前往 MOD 库点击「异常/冲突」卡片定位重复项。" },
                BugFlowStep { badge: "步骤 2", title: "仅保留最新版", detail: "关闭或删除旧版本文件夹，避免 SMAPI 全部跳过。" },
                BugFlowStep { badge: "步骤 3", title: "利用方案隔离", detail: "不同玩法/美化整合包建议分建独立方案互不干扰。" },
            ],
            actions: vec![BugFixAction::FilterModConflicts],
        },
        BugSolution {
            id: "macos_quarantine",
            title: "macOS 安全拦截（已损坏 / 无法验证开发者）",
            category: "系统权限",
            symptom_summary: "macOS 弹窗提示文件已损坏、无法打开或 Permission denied",
            root_cause: "从浏览器下载的压缩包或 SMAPI 文件带有 com.apple.quarantine 隔离扩展属性。",
            steps: vec![
                BugFlowStep { badge: "步骤 1", title: "一键清理隔离属性", detail: "自动对当前游戏目录执行递归 xattr 隔离属性清除。" },
                BugFlowStep { badge: "步骤 2", title: "检查移动硬盘权限", detail: "若游戏位于外接硬盘，请确认系统设置已授予完整磁盘访问权限。" },
            ],
            actions: vec![BugFixAction::ClearMacosQuarantine, BugFixAction::RunEnvCheck],
        },
        BugSolution {
            id: "p2p_nat",
            title: "联机直连超时（对称型 NAT 受阻）",
            category: "联机网络",
            symptom_summary: "P2P 联机显示对称型 NAT，或双方填入联机码后长时间无法连通",
            root_cause: "路由器或校园网/蜂窝热点分配了 Symmetric NAT，UDP 端口映射每次随机变化。",
            steps: vec![
                BugFlowStep { badge: "步骤 1", title: "优先由锥型 NAT 建房", detail: "若一方为全锥型/限制锥型 NAT，由该方作为房主建房成功率最高。" },
                BugFlowStep { badge: "步骤 2", title: "切换家用宽带或开启 UPnP", detail: "在路由器后台开启 UPnP，避免使用手机热点建房。" },
                BugFlowStep { badge: "步骤 3", title: "改用官方邀请码", detail: "仍受限时，先用 JunimoBox 校验完 Mod 一致，再走 Steam 邀请码联机。" },
            ],
            actions: vec![],
        },
        BugSolution {
            id: "disk_readonly",
            title: "磁盘只读、写入失败或空间不足",
            category: "存储与备份",
            symptom_summary: "备份存档、写入配置或修改存档 XML 时提示权限不足或空间不足",
            root_cause: "外接硬盘为 NTFS 只读挂载、目标分区剩余空间过低，或游戏进程正在占用存档文件。",
            steps: vec![
                BugFlowStep { badge: "步骤 1", title: "运行磁盘性能体检", detail: "检查游戏盘与 Mod 库所在卷的读写速率及剩余空间。" },
                BugFlowStep { badge: "步骤 2", title: "确认读写权限", detail: "macOS 下请将外接游戏盘格式化为 APFS 或 exFAT。" },
                BugFlowStep { badge: "步骤 3", title: "离线修改前关闭游戏", detail: "游戏运行中请直接在上帝编辑使用「实时模式」而非离线改 XML。" },
            ],
            actions: vec![BugFixAction::RunEnvCheck, BugFixAction::OpenSystemSettings],
        },
    ]
}

/// Automatically matches an arbitrary error string to a preset visual BugSolution.
pub fn match_bug_solution(error_text: &str) -> Option<BugSolution> {
    let low = error_text.to_lowercase();
    let all = all_preset_bug_solutions();
    let pick = |id: &str| all.iter().find(|b| b.id == id).cloned();

    if low.contains("[cf_blocked]") || low.contains("stardewvalleywiki") || (low.contains("wiki") && (low.contains("403") || low.contains("无法连接") || low.contains("429"))) {
        return pick("wiki_403");
    }
    if low.contains("24649") || low.contains("伴生") || low.contains("companion") || low.contains("网关") {
        return pick("companion_gateway");
    }
    if low.contains("smapi") && (low.contains("未安装") || low.contains("minimumapiversion") || low.contains("版本过低") || low.contains("更新")) {
        return pick("smapi_missing");
    }
    if low.contains("nexus") || low.contains("api key") || low.contains("401") || low.contains("429") {
        return pick("nexus_auth_rate");
    }
    if low.contains("前置") || low.contains("requires") || low.contains("missing") || low.contains("spacecore") || low.contains("content patcher") {
        return pick("missing_prereq");
    }
    if low.contains("uniqueid") || low.contains("multiple copies") || low.contains("重复") || low.contains("冲突") {
        return pick("mod_conflict");
    }
    if low.contains("quarantine") || low.contains("xattr") || low.contains("已损坏") || low.contains("permission denied") {
        return pick("macos_quarantine");
    }
    if low.contains("symmetric") || low.contains("nat") || low.contains("stun") || low.contains("联机码") {
        return pick("p2p_nat");
    }
    if low.contains("只读") || low.contains("read-only") || low.contains("no space") || low.contains("写回存档失败") {
        return pick("disk_readonly");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_wiki_403_and_other_preset_bug_solutions() {
        let wiki_err = "无法连接 Stardew Valley Wiki API: https://zh.stardewvalleywiki.com/mediawiki/api.php?action=parse&page=%E9%93%B1%E9%94%AD: status code 403";
        let sol = match_bug_solution(wiki_err).expect("should match wiki_403");
        assert_eq!(sol.id, "wiki_403");
        assert!(sol.steps.len() >= 3);
        assert!(sol.actions.contains(&BugFixAction::RetryWiki));

        let comp = match_bug_solution("连接 127.0.0.1:24649 伴生网关失败").expect("should match companion");
        assert_eq!(comp.id, "companion_gateway");
    }
}
