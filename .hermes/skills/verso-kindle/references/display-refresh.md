# 阅读页刷新：代码坐标与改法配方

## 代码坐标

- 刷新模式与波形对照表：`docs/architecture.md` §4「Waveforms and flash cadence」，先读它。
- 波形决策：`crates/verso/src/platform/waveform.rs` 的 `plan_waveform` / `plan_refresh`（行号会变，
  按函数名找；行号与字面量以当前分支为准）。
- 强制整屏刷新：`crates/verso/src/screens/reader/replies.rs` 的 `cx.refresh(self.screen, mode)`。
- 文字设置面板：`crates/verso/src/screens/text_sheet.rs`。
- 追加高优先级 CSS：`crates/crengine-sys/shim/verso_cre.cpp` 的 `verso_cre_append_stylesheet`（app 侧调用点在
  `crates/verso/src/document/crengine.rs`，用于追加 Markdown 样式）。
- 书内 HTML 长度解析：`third_party/crengine/.../lvstsheet.cpp` 的
  `parse_html_length(..., parse_as_dimension=true)`，接受「数字 + `%`」，所以 `width="80%"` 能渲染，
  epubcheck 的 RSC-005 只影响合规性与第三方校验/商店流程（XHTML 的 `width` 只收整数）。

## 已试过并被回退的改法

- 把单色 REAGL 一律设 `is_flashing`（`waveform == Waveform::Reagl`）：被用户回退，原因是 MediaTek 设备
  翻页变慢/闪屏。不要原样再提；重新提出前先问清用户当时的体验，并给出只在特定面板生效或按需触发的
  方案。
- upstream master 只对 i.MX 的亮色 REAGL 设 FULL：`plan_refresh` 里
  `Column::Kindle && !caps.is_mtk && plan.waveform == Waveform::Reagl`；当前分支未必有这个分支，先确认。

## 书本灰阶 CSS 的压制配方

确认主因是书本 CSS 灰阶时才用。追加高优先级 CSS（不改 crengine C 源码）：

```css
html, body { color: #000 !important; background-color: #fff !important; }
* { color: inherit !important; background-color: transparent !important; }
```

代价：书里的灰字、表头底色、边框颜色一并消失（「忽略颜色」的必然），图片不受影响。做成新设置项还是
全局只对单色屏生效由用户定（新设置属新增功能，须用户点名）。按像素阈值二值化会丢抗锯齿与图片灰阶，
不能用它替代 CSS 覆盖。

## 设备侧读数

- `/mnt/us/verso/data/settings.json`（fork 是 `verso-redesign/`）：`untested_seen` 给型号
  （"Kindle Paperwhite 5 (2021)" 即 MediaTek MT8110，`is_mtk` 为真）、`typography.book_styles`、
  `page_flash`（0 = 永不闪）、`dark_mode`。
- `/system/version.txt` 固件号只作旁证（5.19.2 对应 PW5 / Kindle 11 (2022)）。
- OTA/launcher 的 SHA 准入（`CI_BUILD_ARM` 等）与翻页显示无关，不要把显示问题往那上面归。
