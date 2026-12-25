---
name: verso-kindle
description: Use when 构建/打包 Verso Kindle、排查启动准入或翻页刷新。
version: 1.0.0
author: yyc
license: MIT
metadata:
  hermes:
    tags: [verso, kindle, eink, release, launcher, refresh]
    related_skills: [release, commit, systematic-debugging, network-drop-diagnosis]
---

# verso-kindle：Verso 的 Kindle 构建、启动准入与阅读页显示

## When to Use

- 构建或打包 Kindle 版本；从 GitHub Actions 下载的包装上不启动，或屏幕出现「Verso cannot start
  safely」；
- 问 launcher 的 SHA 白名单 / writer admission 能不能去掉、去掉会怎样；
- 某本书翻页「新旧两页混在一起、旧页再消失」、残影、闪屏，或问为什么某本书比别的书明显。

范围：kindle 二进制构建、`scripts/package.sh` 打包、`release.yml` 产物、launcher writer admission，
以及阅读页刷新诊断。仓库结构、线程与存储规则见仓库自身 AGENTS.md；这里只记 AGENTS.md 里没有的流程
与陷阱。

## 0. 先核对包与设备上实际跑的是哪套（两类问题都要做）

- 本 fork 的组件 `install` 目标是 `verso-redesign/`（`dist/components.json`，launcher 安装名
  `verso-redesign.sh`），stock 包是 `verso/` 布局 + `verso/verso.sh`。两者 launcher 行数与逻辑完全不同，
  拿本仓库 `dist/kindle/verso/verso.sh` 的行号去对照 stock 包会白跑一轮。核对：包内 `latest.json` /
  `installed.json` 的 `install` 字段、launcher 里的 `APP_DIR=`、`strings | grep verso-redesign`。
- Kindle 存储根下 `verso/` 与 `verso-redesign/` 可以同时存在：看各自 `installed.json` 的 version 与 app
  组件 sha 再与下载包对照，不要假设现象来自本 fork 的构建。
- 设备侧设置看 `/mnt/us/verso/data/settings.json`（fork 是 `verso-redesign/`）：`untested_seen` 给型号、
  `typography.book_styles`、`page_flash`、`dark_mode`。zip 类 artifact 用 `python3` 的 `zipfile` 只读看
  条目与内容，不必解压到磁盘。

## 1. 构建 / 打包

- 入口是 `.cargo/config.toml` 的 `cargo kindle-build` / `cargo kindle-dev`（`cargo zigbuild`），需要 `zig`、
  `cargo-zigbuild`、Rust 目标 `armv7-unknown-linux-musleabihf`。
- `crengine-sys/build.rs` 编译 `third_party/fribidi/lib/*.c`；submodule 未初始化时构建失败，先
  `git submodule status | grep -v '^ '` 查，不要逐个猜。
- `scripts/package.sh` 流程：写 `dist/release-notes/<version>.txt`（占位）→ `cargo kindle-build` →
  `verso-pin` → `build-ssh.sh` → `build-wordforms.sh` → `cargo build verso-release` → `scripts/stage.sh`
  （把 `dist/<platform>/verso/verso.sh` 的 `# @include shared.sh` 行换成 `dist/launcher/shared.sh` 整段，
  产出 `*_stage/launcher/verso-redesign.sh` 与 `tools/vrd-pin`）→ `verso-release pack` 出 `latest.json`、
  各组件 tar.gz、首装 zip 与 `.kpkg`。
- `scripts/deploy.sh` 在本 fork 被门控（直接 `exit 1`），不提供 SSH 部署；安装靠 zip/kpkg 手工装或 KPM。

## 2. launcher 与启动准入

`dist/kindle/verso/verso.sh` 是设备部分（参数、暂停/恢复 Kindle UI、更新切换），
`dist/launcher/shared.sh` 是共享部分（准入、journal、回滚），拼成一个文件装到
`/mnt/us/verso-redesign/verso-redesign.sh`。

不启动先怀疑准入失败：`pin_image` 把应用镜像的 sha256 与硬编码白名单（`LEGACY_ARM`…`PPW5_PHASE8_ARM`
与 CI 注入的 `CI_BUILD_ARM`）比较，不命中就 `refuse_writer`，屏幕出现 `writer_message`
「Verso cannot start safely. Keep both versions and data.」。组成、CI 注入步骤、去掉该检查的影响与需同步
的测试见 `references/launcher-admission.md`。

## 3. 「不启动」诊断步骤

1. 找到用户实际下载/安装的包（看 `~/Downloads` 等，不只凭用户一句话）。
2. 取包内两个 sha：`sha256sum verso-redesign`、`sha256sum tools/vrd-pin`。
3. 从包内 `verso-redesign.sh` 取 `CI_BUILD_ARM=…`、`PIN_TOOL_SHA256=…`，以及 `pin_image` 的 case 是否含
   `"Kindle:$CI_BUILD_ARM"`。
4. 对照：app sha 必须等于 `CI_BUILD_ARM`，pin tool sha 必须等于 `PIN_TOOL_SHA256`；任一不等就是拒绝
   原因。不要归到 minisign「签名」上（签名只在 OTA 拉 `latest.json` 用，本 fork
   `identity::NETWORK_UPDATES=false` 已关掉 OTA）。
5. 若 app sha 与 `CI_BUILD_ARM` 不等：看 `release.yml` 的注入与 `scripts/package.sh` 两次构建之间有没有
   改变 `crates/verso/build.rs` 监听的输入。已知坑：`package.sh` 在第一次构建后、`pack` 之前写
   `dist/release-notes/<version>.txt`（`cargo:rerun-if-changed=dist/release-notes` 是整目录），迫使第二次
   构建重编 `verso`，sha 漂移。佐证：`strings <binary> | grep whatever`。

## 4. 修哈希漂移的候选方案（给用户选，不要自行挑）

- C（最小，单处）：`package.sh` 把 notes 占位写到构建之后（pack 之前），且改成幂等
  `[ -f "$NOTES" ] || echo "whatever" > "$NOTES"`（现有 `>>` 会重复追加并污染已提交的 notes）。
  代价：该版本的内嵌 What's new 文本不含当前版本，不影响启动。
- A（两处）：CI 构建前先预置同一占位文件，`package.sh` 改幂等。
- B（最稳，改动大）：CI 先跑一次 `package.sh`，再从最终二进制算 sha 注入 `shared.sh`，
  `package.sh --no-build` 重打包。

## 5. 阅读页显示 / 刷新

先读 `docs/architecture.md` §4「Waveforms and flash cadence」，再读代码；行号会变，按函数名找。代码
坐标、upstream 对照与 CSS 覆盖配方见 `references/display-refresh.md`。

- 单色屏 `Page` 用 `WFM_REAGL`，但 `is_flashing` 只对 `Full` 与亮色 `Clean` 为真，翻页实际发
  `UPDATE_MODE_PARTIAL`；FBInk 的 Kindle 刷新要求 REAGL 配 `UPDATE_MODE_FULL`（KOReader 也这么做），
  partial REAGL 下新页先画、旧页慢慢被清，正是「混合」现象。
- 每页翻页是整屏强制刷新（`crates/verso/src/screens/reader/replies.rs` 的
  `cx.refresh(self.screen, mode)`），`FrameDiff` 会跳过 16×16 tile 比较，所以不是 tile 级小面积更新。
  「改成 damage 驱动、只刷变化的 tiles」未经验证：密集文本页几乎整屏都变，无证据时不要当成答案。
- **分因三步**（未定因不改码）：(1) `settings.json` 的 `untested_seen` 给型号，如 "Kindle Paperwhite 5
  (2021)" 即 MediaTek MT8110、`is_mtk` 为真；`/system/version.txt` 固件号只作旁证。(2) 书的 CSS 决定
  灰阶含量：unzip 读正文 xhtml 的 `<style>` 或链接 css，`body` 非纯黑/纯白（如 `#1a1a1a` on
  `#fefefe`）、灰字 caption、表格灰底会放大灰到灰的残影，纯黑白文本则轻。(3) 零改动对照：让用户读时在
  **Aa** 或 Settings → Reading → Text 的 **Text** 标签最下面关掉「Book styles」（忽略书本 CSS，页面
  重排），看翻页是否变干净；或临时调 `page_flash`。用户只回「难看」而没答翻页是否变干净时继续追问
  这条，不要据此下结论。
- **关 Book styles 只是对照，不是解决办法**：会丢书自己的排版，用户试过后认为难看。
- **不要重提已被回退的改法**：把单色 REAGL 一律设 `is_flashing` 曾让 MediaTek 设备翻页变慢/闪屏并被
  用户回退；要重提前先问清用户当时的体验，并给出只在特定面板生效或按需触发的方案。
- 确认是书本灰阶 CSS 时，用现成的 `verso_cre_append_stylesheet`（`crates/crengine-sys/shim/verso_cre.cpp`，
  app 在 `crates/verso/src/document/crengine.rs` 用它追加 Markdown 样式）追加高优先级 CSS，不必改
  crengine C 源码。副作用要说清：书里灰字、表头底色、边框颜色一并消失（「忽略颜色」的必然），图片不受
  影响。按像素阈值二值化会丢抗锯齿与图片灰阶，不要用它替代 CSS 覆盖。做成新设置项还是全局只对单色屏
  生效由用户定（新设置属新增功能，须用户点名）。
- 报告里把没在设备上实测的部分标为推断。
- 与刷新无关的报错：epubcheck 的 RSC-005（如 `<img width="80%">`，XHTML 的 `width` 只收整数）是书本身
  不合规，crengine 走 `parse_html_length(..., parse_as_dimension=true)` 接受「数字 + `%`」，Verso
  渲染不受影响；报告时说清它只影响合规性与第三方校验/商店流程，不要与翻页残影混为一谈。

## 6. 相关

- 发版流程走 `release`，提交走 `commit`。
