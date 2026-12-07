# JunimoBox · 星露谷物语 macOS 傻瓜式全能助手 (v0.3.0)

基于 Rust + egui 构建的轻量级星露谷物语（Stardew Valley）Helper，深度耦合 SMAPI 与 Nexus Mods。

## 核心能力
- **傻瓜式全流程操作**：自动定位游戏（含外置硬盘 `/Volumes/*`）、一键安装/更新 SMAPI、一键启动、一键修复报错。
- **MOD 实时运行状态面板**：启动游戏后实时显示是否所有 Mod 都已成功启动，并列出本次实际已激活加载与异常跳过的 Mod 明细。
- **SMAPI 报错自动处理与解决方案**：自动将 SMAPI 英文日志翻译为高可读中文提醒，并提供对应的一键解决方案（过旧 Mod 一键更新、缺前置一键直达安装、重复副本自动去重、损坏/报错 Mod 一键禁用、macOS 权限自动修复，以及「一键修复全部问题」）。
- **Nexus Mods API 适配与 `nxm://` 浏览器一键跳转**：打包自动注册 macOS `nxm://` URL Scheme（含原生 AppleEvent 监听助手），在 Nexus 网页点击「Mod Manager Download」即可一键跳转 JunimoBox 自动下载并解压安装。
- **内置 SMAPI 托管终端**：无需弹出外置 Terminal 窗口，内置彩色终端实时流式日志并支持直接发送 SMAPI 控制台指令。

## 在 macOS 本地打包 `.app` 与 `.dmg`
```zsh
chmod +x scripts/package_macos.sh && ./scripts/package_macos.sh
```
产物位于 `dist/JunimoBox.app` 和 `dist/JunimoBox-arm64.dmg`。
