# Nock 简体中文版（非官方汉化）

基于上游 [Akhilesh-Varute/Nock](https://github.com/Akhilesh-Varute/Nock) 的 **v0.13.0**（MIT 协议）制作的简体中文界面版本。

## 这个仓库做了什么

- **界面全量简体中文**：顶部状态栏、灵动岛折叠提示、展开面板的九个标签页（媒体 / 控制 / 今日 / 状态 / 剪贴板 / 暂存 / 应用 / 游戏 / 电源）、托盘右键菜单、Wi-Fi / 蓝牙 / 声音 / 亮度 / 电池 / 日历弹窗、桌面伙伴气泡与趣味小剧场台词、四款内置小游戏、exe 文件描述。
- **中文字体与宽度适配**：DirectWrite 改用 `zh-cn` 区域并优先使用 `Microsoft YaHei UI`，同时按中文字符全角宽度重新计算标签栏与状态栏槽位，避免按钮和标签被截断。
- **关闭官方自动更新**：移除对上游 release 的联网检查、安装包 / 便携版下载与自动替换逻辑，避免汉化版被英文原版静默覆盖；托盘菜单里对应条目改为说明文字。

## 汉化补丁如何生效

上游源码里所有界面文案都硬编码在 Rust 字符串里，因此汉化以**补丁**形式维护：

- `zh-cn-l10n.zip.b64` —— 补丁包（`zh-cn-l10n.patch` 的 zip + base64 编码，便于放进仓库）。
- `.github/workflows/ci.yml` —— 构建前解码、解压并 `git apply` 该补丁，然后执行 `cargo build --release` / `cargo test --release`，最后把 `target/release/nock.exe` 上传为 `nock-windows` 构建产物。

这样上游一旦更新，只需重新生成补丁，不必维护整份源码副本。

## 获取可执行文件

1. 打开本仓库的 **Actions** → `CI` → 最新一次成功运行；
2. 在页面底部 **Artifacts** 下载 `nock-windows`；
3. 解压得到 `nock.exe`。

本机替换前请先备份原有 `nock.exe`（默认位于 `%LOCALAPPDATA%\Programs\Nock\nock.exe`）。

## 许可

上游代码与本文档均遵循 MIT 协议，见 [LICENSE](LICENSE)。本仓库为社区汉化分支，与原作者的官方发布无关。
