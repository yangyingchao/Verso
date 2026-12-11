# 中文取词：现状、根因与备选方案

## 现状管线

```
screens/reader/selection.rs  Gesture::LongPress → SelectionQuery::Word(point)
document/crengine.rs        select() mode 0 → sys::verso_cre_select
shim/verso_cre.cpp          word_at → expand_word → word_char（lGetCharProps 位掩码）
```

`expand_word` 向两侧吞并所有 `word_char` 为真的字符，跨 inline 节点时靠 `prevVisibleChar`/`nextVisibleChar` 遍历，不按节点截断。`word_at` 还要求命中点落在选区矩形内，否则返回无选择。

## 汉字为什么被并成整句

1. `char_props` 表只覆盖 Latin/Greek/Cyrillic 早期码位。
2. 超范围字符走 utf8proc 类别（`getCharProp`）。
3. 汉字为 `UTF8PROC_CATEGORY_LO` → `CH_PROP_LOWER`，含 `CH_PROP_ALPHA`。
4. `word_char` 只看 `ALPHA|MODIFIER|DIGIT|HYPHEN`，于是汉字符全部通过。
5. 结果：连续汉字并到标点、全角标点或空白为止，视觉上就是整句或整段。

字典侧不做二次分词：`dictionary/mod.rs` 的 `lookup()` 直接拿查询串查 StarDict 索引，整句不命中。内置 packs 只有欧洲语言，中文词条来自用户自装词典。

## 三个候选方案

| 方案 | 改动 | 代价 |
|---|---|---|
| CJK 单字成词 | shim 的 `word_char`/`expand_word` 加 CJK 判定，约十行 | 与上游一致，但只能查单字条目 |
| 词典驱动最长匹配 | 词表取自已装词典头词，双向最大匹配 | 功能完整；跨 Rust 与 shim，词表内存需上限 |
| 引入分词库 | 依赖 jieba-rs 一类 | Kindle 上的体积与内存成本未评估 |

计划选的是第二方案，已实现：词表只来自用户已装词典的头词，词表为空时回退整段。

## 第二方案的已知风险

- 内存：头词常驻内存，需条目上限或派生文件加 mmap 的退路。
- 跨节点取词：shim 应返回逐字 position 列表（`ldomXPointerEx::toString()`），不能返回拼接文本再加偏移；返回的 position 要能直接喂给 mode 2 的 `createXPointer`。补一条跨 inline 节点的单测。
- 日文：只保留纯汉字的头词会滤掉含假名的词条（如「食べる」），日文词表实际只剩纯汉字词。文档要写明，别宣称是完整日文分词。
- 无命中回退：应收缩到触点所在的单个字素簇，而不是保留整段，否则长按仍会选中整句。

## 词表构建的静默失败点

入口 `verso_dict::headwords`：顺序扫 `.idx`，每条头词后紧跟 8 或 12 字节偏移/长度，不读 `.syn`。收集后经两处过滤。以下任一发生都不向用户报错，只是词表变空或变小：

| 位置 | 条件 | 后果 |
|---|---|---|
| `Info::read` | 首行不是 `StarDict's dict ifo file`；版本不是 2.4.2/3.0.0；`idxoffsetbits` 非 32（或 64 且非 3.0.0）；缺 `bookname`/`wordcount`/`idxfilesize`；有 `.syn` 却缺 `synwordcount` | 整本丢弃 |
| `headwords` 循环 | 头词未以 NUL 结尾、超过 4096 字节、非法 UTF-8；`.idx` 提前结束 | 整本丢弃 |
| `headwords` 末尾 | `count != wordcount` | 整本丢弃（转换或重打包过的词典常见） |
| `prepare_lexicon` | 头词首字符不是汉字 | 该条丢弃 |
| `Lexicon::new` | 任一字不是汉字，或超过 8 字 | 该条丢弃 |

`prepare_lexicon` 每 256 条检查一次 `current()`；被打断就不写共享槽，且没有重试。

## prepare 的触发与取消（决定词表何时存在）

| 时点 | 条件 | 动作 |
|---|---|---|
| 书首屏呈现后 2 秒 | `after_present` 取走 `opened_at`，非 PDF | 设 `dictionary_prepare_at`，到点在 `on_tick` 调 `dictionary_service().prepare(selection)` |
| 语言检测结果改变 | `book_language()` 变化、`dictionary_prepare_at` 已清空、`dictionary` 已创建 | 用新 selection 再发一次 prepare |
| 查词 | `lookup()` 首行 | 清 `dictionary_prepare_at`，主时机的 prepare 永久取消 |
| 任何非 Prepare 词典命令 | `send()` 对该命令 `sent += 1` | 运行中的 prepare 在下一个 256 条检查点返回，不写槽 |
| 词典安装/删除/rescan/启停 | 只 `lexicons.clear()` | 不重跑 `prepare_lexicon`、不清槽，要等下次打开书 |

`lexicon(&selection)` 要求 `book_set` 与 `language` 全等；两处构造 selection 必须走同一个 `dictionary_selection()`，否则永远是 None。

## 两段式取词的位置契约

`verso_cre_word_run` 返回运行段文本与触点的字符序号，`verso_cre_word_position` 按字符边界序号返回 `ldomXPointerEx::toString()`。跨 inline 节点时文本来自 `getChar()` 逐字 append，位置来自 `(node, offset+1)`，两者字符数必须相等；Rust 侧用 `text[..range.start].chars().count()` 换算成边界序号，不要用字节偏移。

## 词表一致性

书页与词典弹层必须用同一份词表和同一个 `longest_match`，否则同一个词在两个入口得到不同选区。

槽以 `Selection`（`book_set` + `language`）为键，不是靠显式失效：set 编辑、切换书、语言变化后新 selection 与旧槽不匹配，`lexicon()` 返回 None，行为退回整句，直到下一次 prepare。真正清缓存（`Inner.lexicons`）的是 rescan、词典安装/删除与 `close`，它们不清槽也不重跑 `prepare_lexicon`。

换一本书会重新走一次 prepare，但每本词典的 `Lexicon` 从 `Inner.lexicons` 复用，不重扫 `.idx`；缓存随共享 Service 存活到进程结束。书内翻章、切 spine 不触发 prepare。
