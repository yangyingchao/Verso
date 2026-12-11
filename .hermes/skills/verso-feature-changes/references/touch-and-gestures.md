# Verso 触摸输入与手势

查「某手势怎么触发某动作」时按这条链路自下而上读，不要从屏幕层反推。

## 链路

| 层 | 位置 | 作用 |
|---|---|---|
| 读取设备 | `platform/kindle/input.rs`（扫描 `/dev/input/event*` 找触摸屏）、`platform/touch.rs` | 解析 `EV_ABS` 的 `ABS_MT_SLOT`/`ABS_MT_POSITION_X/Y`/`ABS_MT_TRACKING_ID` 与 `SYN_REPORT`，每个同步周期产出 `Touch { id, phase, pos, time }`；坐标在此换算成画布像素 |
| 手势判定 | `ui/gesture.rs` | `GestureDetector::on_touch` / `on_tick`，产出 `Down`/`Move`/`Tap`/`LongPress`/`Swipe`/`Cancel`/`End` |
| 主循环 | `main.rs` | 触摸喂 `on_touch`；`next_deadline()` 参与主循环 timeout；每个循环尾部 `on_tick` 补发 long-press；`Event::Sleep`/`Wake`/USB 变化时 `gestures.reset()` |
| 分发 | `app.rs` `App::on_gesture` | 先给 notice/prompt，再给当前屏幕的 `Screen::on_gesture` |
| 屏幕语义 | `screens/<screen>/gesture.rs` | 阅读界面：`reader/gesture.rs` |
| 翻页动画 | `reader/replies.rs` → `App::swipe` → `main.rs` `take_swipe()` → `platform::set_next_swipe` → `platform/kindle/display.rs` `waveform::Swipe::plan` | 只在 `settings.page_animation` 打开且 `store.has_page_animation()` 时请求 |

## 判定阈值（`GestureConfig::for_dpi`，毫米换算成像素）

| 参数 | 值 | 含义 |
|---|---|---|
| `slop` | 3.0 mm | 起点位移不超过它且未 `wandered`，算 tap 或 long-press |
| `swipe_min` | 8.0 mm | 起点到终点距离不小于它才算 swipe |
| `swipe_max_time` | 1000 ms | 超过则拖动作 `Cancel` |
| `long_press` | 500 ms | 静止按住，由 `on_tick` 触发 `LongPress`，随后抬手是 `End` |

`classify` 的顺序：先 tap/long-press（未 `wandered` 且终点在 slop 内），再 swipe（距离与时间都满足），否则 `Cancel`。方向取 `|dx| >= |dy|` 的主轴，正负定 Right/Left 或 Down/Up。只跟踪一根手指，第二根的手指事件被丢弃。

## 阅读界面的既有语义（`screens/reader/gesture.rs`）

- `Swipe Left` → 下一页（step +1）；`Swipe Right` → 上一页（-1）。
- `Swipe Up` 且起点在底边 10% 内 → 开菜单（折叠的搜索栏优先展开）。
- 顶边留给 Top Drawer，由 `App` 处理；`Swipe Down` 无动作。
- selection 正在扩展、有浮层时先由它们消费手势，`Overlay::None` 分支才处理翻页。

## 点击区（`reader/mod.rs`）

- `Zone { Back, Forward, Menu, Bookmark }`；`tap_zone` 判定顺序：书签角 → 中间 40%x40% 菜单盒（`TapZones::menu`，即 30%–70%）→ `TapZones::back` 区域（Standard 左 30%、Mirrored 右 30%、Halves 左半）→ 其余 Forward。
- 书签角是右上角 `BOOKMARK_CORNER_MM`（12 mm）见方的方块。

## 加一个新区域手势的做法

1. 在屏幕的 `gesture` 里加矩形判定，几何来源与绘制用同一处计算；重叠区域先定优先级再写 match。
2. 复用已有动作入口（`Reader::step`、`self.menu(cx)`、菜单的 `MenuEvent` 分支），不要为此新开动作函数。
3. 保持全局兜底不变，把新分支放在兜底之前。
4. 现有覆盖在 `ui/gesture.rs` 的 `mod tests`（`Script` 辅助）与 `screens/reader/tests/redrawing.rs`（按 `Direction` 造手势）。用户不要求就不加新用例。
