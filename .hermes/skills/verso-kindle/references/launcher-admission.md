# launcher writer admission 细节

## 组成

- `dist/launcher/shared.sh` 的 `pin_image`：把待运行镜像复制到 `$TMP/writer.XXXX/verso-redesign`
  （私有副本），算 sha256，要求 digest 在 `*_ARM` / `CI_BUILD_ARM` 白名单 case 内；`mv` 成 `VERIFIED`
  后才运行。`supports_live_compare`（同为常量列表）决定是否走 `--check-launch-image` 快速路径；
  不在列表里的 digest 走串行 `image_hash` 比较（正确，慢）。
- `authenticate_pin_tool`：`tools/vrd-pin`（由 `verso-pin` 构建，`stage.sh` 安装）的 sha256 必须等于
  `PIN_TOOL_SHA256`。这是独立于镜像白名单的另一条检查。`verso-pin` 本身只做私有副本校验并输出
  digest，不含白名单。
- `admit_image`：`pin_image` + 打开 writer lock（`$APP_DIR/data/.writer.lock`，fd 9）+ 用私有副本跑
  `--check-writer` 要求输出 `writer-locked` + `live_image_matches` 复核工作镜像与副本一致。
- app 侧（`crates/verso/src/main.rs`）：`--check-writer`/`--run-writer` 走
  `WriterAdmission::from_launcher`（从 fd 9 继承同一 open file description）；普通启动走
  `WriterAdmission::acquire` 自取锁；`--check-launch-image` 输出 `image-matches`。
- 失败走 `refuse_writer`，屏幕 `writer_message` 显示「Verso cannot start safely. Keep both versions
  and data.」「Close other instances or」「restore a reviewed compatible」「installation offline.」
  （`dist/kindle/verso/verso.sh` 里 `writer_message` 附近）。

## CI 注入（.github/workflows/release.yml「Build and admit release images」）

1. `cargo kindle-build --config 'profile.release.package.verso.opt-level="s"'` 与
   `cargo zigbuild --release -p verso-pin` 各跑一遍；
2. 算 `$BIN/verso` 与 `$BIN/verso-pin` 的 sha256；
3. python 改 `dist/launcher/shared.sh`：替换 `PIN_TOOL_SHA256=` 行，在 `PPW5_PHASE8_ARM=` 行后插
   `CI_BUILD_ARM=<app sha>`，把 `pin_image` 的 case 里 `"Kindle:$PPW5_PHASE8_ARM") ;;` 改成
   `"Kindle:$PPW5_PHASE8_ARM" | "Kindle:$CI_BUILD_ARM") ;;`；
4. 然后 `scripts/package.sh` 再构建一次并打包——所以注入值算自第一次构建，包内二进制来自第二次构建。

注入只改工作区，不提交进仓库。

## 去掉白名单检查

只改 `shared.sh` 的 `pin_image` 里那个 `case "$DEVICE:$digest"`（去掉白名单分支）；app 侧与
`verso-pin` 不用动。

仍然保留：私有副本（防运行中被替换）、writer lock 与 `--check-writer`、`live_image_matches`、
journal/slot 更新与回滚、`identity::owns` 路径边界、`PIN_TOOL_SHA256`（如果保留）。

失去：任何 sha 的镜像都被准入，包括手工替换进 `/mnt/us/verso-redesign/` 的任意程序或未知版本。

连带需同步：

- `supports_live_compare` 仍列 `*_ARM`；不在列表的 digest 走串行 hash 比较。删掉那批常量也能工作
  （shell 未定义变量展开为空，函数返回 false，等同降级）。
- `.github/workflows/release.yml` 的 `CI_BUILD_ARM` 注入与 case 改写可删（`PIN_TOOL_SHA256` 替换
  按是否保留 pin tool 校验决定）。
- 测试依赖这些字面量：`scripts/test-writer-admission.py`（fixture 用 `LEGACY_ARM`/`CURRENT_ARM`）、
  `scripts/test-launcher.sh`（sed 改 `*_ARM` 并断言未列入镜像被拒）、
  `scripts/perf/test-launcher-startup.py`（断言常量列表与 `supports_live_compare` 字面内容），
  不同步改会失败。
