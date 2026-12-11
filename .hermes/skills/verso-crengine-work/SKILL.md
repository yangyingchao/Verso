---
name: verso-crengine-work
description: Use when 在 Verso 里改 crengine 选词/文本行为或 shim。
version: 1.0.0
author: Hermes Agent
license: MIT
metadata:
  hermes:
    tags: [verso, crengine, word-selection, kindle]
    related_skills: [rust-pitfalls]
---

# Verso 的 crengine 文本行为

## When to Use

- 用户报告 Verso 里选词、长按选词、查词、搜索断词、行断或字体回退行为不对。
- 要修改 `crates/crengine-sys/shim/` 或 `crates/verso/src/document/` 里的文本交互逻辑。
- 需要确认某个文本行为由 crengine 上游、构建期补丁还是 shim 实现。

用于在 Verso 仓库排查或修改与文本交互有关的行为（选词、词典取词、搜索断词、行断、字体回退），以及任何要动 `crates/crengine-sys/shim/` 的改动。
## 先分清实现层，再读码

- Verso 在 `crates/crengine-sys/shim/verso_cre.cpp` 里自写了一批 crengine 辅助逻辑（选词、页面取文本、搜索分段）。不要把上游 crengine 的行为当成这个仓库的行为，也不要因为 crengine 有同名函数就假设它在用。
- 追踪顺序固定：Rust 入口（`screens/`）→ `document/` 的 `Document` 方法 → `sys::verso_cre_*` → shim 里的 C++ 函数。跳过 shim 直接读 crengine 源码会得出错误结论。
- 定位符号先 `rg -n <pattern> crates/...` 拿行号，再 `read_file` 读区间。`search_files` 的 context 输出在这个仓库会出现只列上下文、不给匹配行的情况，不要据此判定“没有匹配”。

## third_party 为空时怎么读 crengine 源码

`third_party/` 是 submodule，checkout 后可能全是空目录。不要因此停下，也不要猜属性表：

1. `git submodule status` 拿到提交号；`.gitmodules` 拿到上游 URL。
2. `build.rs` 里的 `CRENGINE_SOURCES` 说明哪些文件参与编译，`CRENGINE_FIXES` 是构建期补丁清单。先看这两处，就知道本地行为和上游哪里不同。
3. 需要看源码时取上游同名文件核对语义，例如 `https://raw.githubusercontent.com/koreader/crengine/master/crengine/src/lvstring.cpp`。固定提交号可能 404 或超时，改用 master 的同名文件比对即可；结论只依赖函数语义，不依赖版本差异。
4. 功能开关在 `crates/crengine-sys/config/crsetup.h`。`USE_UTF8PROC` 和 `USE_LIBUNIBREAK` 会改变 `lGetCharProps()` 的 fallback 路径，判断字符属性前必须先确认这两个值。
5. 工作区文件被清空时 `cargo build` 停在 `crengine-sys/build.rs:61`（复制 `libpng/scripts/pnglibconf.h.prebuilt` 报 `Os { code: 2 }`）。先 `git -C third_party/<name> status --short | wc -l` 确认是 staged deletion，再 `git submodule foreach 'git restore --source=HEAD --staged --worktree .'` 恢复；不要动父仓库的 submodule 指针。

查某个 API 是否存在于当前子模块版本，不必先恢复工作区：`git -C third_party/crengine show HEAD:crengine/include/lvstring.h | rg <symbol>`。`git submodule status` 的 `+` 前缀表示子模块 HEAD 与父仓库记录的提交不同，构建用的是当前 HEAD；父仓库记录的那个提交对象可能不在本地，`show <commit>:path` 会失败。

## 字符属性是词边界的唯一依据

- `lGetCharProps()` 只对 Latin/Greek/Cyrillic 早期码位查硬编码表，其余字符走 utf8proc 类别。汉字 GC 类别是 `Lo`，映射到 `CH_PROP_LOWER`，即带 `CH_PROP_ALPHA` 位。
- crengine 自己的约定是 CJK 每字即一个词（`lStr_isCJK`，注释写明用于 text selection）。任何只检查 `CH_PROP_ALPHA` 的词边界逻辑，都会把连续汉字并成一个词，直到标点或空白。
- 结论：在 shim 或 Rust 里实现断词，必须显式加 CJK 分支，不能指望字符属性给出词粒度。词粒度只能来自词典头词或分词库。

## 选词有两条独立实现

- 书页长按：`screens/reader/selection.rs` → `SelectionQuery::Word` → shim 的 `word_at`/`expand_word`。词表非空时同一入口改发 `SelectionQuery::ChineseWord`：`verso_cre_word_run` 取触点所在连续段与逐字符边界 position，`Lexicon::longest_match` 选词，再以 mode 2 取精确选区。
- 词典弹层与 styled 文本：`gfx/text/styled/hit.rs` 的 `word_at`/`token_at`，按 `char::is_alphabetic()` 判断。
- 书页拖动与手柄：`SelectionQuery::Extend` → shim 的 `extend_at`。它对汉字也调 `expand_word`，长按选到词后手指抖动一像素，焦点就扩成整段并与锚点求并集，选区变整句。修时在 `extend_at` 里对 `lStr_isCJK` 的字只取单字。
- 三处逻辑重复，改一处必然产生入口结果不一致。改选词时三处一起看；汉字判定优先用 crengine 的 `lStr_isCJK`（含假名），不要自写码位区间。

## 词表驱动的选词：结果完全没变化时先查词表

长按行为与改动前一样，说明 `selection_lexicon()` 拿到 None（槽没写或写成空表），不是接线错。按下面顺序排除，四处都会静默让词表为空：

1. `prepare_lexicon` 是否跑完：`prepare` 只在打开书后 2 秒和语言变化时触发，`current()` 被任何后续词典命令打断后中途返回且不写槽，也没有补触发。打开书后 2 秒内查一次词就会清掉定时器（`lookup()` 开头置 `dictionary_prepare_at = None`），这次构建直接取消；每本词典的 `Lexicon` 按词典 id 缓存在共享 Service 里，换书命中缓存时只做合并，不重扫 `.idx`。
2. `choose(selection, "")` 选中的词典集里是否真有中文词典（用户自装的 StarDict 也必须在启用集内）。
3. `verso_dict::headwords` 是否整本失败：`.ifo` 版本/字段校验、`read_word` 的 NUL 与 4096 字节上限、末尾 `count == wordcount` 断言，任一不过就整本丢弃。
4. `Lexicon::new` 的过滤是否过狠：整条头词必须全为汉字且 1–8 字，带拼音、空格、方括号、数字的词条全部丢弃。

现场无法区分“空表”与“没跑”：失败只有 debug 级日志，没有规模统计。要看到结果，加一个共享报告槽（`Arc<Mutex<Option<String>>>`）：`prepare_lexicon` 结束写入合并条数与每本词典的保留数/失败原因。

- 读取方法用 `clone` 不用 `take`：`take` 会被第一个读者消费掉，页面与日志抢同一份数据时只有一个能看到。
- 展示放在设置 → 词典页的 Options 列表里：新增一个 `SetsRow` 变体加 `*_summary()` 方法读 worker 状态，与 `Word forms` 行同构。这是本仓库显示子系统状态的既有形式，常驻、可反复看、不依赖事件时机。
- 不要用 toast 做这件事：`on_tick` 只在 deadline 到点或有输入时运行，后台完成而屏幕静止时弹窗要拖到下一次触摸；单行 pill 还会从尾部裁掉长文本。
- `Command::Prepare` 没有回包通道，worker 无法直接弹 UI，只能写槽由 UI 侧读。诊断代码标注“验证后移除”。门禁清单与位置契约见 `references/word-selection-cjk.md`。

## 动方案前先查计划

`notes/plans/` 是独立的 git 仓库（gitignored，提交用 `git -C notes`）。中文取词已有计划 `notes/plans/chinese-word-selection.md`，其中记录了对齐 KOReader chinese.koplugin 的双向最大匹配、阶段划分与验证方式。已有计划优先于自己临场提的方案；用户指向某个计划文件时，按计划推进，不要另起设计。

## 只要字典、不要在线入口时：隐藏，不删除

用户不要 Wikipedia/Translate 但要求保留代码（便于与上游合并）时：

- 只把 `Tabs::draw` 置空，`place` 仍保留原 rect。布局与测试夹具（`tab_point` 点击坐标、`card.rs` 的几何断言、`test_support` 的 fit 检查）都依赖这个 rect；连布局高度一起去掉会让一批测试失败，代价大于收益。
- 删设置页的一行会打断「从该行打开页面」的入口测试（`opens(&mut lookup, "translate", ...)`）。改成直接构造目标页 `SettingsPage::new(..., TranslatePage::new(...))`，页面自身测试保留。
- 不可见但 `on_gesture` 仍响应那片区域，点到会切标签；测试依赖这个坐标，先保留并在报告里说明误触风险。
- `Settings` 的 translate 字段、`online/` 模块、Wi-Fi 传输的 translate API 全部不动；旧 `settings.json` 的未知字段会被忽略（没有 `deny_unknown_fields`）。

## 验证

- 中文行为没有任何 fixture（`crates/verso/tests/fixtures` 只有英/俄），动手前先加中文 fixture，否则无法用模拟器或单测复现。
- 改动涉及 shim 时构建 `cargo kindle-build`；按 SOUL 不跑全量测试套件，编译通过即可。
- 用户用 GitHub Actions 构建本项目。不要因为本地 `cargo build` 失败就推断他没构建或没部署；判断某段代码是否进过包，先看 `git status`/`git log` 确认是否已提交推送，再陈述结论。
- 词表类方案要在 Kindle 上量化常驻内存，不要以“几万条可接受”结案。

细节与备选方案比较见 `references/word-selection-cjk.md`。
