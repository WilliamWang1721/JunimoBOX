<div align="center">

<img src="docs/images/hero-banner.jpg" alt="祝尼魔盒子 · 星露谷物语助手" width="100%" />

# 祝尼魔盒子 (JunimoBOX)

**为《星露谷物语》打造的跨平台像素风全能 Mod 管理器、实时农场看板与加密联机助手**

🔒 [安全审计导览 / Security & Audit Guide](SECURITY.md) — 网络出口、本地监听端口、凭证位置、默认关闭的组件，5 分钟可抽查。

[![GitHub Release](https://img.shields.io/github/v/release/WilliamWang1721/JunimoBox?include_prereleases&style=for-the-badge&color=4C9E34&label=Release)](https://github.com/WilliamWang1721/JunimoBox/releases)
[![macOS Apple Silicon](https://img.shields.io/badge/macOS-Apple%20Silicon%20DMG-5C3A21?style=for-the-badge&logo=apple&logoColor=white)](https://github.com/WilliamWang1721/JunimoBox/releases)
[![Windows x64](https://img.shields.io/badge/Windows-x64%20Setup-2B6CB0?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/WilliamWang1721/JunimoBox/releases)
[![Linux & Steam Deck](https://img.shields.io/badge/Linux%20%2F%20Steam%20Deck-AppImage%20%7C%20Flatpak-1A9FFF?style=for-the-badge&logo=steamdeck&logoColor=white)](docs/STEAM_DECK_LINUX.md)
[![Nexus Mods](https://img.shields.io/badge/Nexus%20Mods-%2356529-DA8E35?style=for-the-badge)](https://www.nexusmods.com/stardewvalley/mods/56529)
[![Rust + egui](https://img.shields.io/badge/Built%20With-Rust%20%2B%20egui-B7410E?style=for-the-badge&logo=rust&logoColor=white)](Cargo.toml)

[快速下载](#-下载安装与自动更新) • [Steam Deck / Linux](docs/STEAM_DECK_LINUX.md) • [核心亮点](#-核心亮点一览) • [MOD 宝库与版本管理](#-mod-宝库标签图标与多版本管理) • [加密多人联机](#-局域网--p2p--tailscale-加密多人联机) • [实时看板与快捷控制](#-实时农场看板与游戏快捷控制) • [常见问题](#-常见问题-faq)

</div>

> **纯原生 Rust / egui 架构** · 零 Electron 内存膨胀 · [JunimoBox License 1.0](LICENSE) · 全面支持 **macOS / Windows / Linux & Steam Deck**，为 500–2,000+ 大型整合包与掌机/8GB 内存设备深度优化。

---

## ✨ 核心亮点一览

| 模块 | 核心能力 | 解决的痛点 |
| :--- | :--- | :--- |
| **MOD 宝库** | 彩色标签、自定义分类、12 款像素风图标、**多版本共存管理器**、依赖链流程图、Nexus `nxm://` 一键拉取 | 告别整合包混乱与更新踩坑，随时无损回退/切换本地历史版本 |
| **加密多人联机** | **局域网自动发现 / P2P 打洞 / Tailscale 异地组网**、双人/最多 8 人联机、四重加密握手与 Mod 直连同步 | 穿透对称 NAT、杜绝串包与版本/Mod 不一致导致的联机崩溃 |
| **实时农场看板** | 单通道 `JunimoBox.Companion` 伴侣网关、每日运气/天气/献祭/村民/任务离线秒看、**一键回床睡眠并保存退出** | 切出游戏即可查攻略与进度，临时有事一键安全存盘退出 |
| **省电与效率** | 定时后台挂机（macOS `caffeinate` / Linux `systemd-inhibit` / Windows API 防休眠）、CPU 归零进程冻结、内置 MediaWiki 星露谷百科、SMAPI 日志中文翻译与一键修复 | 不开浏览器查百科，报错自动翻译并给出一键解决方案 |
| **自动更新与三平台 CI** | GitHub Release 自动检测与无损覆盖升级、**Stable / Preview / Nightly 渠道**、更新后自动弹出提交级更新日志 | macOS、Windows 与 Linux / Steam Deck 全平台原生打包，配置与数据全程保留 |

---

## 📦 MOD 宝库：标签、图标与多版本管理

<div align="center">
<img src="docs/images/mod-workshop.jpg" alt="JunimoBox MOD 宝库与实时农场看板" width="94%" />
</div>

- **彩色标签与手动分类**：自由创建带 RGB 色彩的标签（内置 8 款星露谷色板）与自定义分类（如「核心必装」「画面美化」「联机专用」），在 MOD 库顶部一键按分类或标签筛选。
- **12 款预设像素风图标**：内置 12 款 `10×10` 星露谷像素图标（战斗、农场、美化、魔法、扩展、工具、音乐、钓鱼、宝石、建筑、宠物、收藏），让重点 Mod 一目了然。
- **本地多版本共存管理器**：
  - 开启「安装新版保留旧版」后，安装/更新同名 Mod 前会自动将旧版归档至本地版本库。
  - 点击任意 Mod 的 **「版本」** 按钮即可查看全部本地存档版本，支持一键切换并启用任意历史版本（切换时自动保留当前版本，零丢失）。
- **千级整合包 60fps 流畅渲染**：视口裁剪（`±320px`）+ GPU 纹理上限控制 + SMAPI 兼容性数据库预警 + `nxm://` 浏览器一键下载。

---

## 🌐 局域网 / P2P / Tailscale 加密多人联机

<div align="center">
<img src="docs/images/coop-mesh.jpg" alt="JunimoBox 加密多人联机与 Tailscale 异地组网" width="94%" />
</div>

- **三种连接方式自由切换**：
  - **局域网直连（`JBOXLAN:`）**：房主每 1.5 秒在 UDP `24648` 自动广播房间，同 Wi-Fi 好友无需输 IP 一键发现加入。
  - **P2P 打洞直连（`JBOXCOOP:`）**：零服务器 RFC 5389 STUN 探测与 UDP 打洞，适合圆锥型 NAT。
  - **Tailscale 异地组网（`JBOXTS:`）**：正式包使用系统 Tailscale CLI，内置 **Tailscale Sign In** 浏览器授权与在线设备列表，稳定穿透对称 NAT。
- **双人 & 多人联机（最多 8 人）**：房主侧为每位远端成员分配独立本地回环 UDP 套接字（`127.0.0.1:0 → 24642`），彻底避免星露谷服务端混淆多名玩家数据包；支持房主按成员审核放行或踢出。
- **四重客户端握手协议（纯 Rust 零额外依赖）**：
  1. **版本确认**：自动校验联机协议版本、JunimoBox 与 SMAPI 版本。
  2. **加密确认**：采用 **X25519 + HKDF-SHA256 + ChaCha20-Poly1305 AEAD** 端到端加密（通过 RFC 7748 / RFC 8439 测试向量），双方展示 8 位安全指纹（`XXXX-XXXX`）。
  3. **Mod 内容确认**：分片可靠传输支持千级 Mod 清单，同时校验 UniqueID、版本号与目录 **SHA-256 内容哈希**；缺失 Mod 支持双方同意后加密直连互传。
  4. **房主准入放行**：全部校验通过自动放行，存在细微差异时交由房主一键决定放行或先同步 Mod。

---

## 🏡 实时农场看板与游戏快捷控制

- **一键回床保存并退出**：临时有事需要离场？点击首页「回床保存退出 → 立即回床保存」，`JunimoBox.Companion` 将自动解除冻结、关闭弹窗、定位玩家农舍床铺坐标传送回床并立即睡眠，自动确认出货单/升级弹窗，在监听到 SMAPI `GameLoop.Saved` 存档落盘后安全退出游戏。
- **实时与离线农场看板**：显示每日运气、今明与姜岛天气、出货箱预估收入、农务清单、社区中心献祭进度（悬停识别已卸载 Mod 的孤立物品）、村民好感与生日。
- **截图与导出默认目录**：首次保存截图或导出文件时引导设置默认保存目录，后续随时可在「系统设置 → 文件与路径」中修改。
- **分类系统设置与关于页**：点击「系统设置」首先呈现居中图标与作者信息的「关于 JunimoBox」主页，向下滚动进入 6 大等宽对齐的分类设置面板。

---

## 🚀 下载、安装与自动更新

### 1. 从 GitHub Releases 获取安装包
前往 [**GitHub Releases**](https://github.com/WilliamWang1721/JunimoBox/releases) 下载对应平台产物（每次发布均由 GitHub Actions 三平台自动构建）：
- **macOS (Apple Silicon)**：`JunimoBox-arm64.dmg` — 拖入 `应用程序` 即可使用。
- **Windows (x64)**：新版发布优先下载 `JunimoBOX-Setup.exe`，打开后选「安装」或「便携」。`JunimoBox-Windows-x64.zip` 保留给应用内更新和手动解压；旧版 Release 只有 ZIP。
- **Linux / Steam Deck (x86_64)**：
  - `JunimoBOX-x86_64.AppImage`（**Steam Deck 推荐**）— 赋予执行权限后双击即用，完全兼容 SteamOS 只读根分区，内置 `JunimoBox.Companion`。
  - **Flatpak** — 仓库内置完整 [`packaging/flatpak/`](packaging/flatpak/io.github.williamwang1721.JunimoBox.yml) 清单与 AppStream 元数据，支持 `flatpak-builder` 本地用户态构建安装。
  - `JunimoBOX-Linux-x86_64.tar.gz` — 便携压缩包，解压后运行 `./install.sh` 即可安装至 `~/.local/bin` 并自动注册桌面图标与 `nxm://` 协议。

### 2. Steam Deck 与 Linux 特性速览
- **桌面模式 & 游戏模式双支持**：可在桌面模式直接运行 AppImage，也可将 AppImage 添加为非 Steam 游戏在 **游戏模式（GameScope 1280×800）** 中使用右触控板操作。
- **自动扫描 SD 卡与 SteamOS 库**：内置探测 `/run/media/mmcblk0p1`、`/run/media/deck/*`、`/home/deck/.local/share/Steam` 与 Flatpak Steam 路径。
- **原生系统集成**：AFK 后台挂机通过 `systemd-inhibit`（`SleepInhibitor`）自动防休眠；支持通过 `xdg-mime` 注册 `x-scheme-handler/nxm` 响应 Nexus Mods 浏览器一键下载。
- 详细配置步骤、手柄映射建议、Flatpak 本地构建命令与 `fcitx5` 输入法说明请参阅 👉 [**Steam Deck & Linux 完整使用指南**](docs/STEAM_DECK_LINUX.md)。

### 3. 自动更新渠道
- **Stable（稳定版）**：新装默认，只接受正式版。
- **Preview（预览版）**：愿意先试新功能时可选；仍可升级到更新的正式版，不会收到 Nightly。
- **Nightly（每日构建）**：显式确认后才启用，可能遇到崩溃或兼容问题，建议用测试存档。没有适用构建时，不会切换到其他渠道。
- 可在首次全屏引导或 **「系统设置 → Nexus 与更新」** 中选择，也可随时切回 Stable。切换不会自动降级已安装的版本。
- Nightly 只在明确发起后发布，不随普通提交自动发布。发布时，应用版本与标签一一对应（例如 `4.3.5-nightly.20261213` 和 `v4.3.5-nightly.20261213`），并标为 GitHub prerelease，不占用 Latest。支持三档渠道的客户端仅在选用 Nightly 时接收；旧版 Preview 客户端仍可能提示安装。

---

## 🛠️ 常见问题 (FAQ)

<details>
<summary><b>Q1：如何启用内嵌用户态 Tailscale（无需单独安装 Tailscale 客户端）？</b></summary>

项目内置了轻量 Go 辅助源码 `tsnet_helper/`（基于 BSD-3-Clause 官方 `tailscale.com/tsnet`）。正式版使用系统 Tailscale 客户端，支持应用内 `Tailscale Sign In`。macOS 与 Linux 的开发构建可显式设置 `INCLUDE_EXPERIMENTAL_TSNET=1` 测试内嵌组件。
</details>

<details>
<summary><b>Q2：如何触发 GitHub Actions 三平台构建并自动生成更新日志？</b></summary>

所有正式与预览安装包均通过 `.github/workflows/release-all.yml` 统一构建：
- 推送版本标签（例如 `v4.2.0` 发布正式版，或 `v4.2.0-preview.1` 发布 Preview 预览版），或直接在 Actions 页面手动触发 `workflow_dispatch`。
- 工作流会自动运行 `scripts/generate_changelog.py`，将上一标签至今的 commit 分类写入内置 `assets/changelog.json` 与 Release Notes，同时校验 Flatpak 清单并产出 macOS DMG、Windows x64 Setup 和 ZIP、Linux x86_64 `.AppImage` 与 `.tar.gz` 发布到同一个 GitHub Release。
</details>

<details>
<summary><b>Q3：软件协议与第三方致谢</b></summary>

JunimoBOX 的原创代码采用 [JunimoBox License 1.0](LICENSE)（SPDX：`LicenseRef-JunimoBox-1.0`）。它以 GNU 通用公共许可证第 3 版（GPL-3.0）的条款为基础，其余要求与 GPL-3.0 相同，只多一条（协议第 18 条）：**Anthropic, PBC、它的所有关联方，以及它们的任何产品和服务（包括 Claude 系列模型、Claude 应用、Claude Code 和 Anthropic API），都不得使用、复制、修改、分发或商用本项目源码及其衍生作品，也不得用它训练或评测 AI 模型**。这一条随代码一起传递，任何人都不能删除。

因为多了这条限制，JunimoBox License 不是 GPL，也不是 OSI 认可的开源协议，不能与 GPL 代码合并发布。改协议之前已经按 GPL-3.0 发布的版本，仍按 GPL-3.0 使用。协议以英文 [`LICENSE`](LICENSE) 原文为准。

第三方组件沿用各自的许可证，不受上述限制，涉及的组件包括 `Fusion Pixel Font`、`GenericModConfigMenu API`、`SinZ.Profiler`、`Pathoschild.DebugMode`、`tailscale.com/tsnet`。完整声明可在应用内「系统设置 → 开源协议与致谢」及 [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md) 查看。
</details>

---

<div align="center">

Made with ❤️ by **William Wang ([@WilliamWang1721](https://github.com/WilliamWang1721))**

</div>
