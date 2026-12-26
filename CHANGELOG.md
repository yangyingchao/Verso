# Changelog

## [Unreleased]

### Added
### Changed
### Fixed

## [v0.3.7] - 2026-12-26

### Changed

- 字典查询卡片正文与词头字号放大为 8.5 pt / 10.5 pt (0fb132c4)

### Fixed

- 从阅读页点击高亮进入 Notes 详情后移除高亮返回阅读页，不再回到高亮列表 (719cae69)

## [v0.3.6] - 2026-12-26

### Changed

- 选段操作条只在按下时反色，首格 Highlight 不再默认以深底显示 (edf95d84)
- 字典查询卡片去掉单独的词头行，字典正文与词头字号调小为 8 pt / 10 pt (c65c1e1c)
- 高亮与笔记导出改为 JSON，写到 documents 目录；Wi-Fi 传书的 highlights 下载与压缩包同步改为 JSON (85f82545)

### Removed

- 移除 Wikipedia 与翻译：选段操作条、查询卡片页签、设置页、Wi-Fi 传书页与相关设置项一并删除 (07c7cd1b)

### Fixed

- 批注保存成功后清除保存错误，重试提示不再残留 (1e311149)

## [v0.3.5] - 2026-12-25

### Changed

- 字典查询在首个命中词典后停止，减少准备与词形查找开销，快速查询不再多刷一次屏幕 (ed33757a)
- 发布产物只上传安装 zip (8b133c57)

## [v0.3.4] - 2026-12-24

### Fixed

- 单色屏忽略书内 CSS 的颜色，保留排版，翻页残影减轻

## [v0.3.3] - 2026-12-24

### Changed

- 回退把 REAGL 翻页作为 full update 发送的改动 (0178577b)

[Unreleased]: https://github.com/yangyingchao/Verso/compare/v0.3.7...HEAD
[v0.3.7]: https://github.com/yangyingchao/Verso/compare/v0.3.6...v0.3.7
[v0.3.6]: https://github.com/yangyingchao/Verso/compare/v0.3.5...v0.3.6
[v0.3.5]: https://github.com/yangyingchao/Verso/compare/v0.3.4...v0.3.5
[v0.3.4]: https://github.com/yangyingchao/Verso/compare/v0.3.3...v0.3.4
[v0.3.3]: https://github.com/yangyingchao/Verso/compare/v0.3.2...v0.3.3
