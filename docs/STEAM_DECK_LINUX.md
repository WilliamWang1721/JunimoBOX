# Steam Deck & Linux 使用指南

JunimoBOX 采用纯原生 Rust + egui 架构，完整支持 **Steam Deck（SteamOS 3.x 只读系统）** 及主流 Linux 发行版（Ubuntu、Fedora、Arch、Bazzite 等），无需修改只读根文件系统，也不依赖 Electron。

---

## 1. AppImage 一键运行（Steam Deck 推荐）

普通用户只需下载 [GitHub Releases](https://github.com/WilliamWang1721/JunimoBox/releases) 中的 **`JunimoBOX-x86_64.AppImage`**（包括 Steam Deck）。不需要解压，也不需要管理员权限：

1. 在桌面模式下，右键下载的文件 → **属性 → 权限 → 允许作为程序执行**，再双击打开。Steam Deck 的文件管理器也可能把这个选项显示为 **Is Executable**。浏览器下载后通常不会自动设可执行权限，只需设置一次。
2. 在首次向导的存储方式页面，保持「标准本机模式」，点击 **安装到应用菜单**。以后从应用菜单启动即可。安装只写入当前用户的应用目录，不移动原有配置，不修改星露谷存档，也不接管 Nexus 链接的默认处理。安装成功后可以删除下载目录里的那份 AppImage；使用应用菜单打开的新副本接收应用内更新。
3. 不想安装？继续运行下载的 AppImage 即可。若选了 **便携模式**，重启后软件数据会放到 AppImage 同级的 `JunimoBoxData/`。换电脑时，把 AppImage 和这个文件夹一起复制；游戏自己的存档不会被移动。

如果 AppImage 提示 FUSE 不可用，可以从同一目录用下列命令启动，不用修改系统。由该次启动创建的菜单入口会记住此兼容方式：

```bash
chmod +x JunimoBOX-x86_64.AppImage
APPIMAGE_EXTRACT_AND_RUN=1 ./JunimoBOX-x86_64.AppImage
```

想移除菜单安装时，可删除用户数据目录中的 `applications/io.github.williamwang1721.JunimoBox.AppImage.desktop`、`icons/hicolor/256x256/apps/io.github.williamwang1721.JunimoBox.AppImage.png` 以及 `junimobox/app/` 中的 `JunimoBOX.AppImage` 和 `start-junimobox`。用户数据目录默认是 `~/.local/share`，如果设置了 `XDG_DATA_HOME` 则用它。不要删配置或便携数据目录。

---

## 2. 添加到 Steam 游戏模式（Gaming Mode）

在 Steam Deck **游戏模式** 下也可以直接启动 JunimoBOX 管理 Mod 或启动星露谷：

1. 在桌面模式中打开 **Steam** → 左上角 **游戏（Games）** → **添加非 Steam 游戏到我的库中（Add a Non-Steam Game to My Library）** → 浏览并选择 `JunimoBOX-x86_64.AppImage`（或右键文件直接选择 **Add to Steam**）。
2. 在 Steam 库中找到 `JunimoBOX`，打开 **属性（Properties）**：
   - **通用 → 分辨率**：建议选择 **原生（Native）**（Steam Deck 掌机屏为 `1280×800`）。
   - **控制器布局（Controller Layout）**：推荐选用 **网页浏览器（Web Browser）** 或 **带鼠标触控板的键盘（Keyboard (WASD) and Mouse）** 模板：
     - **右触控板**：作为鼠标移动（按压为左键）
     - **R2 / L2**：鼠标左键 / 右键
     - **STEAM + X**：随时呼出虚拟键盘
3. **GameScope 1280×800 视口提示**：JunimoBOX 启动时会自动识别 Steam Deck 硬件与 GameScope 游戏模式。在 `1280×800` 下日常切换预设、查看农场看板与启动游戏均流畅可用；若需要批量整理数百个 Mod 或使用系统文件选择器导入压缩包，建议切回 **桌面模式** 以获得更宽裕的屏幕空间。

---

## 3. SD 卡与 SteamOS 游戏路径自动探测

JunimoBOX 内置 Steam Deck / Linux 路径探测，会自动扫描以下全部常见星露谷安装目录（无需手动翻找挂载点）：

- **SteamOS 3.5+ microSD 卡挂载点**：`/run/media/deck/*/steamapps/common/Stardew Valley`
- **旧版 SteamOS microSD 卡挂载点**：`/run/media/mmcblk0p1/steamapps/common/Stardew Valley`
- **SteamOS 内置 SSD 库**：`/home/deck/.local/share/Steam/steamapps/common/Stardew Valley`
- **Flatpak 版 Steam 库**：`~/.var/app/com.valvesoftware.Steam/.local/share/Steam/steamapps/common/Stardew Valley`

> **microSD 性能提示**：SMAPI 启动时需要随机读取大量小文件（`manifest.json` 与贴图碎片）。如果整合包超过 100 个 Mod，建议使用 **A2 / U3** 规格高速 microSD 卡，或将星露谷与中央 Mod 库放在 Steam Deck 内置 NVMe SSD 上。JunimoBOX 的环境自检也会实时测算存储卡实际同步落盘速率并在偏低时给出提醒。

---

## 4. Flatpak 本地构建与安装

仓库 `packaging/flatpak/` 目录提供了完整的 Flatpak 清单、桌面入口与 AppStream 元数据：

- `packaging/flatpak/io.github.williamwang1721.JunimoBox.yml`
- `packaging/flatpak/io.github.williamwang1721.JunimoBox.desktop`
- `packaging/flatpak/io.github.williamwang1721.JunimoBox.metainfo.xml`

### 本地构建并安装到用户空间（免 root）

```bash
# 1. 安装 Freedesktop 24.08 运行时、SDK 与 Rust 扩展
flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
flatpak install --user -y flathub \
  org.freedesktop.Platform//24.08 \
  org.freedesktop.Sdk//24.08 \
  org.freedesktop.Sdk.Extension.rust-stable//24.08

# 2. 在仓库根目录构建并安装
flatpak-builder --user --install --force-clean \
  build-flatpak packaging/flatpak/io.github.williamwang1721.JunimoBox.yml

# 3. 运行
flatpak run io.github.williamwang1721.JunimoBox
```

### 已配置的沙盒权限说明

- **图形与音频**：`--socket=wayland`、`--socket=fallback-x11`、`--device=dri`、`--socket=pulseaudio`
- **网络**：`--share=network`（用于 Nexus Mods、SMAPI 兼容库、百科、P2P / Tailscale 联机）
- **桌面服务**：`--talk-name=org.freedesktop.ScreenSaver`（防休眠）、`--talk-name=org.freedesktop.FileManager1`（在文件管理器中定位 Mod）
- **游戏与存档目录**：`--filesystem=xdg-data/Steam`、`--filesystem=/run/media`、`--filesystem=~/.var/app/com.valvesoftware.Steam`、`--filesystem=~/.config/StardewValley`

---

## 5. 便携压缩包（`.tar.gz`）安装与 `nxm://` 协议注册

如果不使用 AppImage 或 Flatpak，可下载 `JunimoBOX-Linux-x86_64.tar.gz` 并运行内置的用户空间安装脚本（仅写入 `$HOME/.local`，兼容 SteamOS 只读根分区）：

```bash
tar -xzf JunimoBOX-Linux-x86_64.tar.gz
cd JunimoBOX-Linux-x86_64
./install.sh
```

`install.sh` 会自动完成：
1. 安装 `JunimoBOX`、`junimobox-tsnet`（若打包）及 `Companion/` 至 `~/.local/bin/`。
2. 安装应用图标与 `~/.local/share/applications/junimobox.desktop`。
3. 调用 `xdg-mime` 将 JunimoBOX 注册为 Nexus Mods `nxm://` 链接默认处理器。

### 手动验证 / 注册 `nxm://` 处理器

```bash
# 查看当前 nxm:// 默认处理器
xdg-mime query default x-scheme-handler/nxm

# 手动绑定（AppImage 菜单安装版用 io.github.williamwang1721.JunimoBox.AppImage.desktop；
# Flatpak 版用 io.github.williamwang1721.JunimoBox.desktop）
xdg-mime default junimobox.desktop x-scheme-handler/nxm
update-desktop-database ~/.local/share/applications
```

---

## 6. 系统集成说明（`systemd-inhibit` / `fcitx5` / `xdg-mime`）

- **后台挂机防休眠（`systemd-inhibit`）**：JunimoBOX 的 `SleepInhibitor` 在 Linux 下通过 `systemd-inhibit --what=idle:sleep` 阻止系统在 AFK 挂机期间息屏或休眠（SteamOS、Ubuntu、Arch、Fedora 均默认内置 `systemd-inhibit`；Flatpak 沙盒则已声明 `org.freedesktop.ScreenSaver` 权限）。
- **中文输入法（`fcitx5` / IBus）**：在 Wayland 或 X11 桌面下若需要在搜索框输入中文，请确认桌面会话已导出标准输入法环境变量：
  ```bash
  export GTK_IM_MODULE=fcitx
  export XMODIFIERS=@im=fcitx
  ```
  在 Wayland 下若遇到输入法候选框位置偏移，可尝试临时指定 `WINIT_UNIX_BACKEND=x11` 通过 XWayland 启动。
- **游戏窗口隐藏与进程冻结**：Linux 端进程冻结直接使用原生 `SIGSTOP` / `SIGCONT`（零外部依赖）；如需在冻结/挂机时自动最小化或恢复星露谷窗口，在 X11/XWayland 会话下可安装可选工具 `xdotool` 或 `wmctrl`。
