# Nock 简体中文版（非官方汉化）

基于上游 [Akhilesh-Varute/Nock](https://github.com/Akhilesh-Varute/Nock) 的 **v0.13.0**（MIT 协议）制作的简体中文界面版本。

## 这个仓库做了什么

- **界面全量简体中文**：顶部状态栏、灵动岛折叠提示、展开面板的九个标签页（媒体 / 控制 / 今日 / 状态 / 剪贴板 / 暂存 / 应用 / 游戏 / 电源）、系统托盘右键菜单及全部子菜单、Wi-Fi / 蓝牙 / 声音 / 亮度 / 电池 / 日历弹窗、桌面伙伴气泡与趣味小剧场台词、四款内置小游戏，以及 exe 属性里的文件描述。
- **中文字体与宽度适配**：DirectWrite 改用 `zh-cn` 区域并优先使用 `Microsoft YaHei UI`（缺失时回退 `Segoe UI`），同时按中文字符全角宽度重新计算标签栏与状态栏槽位，避免按钮和标签被截断。
- **关闭官方自动更新**：`check_update` / `install_update` / `update_portable` / `open_releases` 已全部置空，汉化版不会被上游英文版静默覆盖；托盘菜单对应条目改为「关于 Nock 简体中文版（已关闭自动更新）」。

## 构建与获取

- `.github/workflows/ci.yml`：推送后在 `windows-latest` 上执行 `cargo build --release` 与 `cargo test --release`，并把 `target/release/nock.exe` 作为 `nock-windows` 构建产物上传。
- 已发布的便携版见 [Releases](https://github.com/chensida1996/Nock/releases)：`nock-v0.13.0-zh-cn.exe`（1,211,904 字节，SHA256 `9d70305f…82cb3f`）。
- 该 exe **没有代码签名**，首次运行可能弹出 Windows SmartScreen 提示，请选择「更多信息 → 仍要运行」。替换前先备份原有 `nock.exe`（默认位于 `%LOCALAPPDATA%\Programs\Nock\nock.exe`），并先退出正在运行的 Nock（单实例互斥）。

## 跟踪上游新版本

- `.upstream-base` 记录当前汉化所基于的上游版本（现在是 `v0.13.0`）。
- `.github/workflows/upstream-watch.yml` 每天自动比对上游 `Akhilesh-Varute/Nock` 的最新 Release（读不到时退回标签），写入 job summary，并在上游版本更高时**让任务失败**，GitHub 会把失败通知发到仓库所有者。
- 上游发新版后的流程：拉取上游新 tag 源码 → 按需重做汉化（可对照本仓库 `main` 的汉化提交 `631288c` 逐处比对）→ 更新 `.upstream-base` → 等 CI 变绿 → 发新的 `vX.Y.Z-zh-cn` Release。

## 许可

上游代码与本文档均遵循 MIT 协议，见 [LICENSE](LICENSE)。本仓库为社区汉化分支，与原作者的官方发布无关。
