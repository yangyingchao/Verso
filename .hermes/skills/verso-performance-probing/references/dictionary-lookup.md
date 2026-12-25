# Verso 字典查询慢排查

排查「字典查询慢」或「比 KOReader + fastdict.koplugin 慢」时按本文件核对。入口流程与探针做法见主 SKILL.md。

## 调用链（按顺序读代码）

- 入口：`screens/reader/lookup.rs` 的 `lookup()` → `Lookup::new`（`screens/dictionary.rs`，立即 `worker.lookup_in`）。单字长按在松手 `Gesture::End` 时经 `selection_released`（`reader/lookup.rs`）才开卡片并发查询；之前要经过 `verso-book` 线程的选词往返（`reader/selection.rs`、`document/crengine.rs`）。
- `Worker::lookup_in` 发 `Command::Lookup`，由唯一的 `verso-dictionary` 线程串行处理（`dictionary/worker.rs` 的 `Service::new` 线程循环）。`current()` = `alive && mailbox.latest == id && revision 未变 && 字典目录 revision 未变`。
- 处理：`ensure_catalog(false)`（fresh 就跳过发现）→ `preferences.choose` → `apply_set` → `lookup_session`。
- `lookup_session`：按启用顺序逐字典 `open_probe`（`Probe` 跨查询缓存于 `Inner::probes`）→ `Probe::find` → `verso_dict::Index::find`（哈希桶：1 次 pread 读桶头 + 链上每条 1 次 pread，`INLINE_READ=256`；桶数 = `(count+syn)/2` 取 2 次幂，上下限 `MIN_BUCKETS`/`MAX_BUCKETS`（上限 262144，所以超百万词的字典平均链长 5+）；命中与否都走完整条链再排序）→ 精确未命中才生成一次基础形式（`word_forms.candidates`：英语内置 / `.vwf` / Hunspell），`Probe::find_forms` 逐候选再查哈希。第一条可渲染命中 `render_match` 后立即发布第一帧定义，之后继续搜其余字典才发 `complete`。
- 回复经 `Waker`（Kindle 是 eventfd）→ `Event::Background` → `Reader::on_background` → `Lookup::receive`。
- UI：`Lookup::take_reply` 在 `draw` 中调用，只有首帧 `receive_wait(FIRST_DRAW_WAIT = 12ms)`；超时先画占位 “Looking up…”（`screens/dictionary/content.rs`），回复到后再 `cx.redraw()`。
- 打开书 2 s 后后台 `Command::Prepare`（`DICTIONARY_PREPARE_DELAY`，`screens/reader.rs`、`screens/reader/screen.rs`）在同一个 worker 线程：打开所有被搜索的索引（缺缓存整份建）、`word_forms.status()`、`warm(languages)`（Hunspell 加载不可取消）、`prepare_lexicon`（对所选集合每个启用字典 `verso_dict::headwords` 读完整 `.idx` 建汉字词表；不看书本语言，而词表只在长按汉字选词时用，`document/crengine.rs` 的 `chinese_range` 先判 `is_han`）。
- 取消与重建：缓存指纹涵盖 `.ifo[.gz]`/`.idx`/`.dict[.dz]`/`.syn` 的路径、大小、mtime（`verso-dict/src/index.rs` 的 `cache_location`）。`Index::build` 失败即删临时文件。`prepare` 在建索引时被查询取消；查询自身的建索引被关卡片或换词取消（`worker.cancel()`，`reader/gesture.rs`；`forget_dictionary`）。取消点：建索引每 128 条、`find` 每 128 步、`headwords` 每 256 条。
- `Definitions` 句柄只留上次显示的字典（`worker.rs` 的 `definitions` 字段），切字典重开；`Command::Release` 直接清为 None，下次重开文件并重读 `.dict.dz` 的 RA 头。
- `dictionary_prepare_at` 在 `lookup()` 入口被清掉：开书 2 s 内点词就不会跑 `prepare`。

## 桌面实测参考值（debug 构建，本机真实词库）

词库：汉典 458k 词 / 7.3 MB `.idx` / 244 MB 明文 `.dict`；Concise Bing 1.33M 词 / 28.4 MB `.idx` / 191 MB 明文 `.dict`（都无 `.dict.dz`、无 `.syn`）。书用 `crates/verso/tests/fixtures/dictionary-words.epub` 或 `sim.epub` 自造短句书。

- 热查询（索引缓存与 probe 已就绪）：worker `first definition` 0.25–0.5 ms（未命中加基础形式同量级），`first page pagination` 1–4 ms，`page draw` 6–9 ms，单帧。
- 冷缓存建索引：汉典 1.3 s、Bing 1.9 s（debug 桌面）；另一分支的 release 产物约 194 ms / 370 ms——release 约快一个数量级。
- 缓存就绪后的 `prepare`：860–910 ms，几乎全是扫两份 `.idx` + 建词表。
- 热路径远快于这些环境量级时，结论应是「算法不是瓶颈」，把权重给首帧双帧、后台任务争用与取消重建、设备 FUSE/CPU 放大。

## 逐条可疑点（与 fastdict 对照）

KOReader 侧对照：`fastdict.koplugin/main.lua` 钩 `ReaderDictionary.rawSdcv`，非模糊查询走进程内 LuaJIT；`stardict.lua` 的 `.fdx` 把 `.idx`/`.syn` 全部偏移读进内存字符串后二分；`engine.lua` 未命中只试少量英文后缀规则，不加载 Hunspell；结果在点按事件内同步返回，界面只刷一次。

1. **双帧**：12 ms 首帧等待在设备上几乎必然超时 → 占位帧 + 定义帧两次刷新。与 fastdict 单帧相比是直接可感知的差距。
2. **索引缓存无效或被取消重来**：看 `dictionary index build started/finished ... success false`、`Lookup cancelled`；带百万级 `.syn` 的字典一次建成成本高，中途取消就白费。
3. **`prepare_lexicon`**：任何书本语言都全量读启用字典的 `.idx`；非汉字书纯浪费，可与用户商量按书本脚本/语言跳过。
4. **Hunspell 首次加载**：在 worker 线程同步、不可取消；日志 `hunspell dictionary … loaded in …`。英语/俄语有内置或 `.vwf` 时不触发。
5. **未命中基础形式**：每候选 × 每字典重新走哈希链；桌面微秒级，设备取决于页缓存命中。
6. **`Release` 清 definitions**：切换或关闭卡片后重开文件 + dictzip 头，量级最小。

## 模拟器里复现双帧与各类耗时

- 冷缓存查询：`dictionary-cache/` 不存在时首次查询先建索引（>12 ms），日志里能看到早于结果帧的占位 `presented … Ui` 帧与 `dictionary status draw: Preparing…`，这是桌面上验证「首帧超时补一帧」机制的合法手段。
- 用 `--settle` 次数控制是否跨过 2 s 的 `prepare`：0 次不会跑（被 `lookup()` 清掉计时器）；≥3 次能在日志看到 `dictionary prepare: N indexes opened in …`。
- 探针步序：`sim.Screen(w, h, dpi).open_book()` + `--settle`×N + `--long-press x,y` + `--settle`。长按坐标依赖页面排版，换书或换设置后先试几个坐标，以日志出现 `dictionary search started` 为准。
- 真实词库接入：隔离状态目录写 `dictionaries.json`（`sets[].dictionaries[].id` 用绝对 `.ifo` 路径）与 `dictionary-folders.json`（`folders` 指向词库目录）。
