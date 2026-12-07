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
