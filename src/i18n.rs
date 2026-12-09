use std::borrow::Cow;
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppLang {
    ZhHans = 0,
    ZhHant = 1,
    En = 2,
    Fr = 3,
    Ru = 4,
    Es = 5,
    Ja = 6,
    Ko = 7,
    De = 8,
    PtBr = 9,
}

impl AppLang {
    pub fn from_code(code: &str) -> Self {
        let low = code.trim().to_lowercase();
        if low.starts_with("en") {
            Self::En
        } else if low.starts_with("fr") {
            Self::Fr
        } else if low.starts_with("ru") {
            Self::Ru
        } else if low.starts_with("es") {
            Self::Es
        } else if low.starts_with("ja") || low.starts_with("jp") {
            Self::Ja
        } else if low.starts_with("ko") || low.starts_with("kr") {
            Self::Ko
        } else if low.starts_with("de") {
            Self::De
        } else if low.starts_with("pt") {
            Self::PtBr
        } else if low.contains("hant") || low.contains("tw") || low.contains("hk") || low.contains("mo") {
            Self::ZhHant
        } else {
            Self::ZhHans
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::ZhHans => "zh-CN",
            Self::ZhHant => "zh-TW",
            Self::En => "en",
            Self::Fr => "fr",
            Self::Ru => "ru",
            Self::Es => "es",
            Self::Ja => "ja",
            Self::Ko => "ko",
            Self::De => "de",
            Self::PtBr => "pt-BR",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::ZhHans => "简体中文",
            Self::ZhHant => "繁體中文",
            Self::En => "English",
            Self::Fr => "Français",
            Self::Ru => "Русский",
            Self::Es => "Español",
            Self::Ja => "日本語",
            Self::Ko => "한국어",
            Self::De => "Deutsch",
            Self::PtBr => "Português (BR)",
        }
    }

    pub fn is_chinese(self) -> bool {
        matches!(self, Self::ZhHans | Self::ZhHant)
    }

    pub fn all() -> [Self; 10] {
        [
            Self::ZhHans,
            Self::ZhHant,
            Self::En,
            Self::Fr,
            Self::Ru,
            Self::Es,
            Self::Ja,
            Self::Ko,
            Self::De,
            Self::PtBr,
        ]
    }
}

static ACTIVE_LANG: AtomicU8 = AtomicU8::new(0);

pub fn set_active_lang(lang: AppLang) {
    ACTIVE_LANG.store(lang as u8, Ordering::Relaxed);
}

pub fn active_lang() -> AppLang {
    match ACTIVE_LANG.load(Ordering::Relaxed) {
        1 => AppLang::ZhHant,
        2 => AppLang::En,
        3 => AppLang::Fr,
        4 => AppLang::Ru,
        5 => AppLang::Es,
        6 => AppLang::Ja,
        7 => AppLang::Ko,
        8 => AppLang::De,
        9 => AppLang::PtBr,
        _ => AppLang::ZhHans,
    }
}

pub fn detect_system_lang() -> AppLang {
    for key in ["LC_ALL", "LANG", "LANGUAGE"] {
        if let Ok(val) = std::env::var(key) {
            if !val.trim().is_empty() {
                let low = val.to_lowercase();
                if low.contains("zh_tw") || low.contains("zh-tw") || low.contains("zh_hk") || low.contains("hant") {
                    return AppLang::ZhHant;
                }
                if low.contains("zh") {
                    return AppLang::ZhHans;
                }
                if low.starts_with("fr") {
                    return AppLang::Fr;
                }
                if low.starts_with("ru") {
                    return AppLang::Ru;
                }
                if low.starts_with("es") {
                    return AppLang::Es;
                }
                if low.starts_with("ja") {
                    return AppLang::Ja;
                }
                if low.starts_with("ko") {
                    return AppLang::Ko;
                }
                if low.starts_with("de") {
                    return AppLang::De;
                }
                if low.starts_with("pt") {
                    return AppLang::PtBr;
                }
                if low.starts_with("en") {
                    return AppLang::En;
                }
            }
        }
    }
    AppLang::ZhHans
}

#[inline]
pub fn tr(zh_hans: &'static str, zh_hant: &'static str, en: &'static str) -> &'static str {
    match active_lang() {
        AppLang::ZhHans => zh_hans,
        AppLang::ZhHant => zh_hant,
        lang => lookup_regional_exact(lang, zh_hans).unwrap_or(en),
    }
}

/// Fast UI string localizer across 10 major Stardew Valley player languages.
/// - `ZhHans`: zero-copy passthrough
/// - `ZhHant`: exact Traditional Chinese conversion
/// - `Fr`/`Ru`/`Es`/`Ja`/`Ko`/`De`/`PtBr`: regional exact map with graceful English fallback
pub fn localize_str<'a>(text: &'a str) -> Cow<'a, str> {
    match active_lang() {
        AppLang::ZhHans => Cow::Borrowed(text),
        AppLang::ZhHant => Cow::Owned(to_zh_hant(text)),
        AppLang::En => {
            if let Some(en) = lookup_en_exact(text) {
                return Cow::Borrowed(en);
            }
            if let Some(en) = translate_en_dynamic(text) {
                return Cow::Owned(en);
            }
            Cow::Borrowed(text)
        }
        lang => {
            if let Some(loc) = lookup_regional_exact(lang, text) {
                return Cow::Borrowed(loc);
            }
            if let Some(en) = lookup_en_exact(text) {
                return Cow::Borrowed(en);
            }
            if let Some(en) = translate_en_dynamic(text) {
                return Cow::Owned(en);
            }
            Cow::Borrowed(text)
        }
    }
}

fn lookup_en_exact(s: &str) -> Option<&'static str> {
    Some(match s {
        // Sidebar & Views
        "首页" => "Home",
        "农场看板" => "Farm Board",
        "游戏实时看板" => "Live Game Board",
        "存档" => "Save",
        "时间暂停" => "paused",
        "农场" => "Farm",
        "今天" => "Today",
        "今日运势" => "Today's luck",
        "运气加成" => "Luck buff",
        "查看未来 14 天运势预测" => "See the 14-day luck forecast",
        "天气" => "Weather",
        "今日" => "Today",
        "姜岛明日" => "Ginger Island tomorrow",
        "出货箱" => "Shipping bin",
        "件" => "items",
        "累计收益" => "Total earned",
        "资金" => "Money",
        "共" => "Total",
        "都做完了" => "All done",
        "今日待办" => "Today's chores",
        "可收作物" => "Crops ready",
        "温室" => "Greenhouse",
        "待浇水" => "Need water",
        "共种" => "Planted",
        "机器可收" => "Machines ready",
        "运转中" => "Working",
        "未抚摸" => "Not petted",
        "动物" => "Animals",
        "动物产品" => "Animal goods",
        "可收集" => "Ready",
        "今天没有节日、生日或特殊商人。" => "No festival, birthday or special merchant today.",
        "今日提醒" => "Today",
        "矿井最深" => "Deepest mine",
        "农夫" => "Farmer",
        "体力" => "Energy",
        "生命" => "Health",
        "耕种" => "Farming",
        "采矿" => "Mining",
        "采集" => "Foraging",
        "钓鱼" => "Fishing",
        "战斗" => "Combat",
        "博物馆" => "Museum",
        "金核桃" => "Walnuts",
        "星之果实" => "Stardrops",
        "齐钻" => "Qi Gems",
        "村民好感" => "Villagers",
        "进行中的任务" => "Quests",
        "只看未完成" => "Incomplete only",
        "还缺" => "Missing",
        "件物品" => "items",
        "这个存档还没有解锁社区中心收集包。" => "This save hasn't unlocked the Community Center bundles yet.",
        "所有收集包都完成了！" => "All bundles complete!",
        "搜索村民名字或位置…" => "Search villagers or places…",
        "只看今天没聊过的" => "Not talked to today",
        "满心" => "Max hearts",
        "今日已聊" => "Talked today",
        "今日已送礼" => "Gifted today",
        "没有符合条件的村民。" => "No villagers match.",
        "来自 Mod" => "From mod",
        "来自已停用的 Mod" => "From disabled mod",
        "来自已卸载的 Mod" => "From removed mod",
        "这些物品是这个 Mod 加进收集包的。重新安装并启用它，才能在游戏里拿到并提交。" => "This mod added these items to the bundles. Reinstall and enable it to get and submit them in game.",
        "今日生日" => "Birthday today",
        "还没聊" => "Not talked",
        "心" => "hearts",
        "位置未知" => "Unknown place",
        "本周礼物" => "Gifts this week",
        "当前没有进行中的任务。" => "No active quests.",
        "剩" => "Left",
        "天" => "days",
        "早上好" => "Good morning",
        "中午好" => "Good afternoon",
        "下午好" => "Good afternoon",
        "晚上好" => "Good evening",
        "运行中发现了问题" => "something needs attention",
        "星露谷已冻结省电" => "Stardew is frozen",
        "星露谷正在运行" => "Stardew is running",
        "星露谷正在启动…" => "Stardew is starting…",
        "方案" => "Profile",
        "个 Mod 已启用" => "mods enabled",
        "检测连接" => "Check connection",
        "本次不再提醒这些问题" => "Don't show these again this session",
        "全部忽略" => "Dismiss all",
        "全部 ▾" => "All ▾",
        "收起" => "Collapse",
        "等" => "and",
        "项" => "more",
        "常用功能" => "Features",
        "已启用" => "enabled",
        "运势 · 体检" => "Luck · Checkup",
        "完美度" => "perfection",
        "● 实时数据" => "● Live",
        "● 实时修改" => "● Live edit",
        "金钱 · 好感" => "Money · Hearts",
        "摄影 · 快捷键 · 排障" => "Timelapse · Keys · Fixes",
        "立即备份全部存档" => "Back up all saves now",
        "运行监控" => "Monitor",
        "已运行" => "Running",
        "双开" => "Dual",
        "进程" => "processes",
        "有新版本" => "Update available",
        "关闭游戏后再更新 SMAPI" => "Close the game before updating SMAPI",
        "挂机与省电" => "AFK & Power",
        "累计冻结" => "Frozen",
        "分" => "min",
        "隐藏窗口，游戏照常走，到点自动冻结" => "Hide the window; freezes when time is up",
        "停止挂机" => "Stop AFK",
        "开始" => "Start",
        "已冻结" => "Frozen",
        "暂停游戏并隐藏窗口，CPU 归零" => "Pause and hide the game, 0% CPU",
        "立即冻结" => "Freeze now",
        "挂机与快捷控制" => "AFK & Quick Actions",
        "回床保存退出" => "Sleep, Save & Quit",
        "传送回床立刻睡眠，存档完成自动退出" => "Warp to bed and sleep; quits after saving",
        "会结束今天并关闭游戏，再点一次确认" => "Ends today and closes the game. Click again",
        "立即回床保存" => "Sleep & save",
        "再点一次确认" => "Click to confirm",
        "双开中" => "Dual running",
        "再开一个测试联机" => "Open another for co-op tests",
        "两个窗口都在运行" => "Both windows running",
        "存档共" => "saves total",
        "忽略" => "Dismiss",
        "修复" => "Fix",
        "报错" => "Error",
        "提示" => "Tip",
        "● 农场看板" => "● Farm Board",
        "工具棚" => "Tool Shed",
        "延迟摄影" => "Timelapse",
        "快捷键" => "Keybinds",
        "排障工具" => "Troubleshooting",
        "星露谷百科" => "Stardew Wiki",
        "星露谷运行中" => "Stardew is running",
        "启动星露谷物语" => "Launch Stardew Valley",
        "停止星露谷物语" => "Stop Stardew Valley",
        "本地测试联机" => "Test co-op locally",
        "恢复运行" => "Resume",
        "解冻并显示窗口" => "Unfreeze and show window",
        "冻结省电" => "Freeze",
        "隐藏窗口 · CPU 归零" => "Hide window · 0% CPU",
        "今日谷内" => "Today in the Valley",
        "明日" => "Tomorrow",
        "运势" => "Luck",
        "今日出货箱" => "Shipping bin today",
        "献祭收集包" => "Bundles",
        "件农场待办" => "farm to-dos",
        "可更新" => "updates",
        "份快照" => "snapshots",
        "好友同玩" => "Play together",
        "比对双方 Mod · 缺的直接互传" => "Compare mods · send what's missing",
        "通道已连通，可以互传 Mod" => "Connected · ready to send mods",
        "金钱、体力、好感等数值" => "Money, energy, friendship…",
        "游戏内实时修改已就绪" => "Live in-game editing ready",
        "已是最新版" => "Up to date",
        "更新到" => "Update to",
        "一键安装" => "Install",
        "% 完美度" => "% perfection",
        "爷爷的蜡烛" => "Grandpa's candles",
        "体检 · 预测" => "Checkup · Forecast",
        "完美度、运势、矿层" => "Perfection, luck, mines",
        "延迟摄影 · 快捷键 · 排障" => "Timelapse · Keys · Fixes",
        "SMAPI 终端" => "SMAPI Terminal",
        "点击展开" => "Click to open",
        "已展开 ▼" => "Open ▼",
        "SMAPI 健康度" => "SMAPI Health",
        "定时挂机" => "AFK timer",
        "分钟后冻结" => "min until freeze",
        "隐藏窗口，游戏时间继续走" => "Hide window, game keeps running",
        "快捷模组设置" => "Quick mod settings",
        "搜索：鱼、村民、礼物…" => "Search: fish, villagers, gifts…",
        "生成日志短链" => "Share SMAPI log",
        "解析网页日志" => "Read a web log",
        "常见故障方案库" => "Common fixes",
        "导出开发者日志包" => "Export developer logs",
        "实时看板" => "Live HUD",
        "● 实时看板" => "● Live HUD",
        "MOD 库" => "Mod Library",
        "MOD 预设" => "Mod Presets",
        "联机" => "Co-op P2P",
        "● 联机" => "● Co-op P2P",
        "存档备份" => "Backups",
        "上帝编辑" => "Save Editor",
        "存档体检" => "Checkup",
        "百科" => "Wiki",
        "系统设置" => "Settings",

        // Launch & Hero
        "▶ 启动游戏" => "▶ Launch Game",
        "▶ 启动星露谷" => "▶ Launch Stardew",
        "▶  启动星露谷物语" => "▶  Launch Stardew Valley",
        "■ 停止游戏" => "■ Stop Game",
        "■  停止星露谷物语" => "■  Stop Stardew Valley",
        "■ 停止双开" => "■ Stop Dual",
        "一键双开" => "Dual Launch",
        "+ 第 2 窗口" => "+ 2nd Window",
        "打开实时看板" => "Open Live HUD",
        "鹈鹕镇已就绪" => "Pelican Town Ready",
        "星露谷运行正常" => "Stardew Running",
        "正在启动星露谷…" => "Launching Stardew…",
        "发现运行异常" => "Issues Detected",
        "待机" => "Idle",
        "运行中" => "Running",
        "加载中" => "Loading",
        "需处理" => "Action Needed",
        "今日谷内速报" => "Valley Digest",
        "● 实时" => "● Live",
        "离线缓存" => "Cached",
        "展开终端 ▾" => "Console ▾",
        "收起终端 ▴" => "Console ▴",
        "日志短链" => "Log Link",
        "上传中…" => "Uploading…",
        "故障方案库" => "Bug Solutions",
        "导出日志" => "Export Logs",
        "导出诊断" => "Export Report",
        "联机大厅" => "Co-op Lobby",
        "查看伴生 MOD 设置" => "Companion Settings",
        "实时性能占用" => "Live Performance",
        "Mod 耗时与负载" => "Mod Timing & Load",
        "运行中 · 祝尼魔设置中心" => "Live Mod Settings (Junimo Config)",

        // Page Headers & Subtitles
        "磁贴管理 · 汉化合并 · 依赖检查" => "Tiles · I18N · Dependencies",
        "磁贴管理 · 多语言合并 · 依赖检查" => "Tiles · I18N · Dependencies",
        "常规与语言" => "General & Language",
        "界面语言、输入法、翻译与导入" => "Display language, IME, auto-translation & import",
        "文件与路径" => "Files & Paths",
        "默认保存目录、便携模式、游戏与云同步" => "Save directory, Portable Mode, games & cloud sync",
        "外观与主题" => "Appearance & Themes",
        "主题引擎切换与性能图表" => "Theme engine & performance charts",
        "伴侣与工具" => "Companion & Tools",
        "Companion 网关、VFS、上帝与调试" => "Companion gateway, VFS, Save Editor & Debug",
        "Nexus 与更新" => "Nexus & Updates",
        "API Key、NXM 协议与覆盖升级" => "API Key, NXM protocol & app updates",
        "日志与诊断" => "Logs & Diagnostics",
        "运行日志记录与一键回滚" => "Runtime logs & one-click rollback",
        "当前" => "Active",
        "设置" => "Settings",
        "版本" => "Versions",
        "依赖" => "Deps",
        "皮肤" => "Skins",
        "更新" => "Update",
        "删除" => "Delete",
        "删" => "Del",
        "确认" => "Confirm",
        "确认删" => "Confirm",
        "标签" => "Tags",
        "标签/图标" => "Tags/Icon",
        "含汉化" => "I18N",
        "含多语言" => "I18N",
        "缺前置" => "Missing Deps",
        "汉化校验 (i18n)" => "I18N Audit",
        "多语言校验 (I18N)" => "I18N Audit",
        "Mod 汉化完整度与占位符校验器" => "Mod I18N Completeness & Placeholder Auditor",
        "Mod 多语言完整度与占位符校验器" => "Mod I18N Completeness & Placeholder Auditor",
        "重新扫描所有 Mod 汉化" => "Rescan All Mod I18N",
        "重新扫描所有 Mod 多语言" => "Rescan All Mod I18N",
        "全选未装" => "Select All Missing",
        "自定义分类：" => "Categories:",
        "标签：" => "Tags:",
        "管理标签与分类" => "Manage Tags & Categories",
        "核心必装" => "Core Essentials",
        "玩法扩展" => "Gameplay Expansion",
        "美化贴图" => "Visuals & Retextures",
        "联机专用" => "Co-op Multiplayer",
        "多选" => "Multi-Select",
        "退出多选" => "Done Selecting",
        "全选" => "Select All",
        "取消全选" => "Clear Selection",
        "批量启用" => "Enable Selected",
        "批量禁用" => "Disable Selected",
        "批量删除" => "Delete Selected",
        "批量打标签" => "Tag Selected",
        "已安装" => "Installed",
        "未安装" => "Not Installed",
        "选择界面语言" => "Choose Display Language",
        "切换语言后将自动重启应用以完整加载所有多语言内容。" => "JunimoBOX will restart automatically to cleanly reload the new language.",
        "自定义首页布局" => "Customize Layout",
        "完成布局" => "Done Editing",
        "重置默认布局" => "Reset Layout",
        "拖拽任意板块可调换位置，拖动右下角可调整尺寸" => "Drag tiles to reorder, or drag the bottom-right corner to resize",
        "已隐藏的板块（点击恢复）：" => "Hidden tiles (click to restore):",
        "模组详情" => "Mod Details",
        "配置" => "Config",
        "版本管理" => "Versions",
        "依赖关系" => "Dependencies",
        "信息与标签" => "Info & Tags",
        "批量下载队列打开方式" => "Batch Nexus Queue Mode",
        "逐个打开（推荐，完成一个再开下一个）" => "Open one by one (recommended)",
        "一次性全部打开" => "Open all tabs at once",
        "打开下一个" => "Open Next",
        "便携模式 (Portable Mode)" => "Portable Mode",
        "标准本机模式" => "Standard Local Mode",
        "正在自动翻译更新日志…" => "Translating changelog…",
        "游戏实时浮屏看板" => "Perfection Tracker & Live Companion",
        "当天运势 · 明日天气 · 农场收益 · NPC 与献祭收集包 · 存档未变离线可读" => "Daily Luck · Weather · Revenue · NPCs & Bundles · Offline Save Cache",
        "JunimoBox 专属直连 · 自动交换双方 Mod 清单校验差异" => "Zero-Server P2P · Auto Mod Diff & Direct UDP Sync",
        "存档备份与回滚" => "Save Backup & Rollback",
        "点击卡片即可切换策略 · 自动保护防坏档" => "Auto Protection · One-Click Yesterday Rollback",
        "上帝编辑器" => "Save Editor",
        "仿游戏内界面可视化调节 · 自动保护存档" => "Live UpdateTicked Editing · Item Spawner",
        "存档体检 · Stardew Checkup" => "Perfection Tracker",
        "自动监听本地存档 · 100% 完美度追踪 · 爷爷评价 · 充电与收益计算器" => "Auto Save Watch · 100% Perfection · Grandpa Score · Calculators",
        "便携模式 · 多游戏与存档路径 · Nexus 协议" => "Language · Companion Mod · Portable · Paths & Nexus",

        // Common Buttons & Badges
        "+ 添加 Mod" => "+ Add Mod",
        "添加 Mod" => "Add Mod",
        "后台查更新" => "Check Updates",
        "全部" => "All",
        "大型扩展" => "Expansion",
        "美化皮肤" => "Visual",
        "实用功能" => "Utility",
        "其他" => "Other",
        "列表视图" => "List View",
        "磁贴视图" => "Grid View",
        "库与方案 ▾" => "Profiles ▾",
        "收起方案 ▴" => "Profiles ▴",
        "批量更新" => "Update All",
        "立即备份" => "Backup Now",
        "选择存档" => "Select Save",
        "高级编辑 ▸" => "Advanced ▸",
        "返回傻瓜编辑" => "Back to Save Editor",
        "关闭上帝模式" => "Disable Save Editor",
        "开启上帝模式（作弊模式）" => "Enable Save Editor",
        "确认开启上帝模式" => "Confirm Save Editor",
        "取消，保持关闭" => "Cancel, Keep Off",
        "作弊提示" => "Cheat Warning",
        "确认开启上帝模式（作弊模式）？" => "Enable Save Editor?",
        "上帝模式（作弊模式）当前未开启" => "Save Editor is Disabled",
        "重新打开开机引导" => "Setup Wizard",
        "功能导览" => "Feature Tour",
        "NXM 已注册" => "NXM Registered",
        "重新扫描存档" => "Rescan Saves",
        "刷新" => "Refresh",
        "刷新检测" => "Rescan",
        "关闭" => "Close",
        "关闭窗口" => "Close",
        "知道了" => "OK",
        "浮屏置顶" => "Pin on Top",
        "取消置顶" => "Unpin",
        "游戏截图" => "Screenshot",
        "游戏浮屏: 开" => "In-Game HUD: ON",
        "游戏浮屏: 关" => "In-Game HUD: OFF",
        "← 上一步" => "← Back",
        "下一步 →" => "Next →",
        "完成配置" => "Finish Setup",
        "导入 JunimoBox 备份" => "Import Backup",
        "下载" => "Download",
        "保存修改" => "Save Changes",
        "保存修改到存档" => "Save to XML",
        "立即实时生效" => "Apply Live Now",
        "回满体力与生命" => "Refill Vitals",
        "从游戏同步最新值" => "Sync From Game",
        "一键全满" => "Max All",
        "自动备份" => "Auto-Backup",

        // Onboarding
        "欢迎来到 JunimoBox" => "Welcome to JunimoBOX",
        "欢迎来到祝尼魔盒子" => "Welcome to JunimoBOX",
        "1. 游戏与存档" => "1. Game & Saves",
        "2. SMAPI与伴生" => "2. SMAPI & Mod",
        "3. 基础前置 Mod" => "3. Base Mods",
        "4. 备份与 Nexus" => "4. Backup & Nexus",
        "5. 性能体检" => "5. Perf Check",

        // Settings Panels
        "界面语言 (Language)" => "Language / 界面语言",
        "JunimoBox 伴生 MOD 与统一网关" => "JunimoBOX Companion Mod & Gateway",
        "祝尼魔盒子伴生模组与统一网关" => "JunimoBOX Companion Mod & Gateway",
        "安装 / 修复伴生 MOD" => "Install / Repair Companion",
        "检测网关连接" => "Test Gateway",
        "游戏内截图" => "Take Screenshot",
        "内置应用日志与故障回退修复" => "Built-in App Logs & Rollback Recovery",
        "导出日志发给开发者" => "Export Dev Log Bundle",
        "回退最近存档备份" => "Rollback Latest Backup",
        "回退标准映射 (关闭 VFS)" => "Disable VFS Beta",
        "回退默认星露谷主题" => "Reset Default Theme",
        "清理损坏缓存" => "Clear Caches",
        "便携模式" => "Portable Mode",
        "开启便携" => "Enable Portable",
        "关闭便携" => "Disable Portable",
        "上帝模式（作弊模式 · 实时属性与物品发放）" => "Save Editor (Live Stats & Item Spawner)",
        "启动游戏自动切换英文输入法" => "Auto-Switch English IME on Launch",
        "Mod 性能分析图表（Profiler）" => "Mod Performance Profiler Chart",
        "内置调试模式（Debug Mode）" => "Built-in Debug Mode",
        "Mod 名称与设置项中文翻译（可选）" => "Auto-Translate Mod Names to Chinese",
        "游戏与存档管理" => "Games & Save Directories",
        "Nexus 与 NXM 协议" => "Nexus & NXM Protocol",
        "应用更新（覆盖式升级）" => "App Self-Update",
        "开源协议与第三方致谢" => "Open-Source Licenses",
        "查看开源协议" => "View Licenses",

        // Dashboard / Checkup / Backup / P2P
        "● 实时同步中" => "● Live Sync",
        "离线缓存 · 存档未变" => "Cached · Save Unchanged",
        "存档已更新 · 进入游戏自动同步" => "Save Updated · Syncs In-Game",
        "历史缓存" => "Archived Cache",
        "一键回档 · 返回昨天" => "One-Click Rollback to Yesterday",
        "⏪ 一键返回昨天" => "⏪ Back to Yesterday",
        "自动保护今日存档" => "Auto-Protects Today",
        "100% 完美度追踪" => "100% Perfection",
        "爷爷的评价拆解" => "Grandpa's Evaluation",
        "充电与收益计算器" => "Charging & Profit Calc",
        "● 自动监听本地存档" => "● Live Save Watch",
        "我要建房（房主）" => "Host Game",
        "我要加入（好友）" => "Join Friend",
        "双方 Mod 一致性校验" => "Co-op Mod Consistency",
        "一键对齐本地开关" => "Align Local Toggles",
        "同意并 P2P 直连发送" => "Approve & Send via P2P",
        "拒绝" => "Decline",
        "实时物品发放器（伴生 MOD 直发背包）" => "Live Item Spawner (Companion Mod)",
        "同步游戏全物品(含Mod)" => "Sync All Game Items",
        "按 ID 发放" => "Give by ID",
        "普通" => "Normal",
        "银星" => "Silver",
        "金星" => "Gold",
        "铱星" => "Iridium",
        "稀有神器" => "Rare",
        "矿物材料" => "Minerals",
        "作物与酒" => "Crops & Wine",
        "农具机器" => "Machines",
        "武器装备" => "Gear",
        "鱼类图鉴" => "Fish",
        "常见故障可视化预设方案库" => "Visual Bug Solutions Catalog",
        "立即下载并安装" => "Download & Install",
        "转入后台运行" => "Run in Background",
        "确认导入至 MOD 库" => "Confirm Import",
        "祝尼魔盒子" => "JunimoBOX",
        "星露谷物语助手" => "Stardew Companion",
        "查看更新日志" => "Changelog",
        "GitHub 仓库 ↗" => "GitHub ↗",
        "Nexus 主页 (#56529) ↗" => "Nexus (#56529) ↗",
        "开源协议与致谢" => "Licenses",
        "↓ 向下滚动进入分类系统设置 ↓" => "↓ Scroll down for settings ↓",
        "游戏与性能" => "Game & Performance",
        "伴生模组与工具" => "Companion & Tools",
        "外观与交互" => "Appearance & Layout",
        "更新与排障" => "Updates & Recovery",
        "游戏目录与存档路径" => "Game & Save Paths",
        "本次加载的 Mod" => "Loaded Mods",
        "返回首页" => "Back Home",
        "清空" => "Clear",
        "搜索日志…" => "Filter logs…",
        "发送" => "Send",
        "全部日志" => "All",
        "仅报错" => "Errors",
        "仅警告" => "Warnings",
        "错误详情与智能诊断" => "Error Diagnosis & Fix",
        "一键自动修复" => "Auto-Fix Now",
        "解决步骤" => "How to Fix",
        "后台任务" => "Background Tasks",
        "刷新目录" => "Refresh",
        "缺失前置模组" => "Missing Dependencies",
        "依赖关系看板" => "Dependency Board",
        "前置依赖" => "Requires",
        "被以下模组依赖" => "Required By",
        "立即定位" => "Locate",
        "前往 Nexus" => "Open Nexus",
        "翻译中" => "Translating…",
        "翻译完成" => "Translated",
        "恢复原文" => "Original",
        "首页板块管理与排序" => "Home Tiles & Order",
        "同步频率" => "Sync Interval",
        "手动重置同步" => "Reset & Sync Now",
        "SMAPI 兼容性数据库" => "SMAPI Compatibility DB",
        "祝尼魔正在翻百科" => "Junimos are browsing the Wiki",
        "目录" => "Folder",
        "打标签" => "Tag",
        "安装新版保留旧版" => "Keep old version on update",
        "切换语言" => "Switch Language",
        _ => return None,
    })
}

fn translate_en_dynamic(s: &str) -> Option<String> {
    if let Some(rest) = s.strip_prefix("一键安装所选 (").and_then(|r| r.strip_suffix(')')) {
        return Some(format!("Install Selected ({rest})"));
    }
    if let Some(rest) = s.strip_prefix("已选 ").and_then(|r| r.strip_suffix(" 个 Mod")) {
        return Some(format!("{rest} selected"));
    }
    if let Some(rest) = s.strip_prefix("更新日志 · v") {
        return Some(format!("Changelog · v{rest}"));
    }
    if let Some(rest) = s.strip_prefix("MOD 库 (") {
        return Some(format!("Mods ({rest}"));
    }
    if let Some(rest) = s.strip_prefix("MOD 列表 (") {
        return Some(format!("Mod List ({rest}"));
    }
    if let Some(rest) = s.strip_prefix("MOD 预设方案 (") {
        return Some(format!("Mod Presets ({rest}"));
    }
    if let Some(rest) = s.strip_prefix("方案: ") {
        return Some(format!("Profile: {rest}"));
    }
    if let Some(rest) = s.strip_prefix("● 网关在线 · ") {
        return Some(format!("● Gateway Online · {rest}"));
    }
    if let Some(rest) = s.strip_prefix("P2P 直连拉取缺失 (") {
        return Some(format!("Sync Missing via P2P ({rest}"));
    }
    if let Some(rest) = s.strip_prefix("献祭收集包 (") {
        return Some(format!("Bundles ({rest}"));
    }
    if let Some(rest) = s.strip_prefix("活跃任务 (") {
        return Some(format!("Quests ({rest}"));
    }
    None
}

/// Lightweight zero-dependency Simplified -> Traditional Chinese character converter for UI labels.
pub fn to_zh_hant(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        out.push(simp_to_trad_char(ch));
    }
    out
}

fn simp_to_trad_char(c: char) -> char {
    match c {
        '页' => '頁', '实' => '實', '时' => '時', '库' => '庫', '联' => '聯', '机' => '機',
        '档' => '檔', '备' => '備', '编' => '編', '辑' => '輯', '体' => '體', '检' => '檢',
        '系' => '系', '统' => '統', '设' => '設', '启' => '啟', '动' => '動', '游' => '遊',
        '戏' => '戲', '停' => '停', '键' => '鍵', '双' => '雙', '开' => '開', '关' => '關',
        '闭' => '閉', '添' => '添', '后' => '後', '台' => '台', '查' => '查', '更' => '更',
        '扩' => '擴', '贴' => '貼', '图' => '圖', '视' => '視', '列' => '列', '表' => '表',
        '选' => '選', '择' => '擇', '高' => '高', '级' => '級', '返' => '返', '回' => '回',
        '滚' => '滾', '昨' => '昨', '天' => '天', '保' => '保', '护' => '護', '今' => '今',
        '日' => '日', '运' => '運', '势' => '勢', '气' => '氣', '农' => '農', '场' => '場',
        '收' => '收', '益' => '益', '献' => '獻', '祭' => '祭', '包' => '包', '离' => '離',
        '线' => '線', '缓' => '緩', '存' => '存', '读' => '讀', '写' => '寫', '数' => '數',
        '据' => '據', '导' => '導', '入' => '入', '出' => '出', '网' => '網', '络' => '絡',
        '连' => '連', '接' => '接', '通' => '通', '道' => '道', '单' => '單', '独' => '獨',
        '汉' => '漢', '化' => '化', '隔' => '隔', '匹' => '匹', '配' => '配', '简' => '簡',
        '繁' => '繁', '语' => '語', '言' => '言', '界' => '界', '面' => '面', '风' => '風',
        '格' => '格', '主' => '主', '题' => '題', '模' => '模', '组' => '組', '预' => '預',
        '案' => '案', '冲' => '衝', '突' => '突', '依' => '依', '赖' => '賴', '测' => '測',
        '报' => '報', '告' => '告', '错' => '錯', '误' => '誤', '故' => '故', '障' => '障',
        '修' => '修', '复' => '復', '退' => '退', '发' => '發', '放' => '放', '物' => '物',
        '品' => '品', '矿' => '礦', '鱼' => '魚', '类' => '類', '鉴' => '鑑', '装' => '裝',
        '饰' => '飾', '银' => '銀', '铱' => '銥', '钻' => '鑽', '币' => '幣', '钱' => '錢',
        '钟' => '鐘', '爷' => '爺', '评' => '評', '价' => '價', '计' => '計', '算' => '算',
        '器' => '器', '电' => '電', '充' => '充', '酿' => '釀', '酒' => '酒', '携' => '攜',
        '带' => '帶', '协' => '協', '议' => '議', '载' => '載', '传' => '傳', '输' => '輸',
        '齐' => '齊', '对' => '對', '仅' => '僅', '显' => '顯', '示' => '示', '隐' => '隱',
        '藏' => '藏', '终' => '終', '端' => '端', '短' => '短', '链' => '鏈', '截' => '截',
        '置' => '置', '顶' => '頂', '扫' => '掃', '描' => '描', '确' => '確', '认' => '認',
        '警' => '警', '弊' => '弊', '欢' => '歡', '迎' => '迎', '步' => '步', '骤' => '驟',
        '完' => '完', '成' => '成', '请' => '請', '点' => '點', '击' => '擊', '处' => '處',
        '理' => '理', '异' => '異', '常' => '常', '正' => '正', '无' => '無', '效' => '效',
        '态' => '態', '状' => '狀', '盘' => '盤', '速' => '速', '率' => '率', '硬' => '硬',
        '件' => '件', '内' => '內', '资' => '資', '源' => '源', '权' => '權', '限' => '限',
        '清' => '清', '空' => '空', '录' => '錄', '志' => '誌', '进' => '進', '度' => '度',
        '总' => '總', '项' => '項', '节' => '節', '杂' => '雜', '货' => '貨', '车' => '車',
        '书' => '書', '酱' => '醬', '绿' => '綠', '雷' => '雷', '晴' => '晴', '雪' => '雪',
        '馆' => '館', '核' => '核', '桃' => '桃', '果' => '果', '鸡' => '雞', '宠' => '寵',
        '浇' => '澆', '水' => '水', '满' => '滿', '心' => '心', '聊' => '聊', '礼' => '禮',
        '务' => '務', '剩' => '剩', '余' => '餘', '间' => '間', '冻' => '凍', '结' => '結',
        '跳' => '跳', '转' => '轉', '栏' => '欄', '搜' => '搜', '索' => '索', '词' => '詞',
        '条' => '條', '译' => '譯', '文' => '文', '版' => '版', '号' => '號', '升' => '升',
        '覆' => '覆', '盖' => '蓋', '致' => '致', '谢' => '謝',
        _ => c,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switches_between_zh_hans_zh_hant_and_english() {
        set_active_lang(AppLang::En);
        assert_eq!(localize_str("首页"), "Home");
        assert_eq!(localize_str("实时看板"), "Live HUD");
        assert_eq!(localize_str("MOD 库 (42)"), "Mods (42)");
        assert_eq!(tr("保存", "儲存", "Save"), "Save");

        set_active_lang(AppLang::ZhHant);
        assert_eq!(localize_str("系统设置"), "系統設置");
        assert_eq!(localize_str("实时看板"), "實時看板");
        assert_eq!(tr("保存", "儲存", "Save"), "儲存");

        set_active_lang(AppLang::ZhHans);
        assert_eq!(localize_str("系统设置"), "系统设置");
    }
}

fn lookup_regional_exact(lang: AppLang, s: &str) -> Option<&'static str> {
    match lang {
        AppLang::Fr => lookup_fr_exact(s),
        AppLang::Ru => lookup_ru_exact(s),
        AppLang::Es => lookup_es_exact(s),
        AppLang::Ja => lookup_ja_exact(s),
        AppLang::Ko => lookup_ko_exact(s),
        AppLang::De => lookup_de_exact(s),
        AppLang::PtBr => lookup_pt_br_exact(s),
        _ => None,
    }
}

fn lookup_fr_exact(s: &str) -> Option<&'static str> {
    Some(match s {
        "首页" => "Accueil",
        "农场看板" => "Tableau de ferme",
        "游戏实时看板" => "Tableau en direct",
        "MOD 库" => "Mods",
        "联机" => "Coop",
        "存档备份" => "Sauvegardes",
        "上帝编辑" => "Éditeur",
        "工具棚" => "Outils",
        "百科" => "Wiki",
        "系统设置" => "Paramètres",
        "启动游戏" => "Lancer le jeu",
        "停止游戏" => "Arrêter le jeu",
        "运行监控" => "Moniteur",
        "挂机与快捷控制" => "AFK et raccourcis",
        "定时挂机" => "AFK minuté",
        "冻结省电" => "Veille CPU",
        "立即冻结" => "Mettre en pause",
        "恢复运行" => "Reprendre",
        "回床保存退出" => "Dormir & Quitter",
        "立即回床保存" => "Dormir, sauver & quitter",
        "传送回床立刻睡眠，存档完成自动退出" => "Téléporte au lit, dort, sauvegarde et quitte",
        "局域网直连" => "Réseau local (LAN)",
        "P2P 打洞直连" => "P2P direct (STUN)",
        "Tailscale 异地组网" => "Réseau Tailscale",
        "双人联机 (1v1)" => "Duo (1v1)",
        "我要建房（房主）" => "Héberger (Hôte)",
        "我要加入（好友）" => "Rejoindre (Invité)",
        "复制联机码" => "Copier le code",
        "管理标签与分类" => "Gérer tags & catégories",
        "安装新版保留旧版" => "Conserver l'ancienne version",
        "标签" => "Tags",
        "版本" => "Versions",
        "设置" => "Réglages",
        "常规与语言" => "Général & Langue",
        "文件与路径" => "Fichiers & Chemins",
        "外观与主题" => "Apparence & Thèmes",
        "伴侣与工具" => "Compagnon & Outils",
        "Nexus 与更新" => "Nexus & Mises à jour",
        "日志与诊断" => "Journaux & Diagnostic",
        "界面语言 (Language)" => "Langue de l'interface",
        "界面音效（星露谷像素风提示音）" => "Effets sonores UI (style Stardew)",
        "查看更新日志" => "Notes de version",
        "立即检查更新" => "Vérifier les mises à jour",
        "正式版 (Stable)" => "Stable",
        "预览版 (Preview)" => "Aperçu (Preview)",
        "启动时自动检测更新" => "Vérifier au démarrage",
        "今日运势" => "Chance du jour",
        "天气" => "Météo",
        "出货箱" => "Boîte d'expédition",
        "资金" => "Or",
        "今日待办" => "Tâches du jour",
        "全部" => "Tous",
        "搜索" => "Rechercher",
        "刷新" => "Actualiser",
        "关闭" => "Fermer",
        "取消" => "Annuler",
        "完成" => "Terminé",
        "知道了" => "Compris",
        _ => return None,
    })
}

fn lookup_ru_exact(s: &str) -> Option<&'static str> {
    Some(match s {
        "首页" => "Главная",
        "农场看板" => "Ферма",
        "游戏实时看板" => "Монитор фермы",
        "MOD 库" => "Моды",
        "联机" => "Кооп",
        "存档备份" => "Бэкапы",
        "上帝编辑" => "Редактор",
        "工具棚" => "Инструменты",
        "百科" => "Вики",
        "系统设置" => "Настройки",
        "启动游戏" => "Запустить игру",
        "停止游戏" => "Остановить",
        "运行监控" => "Мониторинг",
        "挂机与快捷控制" => "AFK и управление",
        "定时挂机" => "Таймер AFK",
        "冻结省电" => "Заморозка CPU",
        "立即冻结" => "Заморозить",
        "恢复运行" => "Возобновить",
        "回床保存退出" => "Сон и выход",
        "立即回床保存" => "В кровать, сохр. и выйти",
        "传送回床立刻睡眠，存档完成自动退出" => "Телепорт в кровать, сон, сохранение и выход",
        "局域网直连" => "Локальная сеть (LAN)",
        "P2P 打洞直连" => "P2P напрямую (STUN)",
        "Tailscale 异地组网" => "Сеть Tailscale",
        "双人联机 (1v1)" => "Вдвоём (1v1)",
        "我要建房（房主）" => "Создать (Хост)",
        "我要加入（好友）" => "Присоединиться",
        "复制联机码" => "Копировать код",
        "管理标签与分类" => "Теги и категории",
        "安装新版保留旧版" => "Сохранять старую версию",
        "标签" => "Теги",
        "版本" => "Версии",
        "设置" => "Настр.",
        "常规与语言" => "Общие и язык",
        "文件与路径" => "Файлы и пути",
        "外观与主题" => "Темы и вид",
        "伴侣与工具" => "Компаньон и утилиты",
        "Nexus 与更新" => "Nexus и обновления",
        "日志与诊断" => "Логи и диагностика",
        "界面语言 (Language)" => "Язык интерфейса",
        "界面音效（星露谷像素风提示音）" => "Звуки интерфейса (Stardew)",
        "查看更新日志" => "Список изменений",
        "立即检查更新" => "Проверить обновления",
        "正式版 (Stable)" => "Стабильная (Stable)",
        "预览版 (Preview)" => "Превью (Preview)",
        "启动时自动检测更新" => "Проверять при запуске",
        "今日运势" => "Удача сегодня",
        "天气" => "Погода",
        "出货箱" => "Ящик отгрузки",
        "资金" => "Золото",
        "今日待办" => "Дела на сегодня",
        "全部" => "Все",
        "搜索" => "Поиск",
        "刷新" => "Обновить",
        "关闭" => "Закрыть",
        "取消" => "Отмена",
        "完成" => "Готово",
        "知道了" => "Понятно",
        _ => return None,
    })
}

fn lookup_es_exact(s: &str) -> Option<&'static str> {
    Some(match s {
        "首页" => "Inicio",
        "农场看板" => "Panel granja",
        "游戏实时看板" => "Panel en vivo",
        "MOD 库" => "Mods",
        "联机" => "Cooperativo",
        "存档备份" => "Respaldos",
        "上帝编辑" => "Editor",
        "工具棚" => "Herramientas",
        "百科" => "Wiki",
        "系统设置" => "Ajustes",
        "启动游戏" => "Iniciar juego",
        "停止游戏" => "Detener juego",
        "运行监控" => "Monitor",
        "挂机与快捷控制" => "AFK y control rápido",
        "定时挂机" => "AFK programado",
        "冻结省电" => "Congelar CPU",
        "立即冻结" => "Congelar ahora",
        "恢复运行" => "Reanudar",
        "回床保存退出" => "Dormir y salir",
        "立即回床保存" => "Ir a la cama y salir",
        "传送回床立刻睡眠，存档完成自动退出" => "Teletransporta a la cama, guarda y sale",
        "局域网直连" => "Red local (LAN)",
        "P2P 打洞直连" => "P2P directo (STUN)",
        "Tailscale 异地组网" => "Red Tailscale",
        "双人联机 (1v1)" => "Dúo (1v1)",
        "我要建房（房主）" => "Crear sala (Anfitrión)",
        "我要加入（好友）" => "Unirse (Invitado)",
        "复制联机码" => "Copiar código",
        "管理标签与分类" => "Etiquetas y categorías",
        "安装新版保留旧版" => "Conservar versión anterior",
        "标签" => "Etiquetas",
        "版本" => "Versiones",
        "设置" => "Ajustes",
        "常规与语言" => "General e Idioma",
        "文件与路径" => "Archivos y Rutas",
        "外观与主题" => "Apariencia y Temas",
        "伴侣与工具" => "Compañero y Utilidades",
        "Nexus 与更新" => "Nexus y Actualizaciones",
        "日志与诊断" => "Registros y Diagnóstico",
        "界面语言 (Language)" => "Idioma de la interfaz",
        "界面音效（星露谷像素风提示音）" => "Efectos de sonido UI",
        "查看更新日志" => "Registro de cambios",
        "立即检查更新" => "Buscar actualizaciones",
        "正式版 (Stable)" => "Estable (Stable)",
        "预览版 (Preview)" => "Vista previa (Preview)",
        "启动时自动检测更新" => "Comprobar al iniciar",
        "今日运势" => "Suerte de hoy",
        "天气" => "Clima",
        "出货箱" => "Caja de envíos",
        "资金" => "Oro",
        "今日待办" => "Tareas de hoy",
        "全部" => "Todos",
        "搜索" => "Buscar",
        "刷新" => "Actualizar",
        "关闭" => "Cerrar",
        "取消" => "Cancelar",
        "完成" => "Listo",
        "知道了" => "Entendido",
        _ => return None,
    })
}

fn lookup_ja_exact(s: &str) -> Option<&'static str> {
    Some(match s {
        "首页" => "ホーム",
        "农场看板" => "牧場ボード",
        "MOD 库" => "MOD管理",
        "联机" => "マルチプレイ",
        "存档备份" => "バックアップ",
        "上帝编辑" => "セーブ編集",
        "工具棚" => "ツール",
        "百科" => "Wiki",
        "系统设置" => "設定",
        "启动游戏" => "ゲーム起動",
        "停止游戏" => "終了",
        "回床保存退出" => "就寝して終了",
        "立即回床保存" => "ベッドへ移動し保存終了",
        "局域网直连" => "LAN接続",
        "P2P 打洞直连" => "P2P直接接続",
        "Tailscale 异地组网" => "Tailscale接続",
        "常规与语言" => "一般と言語",
        "文件与路径" => "ファイルと保存先",
        "外观与主题" => "外観とテーマ",
        "伴侣与工具" => "コンパニオン",
        "Nexus 与更新" => "Nexusと更新",
        "日志与诊断" => "ログと診断",
        "界面语言 (Language)" => "表示言語",
        "查看更新日志" => "更新履歴",
        "立即检查更新" => "更新を確認",
        "正式版 (Stable)" => "安定版 (Stable)",
        "预览版 (Preview)" => "プレビュー (Preview)",
        "管理标签与分类" => "タグとカテゴリ管理",
        "标签" => "タグ",
        "版本" => "バージョン",
        "关闭" => "閉じる",
        "完成" => "完了",
        _ => return None,
    })
}

fn lookup_ko_exact(s: &str) -> Option<&'static str> {
    Some(match s {
        "首页" => "홈",
        "农场看板" => "농장 보드",
        "MOD 库" => "모드 라이브러리",
        "联机" => "멀티플레이",
        "存档备份" => "세이브 백업",
        "上帝编辑" => "에디터",
        "工具棚" => "도구함",
        "百科" => "위키",
        "系统设置" => "설정",
        "启动游戏" => "게임 시작",
        "停止游戏" => "종료",
        "回床保存退出" => "취침 저장 후 종료",
        "立即回床保存" => "침대로 이동 후 저장 종료",
        "局域网直连" => "LAN 직결",
        "P2P 打洞直连" => "P2P 직접 연결",
        "Tailscale 异地组网" => "Tailscale 연결",
        "常规与语言" => "일반 및 언어",
        "文件与路径" => "파일 및 경로",
        "外观与主题" => "테마 및 외관",
        "伴侣与工具" => "컴패니언 도구",
        "Nexus 与更新" => "Nexus 및 업데이트",
        "日志与诊断" => "로그 및 진단",
        "界面语言 (Language)" => "인터페이스 언어",
        "查看更新日志" => "업데이트 내역",
        "立即检查更新" => "업데이트 확인",
        "正式版 (Stable)" => "안정판 (Stable)",
        "预览版 (Preview)" => "프리뷰 (Preview)",
        "管理标签与分类" => "태그 및 분류 관리",
        "标签" => "태그",
        "版本" => "버전",
        "关闭" => "닫기",
        "完成" => "완료",
        _ => return None,
    })
}

fn lookup_de_exact(s: &str) -> Option<&'static str> {
    Some(match s {
        "首页" => "Startseite",
        "农场看板" => "Hof-Übersicht",
        "MOD 库" => "Mods",
        "联机" => "Koop",
        "存档备份" => "Backups",
        "上帝编辑" => "Editor",
        "工具棚" => "Werkzeuge",
        "百科" => "Wiki",
        "系统设置" => "Einstellungen",
        "启动游戏" => "Spiel starten",
        "停止游戏" => "Beenden",
        "回床保存退出" => "Schlafen & Beenden",
        "立即回床保存" => "Ins Bett, speichern & raus",
        "局域网直连" => "LAN-Verbindung",
        "P2P 打洞直连" => "P2P-Direkt (STUN)",
        "Tailscale 异地组网" => "Tailscale-Netz",
        "常规与语言" => "Allgemein & Sprache",
        "文件与路径" => "Dateien & Pfade",
        "外观与主题" => "Design & Themes",
        "伴侣与工具" => "Begleiter & Tools",
        "Nexus 与更新" => "Nexus & Updates",
        "日志与诊断" => "Protokolle & Diagnose",
        "界面语言 (Language)" => "Sprache",
        "查看更新日志" => "Änderungsprotokoll",
        "立即检查更新" => "Nach Updates suchen",
        "正式版 (Stable)" => "Stabil (Stable)",
        "预览版 (Preview)" => "Vorschau (Preview)",
        "管理标签与分类" => "Tags & Kategorien",
        "标签" => "Tags",
        "版本" => "Versionen",
        "关闭" => "Schließen",
        "完成" => "Fertig",
        _ => return None,
    })
}

fn lookup_pt_br_exact(s: &str) -> Option<&'static str> {
    Some(match s {
        "首页" => "Início",
        "农场看板" => "Painel da Fazenda",
        "MOD 库" => "Mods",
        "联机" => "Cooperativo",
        "存档备份" => "Backups",
        "上帝编辑" => "Editor",
        "工具棚" => "Ferramentas",
        "百科" => "Wiki",
        "系统设置" => "Configurações",
        "启动游戏" => "Iniciar Jogo",
        "停止游戏" => "Parar",
        "回床保存退出" => "Dormir e Sair",
        "立即回床保存" => "Ir pra cama, salvar e sair",
        "局域网直连" => "Rede Local (LAN)",
        "P2P 打洞直连" => "P2P Direto (STUN)",
        "Tailscale 异地组网" => "Rede Tailscale",
        "常规与语言" => "Geral e Idioma",
        "文件与路径" => "Arquivos e Pastas",
        "外观与主题" => "Aparência e Temas",
        "伴侣与工具" => "Companion e Ferramentas",
        "Nexus 与更新" => "Nexus e Atualizações",
        "日志与诊断" => "Logs e Diagnóstico",
        "界面语言 (Language)" => "Idioma da Interface",
        "查看更新日志" => "Notas da Versão",
        "立即检查更新" => "Verificar Atualizações",
        "正式版 (Stable)" => "Estável (Stable)",
        "预览版 (Preview)" => "Prévia (Preview)",
        "管理标签与分类" => "Tags e Categorias",
        "标签" => "Tags",
        "版本" => "Versões",
        "关闭" => "Fechar",
        "完成" => "Concluir",
        _ => return None,
    })
}
