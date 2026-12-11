---
name: verso-feature-changes
description: Use when 在 Verso 改功能或 UI：定位、一次澄清、最小改动、后台构建。
version: 1.0.0
author: Hermes Agent
license: MIT
metadata:
  hermes:
    tags: [verso, rust, eink, ui, workflow]
    related_skills: [rust-pitfalls, verso-crengine-work, coding-standards]
---

# 在 Verso 改功能或 UI

## When to Use

- 在 `/home/yyc/Work/Verso` 加控件、加开关、改屏幕行为、接一个新事件。
- 不是 crengine 文本/选词问题（那些走 `verso-crengine-work`）。

## 流程

1. **定位再说话。** `rg -n <symbol> crates/verso/src` 拿行号，读模块 `//!` 注释和该区间；UI 任务至少读到绘制、命中、事件、App 侧处理四个点，缺一个就会给出错的改法。
2. **报告一行「最小改动的形状」**，并列出每个新增符号（字段、变体、方法、配置项）的请求者；请求者为空就删掉。估算行数，让用户在你动手前能否决。
3. **新需求先澄清一个关键分叉**，一次只问一项（`clarify` 单选，推荐项在前）。其余实现细节按最小做法自行决定，并在同一段里写明「我打算这样，不认可请指出」，不要连问三题。典型分叉：状态放内存还是写 Settings 持久化。
4. **改完只跑构建**：`cargo build -p verso`。用户明确要求不加测试用例（多会话重复说过 as before），除非他当次要求，**不要新增 `#[test]`**；报告里如实写「这段逻辑没有测试覆盖」。
5. **报告**：改了什么（`path:line` 级别）、验证了什么（贴真实构建/测试输出的一行结论）、没验证什么（未跑 clippy、未上设备、未跑测试）。不复述过程。

## 触摸与手势

- 读三处再动手：判定在 `crates/verso/src/ui/gesture.rs`（`classify`），屏幕语义在 `crates/verso/src/screens/<screen>/gesture.rs`，分发在 `App::on_gesture`；只读判定层会漏掉覆盖它的 selection 与浮层分支。阈值、路由表与翻页动画链路见 `references/touch-and-gestures.md`。
- **加区域手势不要新增 `Gesture` 变体**：用 `Gesture::Swipe { from, .. }` 的起点落在哪个矩形来区分，先例是阅读界面「底边 10% 上滑开菜单」的 `screen.contains(from) && from.y >= screen.bottom() - screen.h / 10`。区域尺寸按屏幕比例或毫米换算，不写死像素；重叠区域要显式定优先级，并保住区域外的原有语义（左右滑翻页、底边上滑开菜单）。
- 手势方向只取起点到终点的位移主轴，不看路径。想区分「先上后右」这类轨迹必须在 `GestureDetector` 里加状态，不要在屏幕层猜。

## 构建与测试的执行方式

- 编译和测试一律 `terminal(background=true, notify_on_complete=true)` 起后台，再用 `process_manage` 的 `wait` 跟踪；**不要用前台 `sleep` 轮询**，也不要因为后台命令还在跑就重复启动同一命令（会阻塞在 build 目录锁上，白等一轮）。
- 只需要一个用例时用 `cargo test -p verso <test_fn_name>`（按函数名过滤，不是模块名猜）。

## 改动落地时的坑

- **小图标的点击区**：`top_drawer.rs` 里图标只有 3.7mm 宽，直接当命中区几乎点不中。用同一个几何来源（`row_parts(...)`）取 rect，再 `.at_least(t.target, t.target)` 扩到最小可点尺寸；绘制与命中必须用同一处计算，否则两者会漂移。
- **浮层里的状态活不过关闭**：`TopDrawer` 关闭即 drop。跨开合要保持的值（例如关灯前的亮度）放 `App` 字段或 `Settings`，抽屉只负责把当前值画出来。
- **`Settings` 新字段**：容器上已有 `#[serde(default)]`，新字段缺省即用 `Default::default()`，旧 `settings.json` 自动兼容，不需要写 normalize 迁移；新字段的默认值语义要在文档注释里写清（例如 0 表示「还没设置过」）。
- **新模式匹配分支里的类型名**：`DrawerEvent::Light(light)` 这种写法不引入 `Frontlight` 这个名字，分支里要构造新值时得显式 `use crate::platform::Frontlight`，否则只有 `cargo build` 才暴露（`cargo check` 也一样，别靠肉眼）。
- **测试目标可能整片编译不过**：仓库里可能存在与本次改动无关的坏测试（例如某个 `pub fn` 加了参数而调用点没跟）。先用一次定向 `cargo test` 探明，把错误原样报给用户并等他说修，不要顺手改别的文件。
- **提交、推送、加测试**都只在用户明说时做（`/commit` 或直接指令）。
