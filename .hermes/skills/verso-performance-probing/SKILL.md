---
name: verso-performance-probing
description: Use when 只读排查 Verso 某条流程为何慢或怎样执行：桌面模拟器探针与日志判读。
version: 1.0.0
author: Hermes Agent
license: MIT
metadata:
  hermes:
    tags: [verso, rust, eink, performance, simulator]
    related_skills: [verso-feature-changes, rust-pitfalls, cc]
---

# 排查 Verso 性能（只读分析）

## When to Use

- 在 `/home/yyc/Work/Verso` 上用户抱怨某条流程慢（字典查询、开书、翻页）或要你检查一条执行流程；需求是只读分析、先定位再提改法。
- 改功能与构建流程走 `verso-feature-changes`（项目自带，位于仓库 `.hermes/skills/`）；本技能只管性能排查。

## 流程

1. **先读代码链路再测。** `rg -n <symbol> crates/verso/src` 拿行号，顺调用链读到线程边界（哪个 worker 线程、单队列还是分线程、取消点在哪）。仓库 AGENTS.md 的线程表是入口。
2. **在桌面模拟器上跑热路径。** 用 `scripts/sim.py` 在 scratch 下写临时驱动：`import sim`（先把 `scripts/` 加进 `sys.path`），`sim.state(dir, library, files=...)` 建隔离状态，`sim.run(...)` 起 `target/debug/verso --device pw6 --screenshot out.png --long-press X,Y --settle`，设 `RUST_LOG=debug`。`--settle` 是一次约 1 秒等待，重复 N 次可跨过代码里的延时预热（例如开书后 2 秒才启动的后台 prepare）。
3. **读日志的计时行。** 先 `rg -n '<模块关键词>' log.txt` 只取计时与帧行，不要把整份 debug 日志拉进上下文（cosmic_text 的字体 fallback 日志会刷屏）。看四类：worker 内部耗时、后台 prepare/build 耗时、页面 layout/draw 耗时、`presented N update(s) ... mode` 的帧数与区域。
4. **给出按可疑程度排序的原因、证据（`path:line` + 实测数字）和改动方向。** 需求是只读时不改码；涉及设备的验证（`ssh`、deploy）先向用户确认。

## 探针的坑

- **状态目录必须跨运行保留。** `sim.state()` 先 `rmtree` 目录，连同 `dictionary-cache/` 之类的派生缓存一起清掉，下次运行全量重建；只在目录不存在时调一次 `sim.state`。
- **真实资源放进隔离状态。** 例如词典：状态目录里写 `dictionaries.json`（`sets[].dictionaries[].id` 用绝对 `.ifo` 路径）和 `dictionary-folders.json`，就能用本机真实词库测；`crates/verso/tests/fixtures/dictionary-words.epub` 适合测查询与基础形式。
- **`target/release/verso` 可能是别的分支的旧产物。** 启动日志里的 git 短 hash 与 `git rev-parse --short HEAD` 对不上就先别信它的计时（`git merge-base --is-ancestor <hash> HEAD` 可查）；debug 与 release 差约一个数量级，报告里标明用的哪个构建。也不要拿未核实的 release 产物去跑已有探针状态目录：它的索引缓存格式/指纹可能不同，会重建并把 debug 探针刚建好的 `dictionary-cache/` 覆盖成不兼容格式，下次 debug 运行又得全量重建——要测另起状态目录。
- **桌面模拟器热路径默认看不到电子墨水的两帧问题。** 桌面热查询 worker 往往不到 1ms，首帧等待（如 `receive_wait(12ms)`）总能拿到结果，只出一帧；设备上超时就先画占位再重画，多一次面板刷新。因为热路径只出一帧就排除它是错的：冷缓存查询（先建索引，>12 ms）能在日志里复现占位帧先于结果帧，设备上的实际帧数看 debug 日志的 `presented N update(s)`。
- **单 worker 线程是共享队列。** 字典、文件、预热任务都在同一个 worker 上排队；查询很快的不等于用户等得短——要把后台 prepare/索引构建/词形加载的耗时和取消点一起算进分析。取消还会带来二次代价：可取消的建索引失败即删临时文件，被取消一次下次从头再来。
- **折算到设备量级先读 `docs/kindle-notes.md`。** 实测设备（PW6）2 核 600 MHz–2 GHz、一次全刷 200–400 ms；用它把「几 ms 的 worker 开销」与「多出来的一次面板刷新」换算成用户能感知的时间，再排可疑度。

## 词典查询的已知计时点

日志行固定：`dictionary search started`、`dictionary query: languages …, N generated candidates`、`dictionary base forms checked`、`dictionary first definition`、`dictionary search complete`、`dictionary index build started|finished`、`dictionary prepare: N indexes opened`、`dictionary first page pagination`、`dictionary page draw`。
调用链地图、桌面实测参考值、逐条可疑点与「模拟器里复现双帧」的做法见 `references/dictionary-lookup.md`。
