# JunimoBox 主题接入标准 v1.0（Theme Standard）

JunimoBox 支持**双引擎主题架构**：默认启动始终加载内置的「星露谷主题（Rust + egui 原生）」，同时内置基于 React + shadcn/ui 构建的「简约主题」，并向社区开放统一的第三方主题包接入规范。

---

## 1. 主题存放目录

- **macOS / Linux**：`~/.junimobox/themes/<theme-id>/`
- **Windows**：`%APPDATA%\JunimoBox\themes\<theme-id>\`
- **便携模式**：`<程序目录>/JunimoBoxData/themes/<theme-id>/`

用户可通过「系统设置 → 外观与主题 → 安装主题 (.zip) / 安装主题文件夹」一键校验并导入，无需手动解压。

---

## 2. 清单文件规范（`theme.json`）

每个主题包根目录（或单层子目录）必须包含合法的 `theme.json`：

```json
{
  "schema_version": 1,
  "id": "my-custom-theme",
  "name": "我的极简主题",
  "version": "1.0.0",
  "author": "YourName",
  "description": "一句话说明主题风格",
  "engine": "web-bridge",
  "entry": "dist/index.html",
  "tags": ["极简", "React"]
}
```

### 字段校验规则
| 字段 | 必填 | 说明 |
|---|---|---|
| `schema_version` | 是 | 固定为 `1` |
| `id` | 是 | 仅允许 `[a-zA-Z0-9_-]`，不可与系统保留 ID（`stardew-native`、`minimal-shadcn`）冲突 |
| `name` | 是 | 设置页展示名称 |
| `version` | 是 | 语义化版本号（如 `1.0.0`） |
| `author` | 是 | 作者名或组织名 |
| `engine` | 是 | `"native-egui"` 或 `"web-bridge"` |
| `entry` | `web-bridge` 必填 | 相对入口文件路径（如 `"dist/index.html"`，禁止包含 `..`） |
| `native_tokens` | `native-egui` 可选 | 原生界面实时配色与圆角覆写对象 |

---

## 3. 两种引擎接入方式

### 方式 A：`native-egui`（零前端代码，纯 JSON 令牌主题）
适合快速定制 Rust 原生界面的配色、边框与圆角，切换后在原窗口内即时热生效：

```json
{
  "schema_version": 1,
  "id": "nord-slate",
  "name": "北欧灰蓝（原生）",
  "version": "1.0.0",
  "author": "Community",
  "description": "低饱和度护眼配色",
  "engine": "native-egui",
  "native_tokens": {
    "desk_bg": "#ECEFF4",
    "panel_bg": "#F8FAFC",
    "card_bg": "#FFFFFF",
    "ink_primary": "#1E293B",
    "accent_primary": "#3B82F6",
    "border_color": "#CBD5E1",
    "corner_radius": 6.0
  }
}
```

### 方式 B：`web-bridge`（React / Vue / Svelte + shadcn/ui 等任意前端主题）
适合完全重构视觉与组件体系（如内置的 `themes/minimal-shadcn/`），无需捆绑 Electron，由 Rust 内置轻量本地 HTTP Bridge 托管静态资源并提供统一 API：

| 接口 | 方法 | 说明 |
|---|---|---|
| `/api/v1/state` | `GET` | 获取实时快照（版本号、当前主题、Mod 列表、KPI 统计、配置项、已安装主题列表） |
| `/api/v1/themes` | `GET` | 获取系统内置与用户安装的完整主题清单 |
| `/api/v1/action` | `POST` | 下发核心操作指令（`select_theme` / `toggle_mod` / `set_wiki_lang` / `launch_game` / `open_themes_dir` / `refresh_mods`） |
| `/api/v1/wiki/search?lang=zh&q=...` | `GET` | 通过 Rust MediaWiki API 客户端检索星露谷百科词条 |
| `/api/v1/wiki/page?lang=zh&title=...&refresh=0` | `GET` | 拉取结构化 Wiki 富文本 AST（Infobox、段落、表格、列表、图片、跨语言链接） |
| `/api/v1/wiki/image?url=...` | `GET` | 读取本地磁盘缓存的 Wiki 图片（免跨域、支持离线） |

---

## 4. 打包与分发

将包含 `theme.json`（及 `dist/` 静态构建产物）的文件夹直接压缩为 `.zip` 即可分发。用户在 JunimoBox「系统设置 → 外观与主题」点击「安装主题 (.zip)」即可完成校验、安装与切换。

## macOS 经典标题栏：启用默认值前的验收

仅在**禁用外网、无个人数据、带图形会话的临时 Mac** 上操作。没有相应环境就跳过并记为未验证，保持系统标题栏默认开启。仅修改 HOME 不能隔离剪贴板、系统偏好或外网；应用启动还会检查 SMAPI。无需辅助功能授权、登录或系统截屏权限。

1. 用已缓存的依赖从仓库根目录执行以下命令。锁定的 eframe 0.31.1 Glow 测试构建会在第二次渲染后导出自己的帧缓冲并退出。**不要**对发布包设置 `EFRAME_SCREENSHOT_TO`。
   ```bash
   set -eu
   tmp=$(mktemp -d)
   mkdir -p "$tmp/.junimobox"
   version=$(awk -F'"' '/^version = / {print $2;exit}' Cargo.toml)
   cat > "$tmp/.junimobox/config.json" <<JSON
   {"onboarding_dismissed":true,"active_theme_id":"stardew-native","mac_classic_titlebar":true,"auto_check_updates":false,"check_game_updates_on_start":false,"last_seen_changelog_version":"$version"}
   JSON
   cargo test --locked --offline mac_chrome
   cargo build --locked --offline --target-dir "$tmp/build" --features eframe/__screenshot
   HOME="$tmp" EFRAME_SCREENSHOT_TO="$tmp/title.png" python3 -c 'import subprocess,sys; subprocess.run([sys.argv[1]],timeout=30,check=True)' "$tmp/build/debug/junimobox"
   test -s "$tmp/title.png"
   echo "$tmp/title.png"
   ```
2. 核对左上角只有一份祝尼魔和标题，右侧内容没有新增顶栏。PNG 不包含系统窗口边框，也不能验证原生事件。
3. 同一临时环境中用 `HOME="$tmp" "$tmp/build/debug/junimobox"` 交互检查：悬停、Tab 聚焦、减少动画、最小化/恢复、绿色全屏/退出全屏、拖动空白处、边缘缩放、系统菜单和 ⌘Q。重开引导、切换主题、打开模组详情，确认按钮仍可用且不盖住内容。仅用测试游戏验证关闭/⌘Q 警告，取消后游戏仍在运行。
4. 关闭自定义标题栏，正常退出再启动，确认系统控件恢复。全新配置首次引导必须保留原生标题栏。销毁临时环境。
