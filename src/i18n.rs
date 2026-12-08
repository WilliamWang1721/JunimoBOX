use std::borrow::Cow;
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppLang {
    ZhHans = 0,
    ZhHant = 1,
    En = 2,
}

impl AppLang {
    pub fn from_code(code: &str) -> Self {
        let low = code.trim().to_lowercase();
        if low.starts_with("en") {
            Self::En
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
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::ZhHans => "简体中文",
            Self::ZhHant => "繁體中文",
            Self::En => "English",
        }
    }

    pub fn all() -> [Self; 3] {
        [Self::ZhHans, Self::ZhHant, Self::En]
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
        AppLang::En => en,
    }
}

/// Fast UI string localizer used across navigation tabs, page banners, buttons, badges, and headings.
/// - `ZhHans`: zero-copy passthrough
/// - `ZhHant`: exact Traditional Chinese phrase map + lightweight Simplified->Traditional character conversion
/// - `En`: comprehensive idiomatic English phrase & prefix map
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
        "上帝编辑" => "God Mode",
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
        "磁贴管理 · 汉化合并 · 依赖检查" => "Tiles · Translations · Dependencies",
        "游戏实时浮屏看板" => "Live Companion Dashboard",
        "当天运势 · 明日天气 · 农场收益 · NPC 与献祭收集包 · 存档未变离线可读" => "Daily Luck · Weather · Revenue · NPCs & Bundles · Offline Save Cache",
        "JunimoBox 专属直连 · 自动交换双方 Mod 清单校验差异" => "Zero-Server P2P · Auto Mod Diff & Direct UDP Sync",
        "存档备份与回滚" => "Save Backup & Rollback",
        "点击卡片即可切换策略 · 自动保护防坏档" => "Auto Protection · One-Click Yesterday Rollback",
        "上帝编辑器" => "God Mode Editor",
        "仿游戏内界面可视化调节 · 自动保护存档" => "Live UpdateTicked Editing · Item Spawner",
        "存档体检 · Stardew Checkup" => "Save Checkup",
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
        "返回傻瓜编辑" => "Back to God Mode",
        "关闭上帝模式" => "Disable God Mode",
        "开启上帝模式（作弊模式）" => "Enable God Mode (Cheat)",
        "确认开启上帝模式" => "Confirm Enable God Mode",
        "取消，保持关闭" => "Cancel, Keep Off",
        "作弊提示" => "Cheat Warning",
        "确认开启上帝模式（作弊模式）？" => "Enable God Mode (Cheat Mode)?",
        "上帝模式（作弊模式）当前未开启" => "God Mode (Cheat Mode) is Disabled",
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
        "欢迎来到 JunimoBox" => "Welcome to JunimoBox",
        "1. 游戏与存档" => "1. Game & Saves",
        "2. SMAPI与伴生" => "2. SMAPI & Mod",
        "3. 基础前置 Mod" => "3. Base Mods",
        "4. 备份与 Nexus" => "4. Backup & Nexus",
        "5. 性能体检" => "5. Perf Check",

        // Settings Panels
        "界面语言 (Language)" => "Language / 界面语言",
        "JunimoBox 伴生 MOD 与统一网关" => "JunimoBox Companion Mod & Gateway",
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
        "上帝模式（作弊模式 · 实时属性与物品发放）" => "God Mode (Cheat · Live Stats & Item Spawner)",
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
        _ => return None,
    })
}

fn translate_en_dynamic(s: &str) -> Option<String> {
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
        '页' => '頁', '实' => '實', '时' => '時', '库' => '庫', '联' => '聯',
        '机' => '機', '档' => '檔', '备' => '備', '编' => '編', '辑' => '輯',
        '体' => '體', '检' => '檢', '系' => '系', '统' => '統', '设' => '設',
        '启' => '啟', '动' => '動', '游' => '遊', '戏' => '戲', '停' => '停',
        '键' => '鍵', '双' => '雙', '开' => '開', '关' => '關', '闭' => '閉',
        '添' => '添', '后' => '後', '台' => '台', '查' => '查', '更' => '更',
        '扩' => '擴', '贴' => '貼', '图' => '圖', '视' => '視', '列' => '列',
        '表' => '表', '选' => '選', '择' => '擇', '高' => '高', '级' => '級',
        '返' => '返', '回' => '回', '滚' => '滾', '昨' => '昨', '天' => '天',
        '保' => '保', '护' => '護', '今' => '今', '日' => '日', '运' => '運',
        '势' => '勢', '气' => '氣', '农' => '農', '场' => '場', '收' => '收',
        '益' => '益', '献' => '獻', '祭' => '祭', '包' => '包', '离' => '離',
        '线' => '線', '缓' => '緩', '存' => '存', '读' => '讀', '写' => '寫',
        '数' => '數', '据' => '據', '导' => '導', '入' => '入', '出' => '出',
        '网' => '網', '络' => '絡', '连' => '連', '接' => '接', '通' => '通',
        '道' => '道', '单' => '單', '独' => '獨', '汉' => '漢', '化' => '化',
        '隔' => '隔', '匹' => '匹', '配' => '配', '简' => '簡', '繁' => '繁',
        '语' => '語', '言' => '言', '界' => '界', '面' => '面', '风' => '風',
        '格' => '格', '主' => '主', '题' => '題', '模' => '模', '组' => '組',
        '预' => '預', '案' => '案', '冲' => '衝', '突' => '突', '依' => '依',
        '赖' => '賴', '检' => '檢', '测' => '測', '报' => '報', '告' => '告',
        '错' => '錯', '误' => '誤', '故' => '故', '障' => '障', '修' => '修',
        '复' => '復', '退' => '退', '发' => '發', '放' => '放', '物' => '物',
        '品' => '品', '矿' => '礦', '鱼' => '魚', '类' => '類', '鉴' => '鑑',
        '装' => '裝', '饰' => '飾', '银' => '銀', '铱' => '銥', '钻' => '鑽',
        '币' => '幣', '钱' => '錢', '钟' => '鐘', '爷' => '爺', '评' => '評',
        '价' => '價', '计' => '計', '算' => '算', '器' => '器', '电' => '電',
        '充' => '充', '酿' => '釀', '酒' => '酒', '携' => '攜', '带' => '帶',
        '协' => '協', '议' => '議', '载' => '載', '传' => '傳', '输' => '輸',
        '齐' => '齊', '对' => '對', '仅' => '僅', '显' => '顯', '示' => '示',
        '隐' => '隱', '藏' => '藏', '终' => '終', '端' => '端', '短' => '短',
        '链' => '鏈', '截' => '截', '置' => '置', '顶' => '頂', '扫' => '掃',
        '描' => '描', '确' => '確', '认' => '認', '警' => '警', '弊' => '弊',
        '欢' => '歡', '迎' => '迎', '步' => '步', '骤' => '驟', '完' => '完',
        '成' => '成', '请' => '請', '点' => '點', '击' => '擊', '处' => '處',
        '理' => '理', '异' => '異', '常' => '常', '正' => '正', '无' => '無',
        '效' => '效', '态' => '態', '状' => '狀', '盘' => '盤', '速' => '速',
        '率' => '率', '硬' => '硬', '件' => '件', '内' => '內', '资' => '資',
        '源' => '源', '权' => '權', '限' => '限', '清' => '清', '空' => '空',
        '录' => '錄', '志' => '誌', '进' => '進', '度' => '度', '总' => '總',
        '项' => '項', '节' => '節', '杂' => '雜', '货' => '貨', '车' => '車',
        '书' => '書', '酱' => '醬', '绿' => '綠', '雷' => '雷', '晴' => '晴',
        '雪' => '雪', '馆' => '館', '核' => '核', '桃' => '桃', '果' => '果',
        '实' => '實', '鸡' => '雞', '宠' => '寵', '动' => '動', '浇' => '澆',
        '水' => '水', '满' => '滿', '心' => '心', '聊' => '聊', '礼' => '禮',
        '务' => '務', '剩' => '剩', '余' => '餘', '间' => '間', '冻' => '凍',
        '结' => '結', '跳' => '跳', '转' => '轉', '栏' => '欄', '搜' => '搜',
        '索' => '索', '词' => '詞', '条' => '條', '页' => '頁', '译' => '譯',
        '文' => '文', '版' => '版', '号' => '號', '升' => '升', '覆' => '覆',
        '盖' => '蓋', '致' => '致', '谢' => '謝', '开' => '開', '源' => '源',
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
