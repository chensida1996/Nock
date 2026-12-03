# 上游发新版后的更新流程

本仓库的汉化是直接改在源码里的，所以上游一发新版，就要把中文文案重新落进新源码。
好消息是：**汉化差异已经存成了机器可读的映射**（`zh-cn-mapping.json`），配合
`tools/zh_cn_relocalize.py` 基本可以一键迁移，只需要人工复核少量「未匹配」条目。

## 0. 前提

- 本仓库 `main` 是汉化源码，最新汉化基线记在 `.upstream-base`（当前 `v0.13.0`）。
- 每日 `Upstream watch` 工作流会在上游发新版时**让任务失败**，GitHub 会给你发通知；
  也可以打开 Actions 看 job summary 里对比的两个版本号。
- 本地需要 Python 3.8+（脚本只用标准库）。

## 1. 拿到上游新版本源码

```bash
NEW=v0.14.0                      # 换成上游的 tag
cd /d/Agent/Cindy
curl -L -o nock-$NEW.tar.gz \
  https://github.com/Akhilesh-Varute/Nock/archive/refs/tags/$NEW.tar.gz
mkdir -p nock-$NEW && tar -xzf nock-$NEW.tar.gz -C nock-$NEW --strip-components=1
```

（网络不稳时可用之前用过的镜像前缀 `https://ghfast.top/` 拼在原地址前。）

## 2. 把汉化迁移到新源码

```bash
cd /d/Agent/Cindy/Nock-zh
python tools/zh_cn_relocalize.py apply \
  --mapping zh-cn-mapping.json \
  --target  ../nock-$NEW \
  --report  relocalize-report.txt
```

- 输出 `replaced N blocks, 0 unmatched` 即全部自动迁移完成。
- 若报告里有 `[no match]` / `[no anchor]`，说明上游改动了那一段代码，
  需要手工把对应的中文补进去（报告里会给出「原英文片段 → 应替换成」）。
- 上游新增的界面文案**不会**被自动汉化，需要自己补：先在
  `tools/zh_cn_relocalize.py` 的 `FILES` 里确认文件已覆盖，再参照 `main` 的写法补中文。

## 3. 用新源码、新映射刷新本仓库

```bash
# 把迁移后的源码覆盖到本仓库（只覆盖界面相关文件，避免带入上游 docs/winget 变动）
cp ../nock-$NEW/build.rs build.rs
cp ../nock-$NEW/src/*.rs src/

# 重新生成映射：基线=新上游版本原版，汉化=迁移后的本仓库源码
python tools/zh_cn_relocalize.py build \
  --base  ../nock-$NEW \
  --local . \
  --out   zh-cn-mapping.json

# 更新基线版本
echo "$NEW" > .upstream-base
```

顺手核对两件事：

- `src/sys.rs` 里 `check_update` / `install_update` / `update_portable` / `open_releases`
  仍是置空状态（上游可能改写这些函数，必须重新关闭自动更新）。
- `src/gfx_win.rs` 仍使用 `zh-cn` 与 `Microsoft YaHei UI`。

## 4. 推到 main 并等 CI 变绿

```bash
git add -A
git commit -m "i18n: 迁移到上游 $NEW"
git push origin main
```

CI（`.github/workflows/ci.yml`）会在 `windows-latest` 上跑 `cargo build --release`
与 `cargo test --release`；中文断言若因文案调整而失败，按报错修正后再推。

## 5. 发新的便携版 Release

```bash
# 从 CI 产物下载（run id 用 gh run list 查最新的成功 run）
gh run download <run_id> --repo chensida1996/Nock -n nock-windows -D dist
mv dist/nock.exe dist/nock-$NEW-zh-cn.exe

gh release create $NEW-zh-cn --repo chensida1996/Nock --target <本轮提交 sha> \
  --title "Nock $NEW 简体中文版" \
  --notes-file RELEASE_NOTES_zh-cn.md \
  "dist/nock-$NEW-zh-cn.exe#nock-$NEW-zh-cn.exe"
```

发布后核对附件：

```bash
gh release view $NEW-zh-cn --repo chensida1996/Nock --json assets \
  --jq '.assets[] | {name, size, digest}'
sha256sum dist/nock-$NEW-zh-cn.exe      # 与 digest 的 sha256: 后一致
```

## 6. 收尾

- 更新 `RELEASE_NOTES_zh-cn.md` 里的版本号、大小、SHA256、commit。
- `.upstream-base` 已指向新版本，`Upstream watch` 会自动恢复绿。
- 本机替换前先备份 `%LOCALAPPDATA%\Programs\Nock\nock.exe`，并退出正在运行的 Nock。