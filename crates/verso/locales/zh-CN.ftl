### Verso UI Localization (English)
### To add a new language, copy this file to `crates/verso/locales/<code>.ftl`,
### set `locale-name` to its autonym, and translate the messages.
### TRANSLATING.md at the top of the repository explains the details.

## Locale Metadata

locale-name = 简体中文
# Between the whole and the fractional part of a number: 6.1 MB.
decimal-separator = .

## Common Actions & Switches

action-cancel = 取消
action-done = 完成
action-ok = 确定
action-reset-default = 重置为默认值
action-save = 保存
common-cancel = 取消
common-cancelling = 正在取消…
common-close = 关闭
common-details = 详情
common-ok = 确定
common-try-again = 重试
switch-off = 关
switch-on = 开

## Shared Formatting: Months & Dates

month-short-1 = 1月
month-short-2 = 2月
month-short-3 = 3月
month-short-4 = 4月
month-short-5 = 5月
month-short-6 = 6月
month-short-7 = 7月
month-short-8 = 8月
month-short-9 = 9月
month-short-10 = 10月
month-short-11 = 11月
month-short-12 = 12月
month-long-1 = 一月
month-long-2 = 二月
month-long-3 = 三月
month-long-4 = 四月
month-long-5 = 五月
month-long-6 = 六月
month-long-7 = 七月
month-long-8 = 八月
month-long-9 = 九月
month-long-10 = 十月
month-long-11 = 十一月
month-long-12 = 十二月
# A month after the day in a full date: 5 May 2026.
month-genitive-1 = 一月
month-genitive-2 = 二月
month-genitive-3 = 三月
month-genitive-4 = 四月
month-genitive-5 = 五月
month-genitive-6 = 六月
month-genitive-7 = 七月
month-genitive-8 = 八月
month-genitive-9 = 九月
month-genitive-10 = 十月
month-genitive-11 = 十一月
month-genitive-12 = 十二月
date-release = { $year }年{ $month }月{ $day }日
clock-date = { $year }年{ $month }月{ $day }日
clock-date-short = { $month }月{ $day }日
# The 12-hour clock in the reader's bars; $time is the hour and minutes (2:41).
clock-am = { $time } AM
clock-pm = { $time } PM
clock-since-today = 今天 { $time }
clock-since-yesterday = 昨天 { $time }
clock-since-month-day = { $month }{ $day }日
clock-since-date = { $year }年{ $month }{ $day }日
clock-ago-today = 今天
clock-ago-yesterday = 昨天
clock-ago-days =
    { $count ->
        [one] { $count } 天前
       *[other] { $count } 天前
    }

## Shared Formatting: Durations, Sizes & Domain Labels

duration-under-min = < 1 分钟
duration-min = { $minutes } 分钟
duration-hours = { $hours } 小时
duration-hours-min = { $hours } 小时 { $minutes } 分钟
size-gb = { $value } GB
size-mb = { $value } MB
book-series-number = { $series } · 第 { $number } 册
browse-folders = 文件夹
browse-all-books = 全部图书
browse-authors = 作者
browse-series = 系列
browse-genres = 分类
browse-status = 状态
browse-count-folders =
    { $count ->
        [one] { $count } 个文件夹
       *[other] { $count } 个文件夹
    }
browse-count-books =
    { $count ->
        [one] { $count } 本图书
       *[other] { $count } 本图书
    }
browse-count-authors =
    { $count ->
        [one] { $count } 位作者
       *[other] { $count } 位作者
    }
browse-count-series =
    { $count ->
        [one] { $count } 个系列
       *[other] { $count } 个系列
    }
browse-count-genres =
    { $count ->
        [one] { $count } 个分类
       *[other] { $count } 个分类
    }
browse-count-groups =
    { $count ->
        [one] { $count } 个分组
       *[other] { $count } 个分组
    }
status-reading = 在读
status-unread = 未读
status-finished = 已读完
status-did-not-finish = 未读完
library-unknown-author = 未知作者
library-standalones = 单本图书
library-count-standalones =
    { $count ->
        [one] { $count } 本单本图书
       *[other] { $count } 本单本图书
    }
library-language-unknown = 未知
library-language-detected = { $language }（检测所得）
library-language-detected-tagged = { $language }（检测所得；标记为 { $tagged }）
language-name-af = 南非荷兰语
language-name-ak = 阿坎语
language-name-sq = 阿尔巴尼亚语
language-name-am = 阿姆哈拉语
language-name-ar = 阿拉伯语
language-name-hy = 亚美尼亚语
language-name-az = 阿塞拜疆语
language-name-eu = 巴斯克语
language-name-be = 白俄罗斯语
language-name-bn = 孟加拉语
language-name-bs = 波斯尼亚语
language-name-br = 布列塔尼语
language-name-bg = 保加利亚语
language-name-my = 缅甸语
language-name-ca = 加泰罗尼亚语
language-name-zh = 中文
language-name-hr = 克罗地亚语
language-name-cs = 捷克语
language-name-da = 丹麦语
language-name-nl = 荷兰语
language-name-en = 英语
language-name-eo = 世界语
language-name-et = 爱沙尼亚语
language-name-fo = 法罗语
language-name-fi = 芬兰语
language-name-fr = 法语
language-name-fy = 弗里西亚语
language-name-gl = 加利西亚语
language-name-ka = 格鲁吉亚语
language-name-de = 德语
language-name-el = 希腊语
language-name-gu = 古吉拉特语
language-name-he = 希伯来语
language-name-hi = 印地语
language-name-hu = 匈牙利语
language-name-is = 冰岛语
language-name-id = 印度尼西亚语
language-name-ga = 爱尔兰语
language-name-it = 意大利语
language-name-ja = 日语
language-name-jv = 爪哇语
language-name-kn = 卡纳达语
language-name-kk = 哈萨克语
language-name-km = 高棉语
language-name-ko = 韩语
language-name-ky = 吉尔吉斯语
language-name-lo = 老挝语
language-name-la = 拉丁语
language-name-lv = 拉脱维亚语
language-name-lt = 立陶宛语
language-name-lb = 卢森堡语
language-name-mk = 马其顿语
language-name-ms = 马来语
language-name-ml = 马拉雅拉姆语
language-name-mt = 马耳他语
language-name-mr = 马拉地语
language-name-mn = 蒙古语
language-name-ne = 尼泊尔语
language-name-no = 挪威语
language-name-nb = 书面挪威语
language-name-nn = 新挪威语
language-name-oc = 奥克语
language-name-or = 奥里亚语
language-name-fa = 波斯语
language-name-pl = 波兰语
language-name-pt = 葡萄牙语
language-name-pa = 旁遮普语
language-name-ro = 罗马尼亚语
language-name-ru = 俄语
language-name-gd = 苏格兰盖尔语
language-name-sr = 塞尔维亚语
language-name-sn = 绍纳语
language-name-si = 僧伽罗语
language-name-sk = 斯洛伐克语
language-name-sl = 斯洛文尼亚语
language-name-es = 西班牙语
language-name-sw = 斯瓦希里语
language-name-sv = 瑞典语
language-name-tl = 他加禄语
language-name-tg = 塔吉克语
language-name-ta = 泰米尔语
language-name-tt = 鞑靼语
language-name-te = 泰卢固语
language-name-th = 泰语
language-name-tr = 土耳其语
language-name-tk = 土库曼语
language-name-uk = 乌克兰语
language-name-ur = 乌尔都语
language-name-uz = 乌兹别克语
language-name-vi = 越南语
language-name-cy = 威尔士语
language-name-yi = 意第绪语
language-name-zu = 祖鲁语
sort-title = 书名
sort-author = 作者
sort-series = 系列
sort-recently-read = 最近阅读
sort-recently-added = 最近添加
bar-item-chapter-title = 章节标题
bar-item-chapter-pages-left = 章节与剩余页数
bar-item-book-title = 书名
bar-item-author = 作者
bar-item-pages-left = 本章剩余页数
bar-item-page-in-chapter = 本章当前页
bar-item-time-left-chapter = 本章剩余时间
bar-item-percent = 百分比
bar-item-page-total = 当前页 / 总页数
bar-item-book-page = 图书页码
bar-item-time-left-book = 全书剩余时间
bar-item-clock-24 = 时钟（24 小时制）
bar-item-clock-12 = 时钟（12 小时制）
bar-item-battery = 电池
battery-level = { $percent }%
battery-level-charging = { $percent }% · 充电中
reader-bar-pages-left =
    { $count ->
        [one] 剩 { $count } 页
       *[other] 剩 { $count } 页
    }
# Pages left after the chapter title in "Chapter and pages left"; keep it short.
reader-bar-chapter-pages-left =
    { $count ->
        [one] 剩 { $count } 页
       *[other] 剩 { $count } 页
    }
reader-bar-time-left-chapter = 本章剩余 { $time }
reader-bar-time-left-book = 全书剩余 { $time }
annotation-style-highlight = 高亮
annotation-style-underline = 下划线
annotation-style-strikethrough = 删除线
color-yellow = 黄色
color-orange = 橙色
color-blue = 蓝色
color-pink = 粉色
color-green = 绿色
auto-rotate-off = 关
auto-rotate-portrait = 竖屏
auto-rotate-landscape = 横屏
auto-rotate-all = 全部

## Shared Formatting: Errors (Updates, Dictionaries, Sync, Network, SSH)

update-err-wifi-off = Wi-Fi 已关闭。请开启后检查。
update-err-not-connected = Wi-Fi 尚未连接到网络。
update-err-no-connection = 无法连接 Wi-Fi。请检查已保存的网络是否在范围内。
update-err-timeout = 更新服务器响应超时。
update-err-unreachable = 无法访问更新服务器。网络是否在线？
update-err-tls = 无法建立安全连接。请检查{ $device }的日期和时间。
update-err-not-found = 更新服务器上未找到发行版本。
update-err-http-status = 更新服务器出现问题（错误 { $code }）。
update-err-too-large = 更新服务器发送了异常大的文件。
update-err-insecure = 更新地址不安全（HTTPS）。
update-err-fetch-other = 无法下载发行信息。
update-err-no-keys = 此版本没有发行密钥，无法检查更新。
update-err-needs-newer = 此发行版本需要更新的 Verso。请手动安装。
update-err-manifest = 发行信息已损坏。
update-err-unsigned = 该发行版本未经 Verso 签名，已忽略。
update-err-stale = 服务器提供的版本比之前的更旧，已忽略。
update-err-unread = 无法读取 Verso 的更新记录。请稍后重试。
update-err-unknown = 上次检查失败。
update-status-checking = 正在检查…
# $error is one of the update-err-* sentences; $tried and $checked are clock-since-* times.
update-status-error-tried = 尝试于 { $tried }：{ $error }
update-status-error-checked = { $error } 上次检查：{ $checked }。
update-status-error-tried-checked = 尝试于 { $tried }：{ $error } 上次检查：{ $checked }。
update-status-available = Verso { $version } 已发布，需下载 { $size }。
update-status-available-checked = Verso { $version } 已发布，需下载 { $size }。检查于 { $checked }。
update-status-available-skipped = Verso { $version } 已发布，需下载 { $size }。你已跳过。
update-status-available-skipped-checked = Verso { $version } 已发布，需下载 { $size }。你已跳过。检查于 { $checked }。
update-status-from-file = Verso { $version } 可从{ $device }上的文件安装。
update-status-from-file-blocked = Verso { $version } 已在{ $device }上，但安装前还需要更多文件。
update-status-up-to-date = 已是最新。检查于 { $checked }。
update-status-never-checked = 尚未检查。
update-dl-title-wifi-off = Wi-Fi 已关闭
update-dl-title-not-connected = Wi-Fi 未连接
update-dl-title-no-connection = 无法连接 Wi-Fi
update-dl-title-tls = 无法建立安全连接
update-dl-title-server = 无法访问更新服务器
update-dl-title-verification = 更新验证失败
update-dl-title-refused = 无法安装此更新
update-dl-title-unread = 无法读取更新记录
update-dl-title-low-battery = 电量过低
update-dl-title-no-space = 空间不足
update-dl-title-up-to-date = 已是最新版本
update-dl-title-newer = 已发布更新版本
update-dl-title-update-first = 请先更新 Verso
update-dl-title-already-installed = 已安装
update-dl-title-unavailable = 不可用
update-dl-title-already-removed = 已移除
update-dl-title-stopped = 下载已停止
update-dl-title-save = 无法保存更新
update-dl-title-cancelled = 更新已取消
update-dl-err-wifi-off = 请在设置 → Wi-Fi 与传输中开启 Wi-Fi，然后重试。
update-dl-err-not-connected = Wi-Fi 已开启，但尚未加入网络。请稍后重试。
update-dl-err-manifest = 发行信息已损坏，未下载任何内容。请稍后重试。
update-dl-err-unsigned = 该发行版本未经 Verso 签名，未下载任何内容。
update-dl-err-low-battery = 电量现为 { $percent }%。请充至 { $min }% 或连接充电器后再更新。
update-dl-err-no-space = 更新需要{ $device }额外 { $size }空间。请删除一些图书后重试。
update-dl-err-disk-full = 下载过程中{ $device }存储空间已满。请删除一些图书后重试。
update-dl-err-up-to-date = Verso 已是最新版本。
update-dl-err-release-changed = 期间发布了 Verso { $version }。请再次更新以获取。
update-dl-err-module-update-first = 此下载需要最新版 Verso。请更新 Verso 后重试。
update-dl-err-module-installed = 此下载已安装。
update-dl-err-module-unknown = 此下载已不再提供。
update-dl-err-not-installed = 此下载未安装。
update-dl-err-network = 下载中断。请重试以继续。
update-dl-err-damaged = 下载的更新已损坏，未做任何更改。请稍后重试。
update-dl-err-storage = 无法将更新保存到{ $device }的存储。
update-dl-err-cancelled = 更新已取消。
update-dl-title-part-damaged = 复制的文件已损坏
update-dl-title-files-changed = 文件已更改
update-dl-title-blocked = 缺少文件
update-dl-err-part-damaged = { $file } 已损坏，未做任何更改。请重新复制。
update-dl-err-files-changed = 文件已更改或被移除。请重新复制到{ $device }。
update-dl-err-blocked = 请先将 { $files } 复制到更新文件旁边。
dict-dl-err-not-found = 服务器上未找到词典列表。
dict-dl-err-http-status = 词典服务器出现问题（错误 { $code }）。
dict-dl-err-unreachable = 无法访问词典服务器。网络是否在线？
dict-dl-err-catalog-newer = 词典列表需要更新的 Verso。
dict-dl-err-catalog-damaged = 词典列表已损坏。
dict-dl-err-catalog-unsigned = 词典列表未经 Verso 签名，已忽略。
dict-dl-err-stale = 服务器发送了更旧的词典列表，已忽略。
dict-dl-err-not-offered = 此词典已不再提供。
dict-dl-err-update-verso = 此词典需要 Verso { $version } 或更新版本。
dict-dl-err-low-battery = 电量现为 { $percent }%。请充至 { $min }% 或连接充电器。
dict-dl-err-no-space = 需要 { $needed } 可用空间，当前可用 { $free }。请先删除一些图书或词典。
dict-dl-err-disk-full = 存储空间已满。请释放一些空间后重试。
dict-dl-err-download = 下载已停止。请重试以从断点继续。
dict-dl-err-damaged = 下载已损坏，未安装任何内容。请重试。
dict-dl-err-storage = 无法保存词典：{ $error }
dict-dl-err-not-installed = 此词典未安装。
dict-dl-err-cancelled = 已取消。
sync-err-unauthorized = 用户名或密码错误
sync-err-forbidden = 服务器拒绝访问
sync-err-too-many-requests = 服务器繁忙
sync-err-status = 服务器应答 { $code }
sync-err-network = 无法访问服务器：{ $error }
sync-err-unreadable = 无法读取服务器应答
sync-err-conflict = 另一台设备有更新的位置
sync-err-not-kept = 服务器未保存位置：请检查地址和用户名
sync-err-off = 进度同步已关闭
sync-err-no-login = 未设置服务器登录信息
sync-err-storage = 无法读取已保存的同步状态
sync-addr-spaces = 地址不能包含空格
sync-addr-scheme = 地址需以 https:// 或 http:// 开头
translate-key-too-long = API 密钥过长。
translate-key-invalid = 这不像 DeepL API 密钥。
net-err-wifi-off = 无法关闭 Wi-Fi
net-err-wifi-on = 无法开启 Wi-Fi
net-err-bluetooth-switch = 无法切换蓝牙
net-err-bluetooth-on = 无法开启蓝牙
net-err-bluetooth-off = 无法关闭蓝牙
net-err-wifi-ssh = 无法切换 Wi-Fi 或 SSH
net-err-ssh-stop-wifi-on = 无法停止 SSH。Wi-Fi 保持开启。
net-err-ssh-start = 无法启动 SSH
net-err-ssh-stop = 无法停止 SSH
ssh-not-installed = 未安装（缺少 { $path }）
ssh-no-keys = 没有 SSH 密钥：请向 { $path } 添加一个

## App Shell, Prompts, Sleep, Reports & Screenshots

exit-title = 退出 Verso？
exit-button = 退出
exit-message = 将返回{ $device }的主屏幕。
exit-ssh-title = SSH 仍在运行
exit-ssh-message = Verso 关闭后 SSH 将继续运行。要关闭远程连接请停止它，或者退出并让它继续运行。
exit-ssh-stopping = 正在停止 SSH…
exit-stop-and-exit = 停止并退出
exit-stop-ssh-failed = 无法停止 SSH。请重试或选择退出。
exit-dictionary-busy = 仍在保存词典设置。请稍后重试。
usb-title = USB 已连接
usb-message =
    { $device ->
        [Kindle] Verso 在充电期间仍可使用你的图书。退出以从电脑传输图书。
       *[other] Verso 在充电期间仍可使用你的图书。退出到 { $device } 以连接电脑并传输图书。
    }
usb-exit-button =
    { $device ->
        [Kindle] 退出以连接电脑
       *[other] 退出到 { $device }
    }
usb-keep-reading = 继续阅读
sleep-refused-downloading = 更新下载期间无法休眠
sleep-refused-kept-awake = 开启“保持唤醒”时无法休眠
sleep-refused-failed = 无法让{ $device }休眠
report-saved = 报告已保存：{ $name }
report-failed = 无法创建问题报告
report-sheet-title = 问题报告已保存
report-sheet-saved =
    已保存到：
    { $path }

    请通过 Wi-Fi 传输 → 文件 → 报告（或 USB）复制它并附加到问题报告。书名已移除。
screenshot-countdown =
    { $count ->
        [one] { $count } 秒后截图 — 点击取消
       *[other] { $count } 秒后截图 — 点击取消
    }
screenshot-still-saving = 仍在保存上一张截图
screenshot-save-failed = 无法保存截图
screenshot-saved = 截图已保存：{ $name }
screenshot-no-space = 空间不足，无法截图
screenshot-frozen = Verso 重启期间无法保存
toast-save-auto-rotate-failed = 无法保存自动旋转
toast-save-auto-brightness-failed = 无法保存自动亮度
toast-save-dark-mode-failed = 无法保存深色模式
toast-save-page-animation-failed = 无法保存翻页动画
toast-save-page-buttons-failed = 无法保存翻页按钮
toast-save-orientation-failed = 无法保存屏幕方向
toast-creating-report = 正在创建问题报告…
toast-sync-setup-first = 请先在设置中配置进度同步
toast-syncing = 正在同步…
toast-synced = 已同步
untested-title = 尚未在此{ $device }上测试
untested-message = Verso 尚未在 { $model } 上测试。如有异常，请前往设置 → 帮助 → 创建问题报告。
developer-title = 开发者
developer-keep-awake = 保持唤醒
developer-keep-awake-note = 在{ $device }重启前不会自动休眠。此期间电源键和休眠套不生效。
developer-keep-awake-error = 无法更改“保持唤醒”

## Top Drawer & Rotation

tile-dark-mode = 深色模式
tile-orientation = 屏幕方向
tile-refresh = 刷新
tile-transfer = Wi-Fi 传输
tile-transfer-short = 传输
tile-settings = 设置
tile-sleep = 休眠
tile-exit = 退出
tile-report = 报告
tile-page-animation = 翻页动画
tile-swap-page-buttons = 对调翻页按钮
tile-sync = 进度同步
tile-screenshot = 截图
tile-about = 关于
drawer-turning-on = 正在开启…
drawer-turning-off = 正在关闭…
drawer-auto = 自动
drawer-on = 开
drawer-off = 关
drawer-checking = 正在检查…
drawer-unknown = 未知
drawer-starting = 正在启动…
drawer-stopping = 正在停止…
drawer-unavailable = 不可用
drawer-locked = 已锁定
drawer-clear-screen = 清屏
drawer-web-app = 网页应用
drawer-books-files = 图书与文件
drawer-all-options = 全部选项
drawer-now = 现在
drawer-to-device = 转到{ $device }
drawer-problem-report = 问题报告
drawer-ram-cpu = RAM 与 CPU
drawer-tile-animation = 动画
drawer-tile-swap-keys = 对调按键
drawer-tile-sync = 同步
drawer-in-seconds = { $seconds } 秒后
drawer-wifi-off = Wi-Fi 已关闭
drawer-waiting-wifi = 正在等待 Wi-Fi…
drawer-light = 亮度
drawer-auto-brightness = 自动
drawer-warmth = 暖色
drawer-rotation = 旋转
drawer-problems = 问题
orientation-portrait = 竖屏
orientation-landscape = 横屏
orientation-flipped = 翻转
orientation-upside-down = 上下颠倒
orientation-left = 向左
orientation-landscape-left = 横屏向左
orientation-portrait-flipped = 竖屏上下颠倒
orientation-landscape-flipped = 横屏上下颠倒
rotation-tap-top = 点击应作为顶部的一侧。
rotation-auto-rotate = 自动旋转
keyboard-search = 搜索
pager-counter = { $current } / { $total }

## Contents, Footnote & Page View

# A note, synopsis or release notes that couldn't be laid out; $error is technical.
paged-text-error = 无法排版此文本：{ $error }
contents-title = 目录
contents-leave-notes-out = 进度中不计入笔记
contents-loading = 正在加载目录…
contents-empty = 此书没有目录
contents-count-in = 计入进度
contents-leave-out = 不计入进度
contents-page-position = 第 { $label } 页
footnote-title = 注释
footnote-title-numbered = 注释 { $label }
footnote-go-to = 转到注释
footnote-empty = 此注释没有文本。
page-view-title = 页面视图
page-view-view = 视图
page-view-crop = 裁切页边距
page-view-contrast = 对比度
page-view-page = 页面
page-view-width = 宽度
page-view-columns = 分栏
page-view-grid = 网格
page-view-panels = 分格
page-view-direction = 从右到左

## Folders, Folder Choice, Dictionary Folders & KOReader Import

folder-storage = { $device } 存储
folder-add-action = 添加此文件夹
folder-use-instead = 改用此文件夹
folder-overridden = 书库文件夹由 VERSO_BOOKS 设定。
folder-library-add-note = 此文件夹及其子文件夹中的图书将显示在书库中。
folder-library-narrow-note = 书库将只显示此文件夹，而不是 { $outer }。
folder-library-already = 此文件夹已在书库中。
folder-added = 已添加 { $name }
folder-library-uses = 书库现使用 { $name }
folder-save-library-error = 无法保存书库文件夹
folder-picker-title = 添加文件夹
folder-open-error = 无法打开此文件夹。
folder-up-to = 向上到 { $folder }
folder-no-subfolders = 没有子文件夹
folder-choice-no-books = 此{ $device }上还没有图书。Verso 支持 EPUB、PDF、FB2、TXT、漫画和 Markdown，但不支持 Amazon 的 AZW3、KFX 或 MOBI 图书。可通过 Wi-Fi 从电脑或手机发送图书。
folder-choice-loose-cap = 有超过 1,000 本图书散落在{ $device }顶层任意文件夹之外，Verso 不会查看那里。请通过 USB 或 Wi-Fi 传输中的文件将它们移入文件夹。
folder-choice-loose =
    { $count ->
        [one] 有 { $count } 本图书散落在{ $device }顶层任意文件夹之外，Verso 不会查看那里。请通过 USB 或 Wi-Fi 传输中的文件将它们移入文件夹。
       *[other] 有 { $count } 本图书散落在{ $device }顶层任意文件夹之外，Verso 不会查看那里。请通过 USB 或 Wi-Fi 传输中的文件将它们移入文件夹。
    }
folder-choice-zero-books = 没有图书
folder-choice-cap-books = 超过 1,000 本图书
folder-choice-books-count =
    { $count ->
        [one] { $count } 本图书
       *[other] { $count } 本图书
    }
folder-choice-koreader-home = KOReader 的主文件夹
folder-choice-looking = 正在此{ $device }上查找图书…
folder-choice-inside-chosen = 它位于已选择的 { $folder } 中
folder-choice-keep-one = 至少保留一个文件夹
dict-folder-verso-always = 这是 Verso 的词典文件夹，始终会包含。
dict-folder-already = 已在词典文件夹中，名称为“{ $name }”。
dict-folder-max = Verso 最多只能搜索 { $max } 个文件夹。请先移除一个。
dict-folder-search-note = Verso 将在此文件夹及其子文件夹中搜索 StarDict 词典。
dict-folder-already-simple = 已在词典文件夹中。
dict-folder-save-error = 无法保存词典文件夹
dict-folders-title = 词典文件夹
dict-folders-add-koreader = 添加 KOReader 文件夹
dict-folders-rescan = 重新扫描
dict-folders-downloads = 下载
dict-folders-zero = 没有词典
dict-folders-count =
    { $count ->
        [one] { $count } 部词典
       *[other] { $count } 部词典
    }
dict-folders-not-installed = 未安装
dict-folders-not-found = 未找到
dict-folders-unreadable = 无法完整读取 · { $count }
dict-folders-limit = 文件过多 · { $count }
dict-folders-always-included = 始终包含 · { $status }
dict-folders-limit-detail = Verso 在此停止扫描，部分词典可能缺失。
dict-folders-verso-detail = Verso 始终搜索自己的文件夹。可将 StarDict 词典复制到这里，任意子文件夹均可。
dict-folders-downloads-detail = 从“获取词典”安装的词典放在这里。请在那里移除。
dict-folders-list-heading = 词典：
dict-folders-config-error = 无法读取词典文件夹设置，因此仅搜索 Verso 的文件夹。添加文件夹将替换这些设置。{ $error }
dict-folders-note = Verso 搜索这些文件夹及其子文件夹。移除文件夹不会删除任何内容。点击文件夹查看详情。
dict-folder-removed = 已移除 { $name }
ko-import-title = 从 KOReader 导入
ko-import-action = 导入
ko-import-read-failed = 无法读取 KOReader 数据。
ko-import-failed = 无法从 KOReader 导入。
ko-import-save-failed =
    { $imported }，但无法保存：{ $error }。

    请再次运行导入以完成剩余部分。
ko-import-scanning = 正在读取 KOReader 数据…
ko-import-scanning-progress = 正在读取 KOReader 数据… { $done } / { $total }
ko-import-importing-progress = 正在导入进度… { $done } / { $total }
ko-import-importing-highlights = 正在导入高亮… { $done } / { $total }
ko-import-done-none = 未从 KOReader 导入任何内容
ko-import-done-progress =
    { $count ->
        [one] 已导入 { $count } 本图书的 KOReader 进度
       *[other] 已导入 { $count } 本图书的 KOReader 进度
    }
ko-import-done-highlights =
    { $count ->
        [one] 已导入 { $count } 本图书的 KOReader 高亮
       *[other] 已导入 { $count } 本图书的 KOReader 高亮
    }
ko-import-done-both =
    { $progress ->
        [one] 已导入 { $progress } 本图书的 KOReader 进度和 { $highlights } 条高亮
       *[other] 已导入 { $progress } 本图书的 KOReader 进度和 { $highlights } 条高亮
    }
ko-import-partial-progress =
    { $total ->
        [one] 已导入 { $total } 本图书中 { $done } 本的进度
       *[other] 已导入 { $total } 本图书中 { $done } 本的进度
    }
ko-import-partial-highlights =
    { $highlights-total ->
        [one] 已导入 { $highlights-total } 本图书中 { $highlights-done } 本的高亮
       *[other] 已导入 { $highlights-total } 本图书中 { $highlights-done } 本的高亮
    }
ko-import-partial-both =
    { $total ->
        [one] 已导入 { $total } 本图书中 { $done } 本的进度
       *[other] 已导入 { $total } 本图书中 { $done } 本的进度
    }，以及 { $highlights-total ->
        [one] { $highlights-total } 本图书中 { $highlights-done } 本的高亮
       *[other] { $highlights-total } 本图书中 { $highlights-done } 本的高亮
    }
ko-import-empty = 未找到 KOReader 进度或高亮。
ko-import-empty-note = KOReader 将每本书的进度和高亮保存在书旁的一个 .sdr 文件夹中。
ko-import-found-progress =
    { $count ->
        [one] 找到 { $count } 本图书的 KOReader 进度：
       *[other] 找到 { $count } 本图书的 KOReader 进度：
    }
ko-import-not-started =
    { $count ->
        [one] { "    " }{ $count } 本在 Verso 中未开始
       *[other] { "    " }{ $count } 本在 Verso 中未开始
    }
ko-import-newer-ko =
    { $count ->
        [one] { "    " }{ $count } 本在 KOReader 中更新
       *[other] { "    " }{ $count } 本在 KOReader 中更新
    }
ko-import-newer-verso =
    { $count ->
        [one] { "    " }{ $count } 本在 Verso 中更新（已保留）
       *[other] { "    " }{ $count } 本在 Verso 中更新（已保留）
    }
ko-import-up-to-date =
    { $count ->
        [one] { "    " }{ $count } 本已是最新
       *[other] { "    " }{ $count } 本已是最新
    }
ko-import-open-skipped =
    { $count ->
        [one] { "    " }{ $count } 本在阅读器中打开（已跳过）
       *[other] { "    " }{ $count } 本在阅读器中打开（已跳过）
    }
ko-import-finished-only =
    { $count ->
        [one] { "    " }{ $count } 本标记为已读完
       *[other] { "    " }{ $count } 本标记为已读完
    }
ko-import-dnf-only =
    { $count ->
        [one] { "    " }{ $count } 本标记为未读完
       *[other] { "    " }{ $count } 本标记为未读完
    }
ko-import-finished-and-dnf = { "    " }{ $finished } 本标记为已读完，{ $dnf } 本未读完
ko-import-hl-count =
    { $count ->
        [one] { $count } 条高亮
       *[other] { $count } 条高亮
    }
ko-import-note-count =
    { $count ->
        [one] { $count } 条笔记
       *[other] { $count } 条笔记
    }
ko-import-bm-count =
    { $count ->
        [one] { $count } 个书签
       *[other] { $count } 个书签
    }
ko-import-with-highlights =
    { $books ->
        [one] { $books } 本图书有新高亮：{ $kinds }
       *[other] { $books } 本图书有新高亮：{ $kinds }
    }
ko-import-unreadable =
    { $count ->
        [one] 无法读取 { $count } 本图书：{ $names }
       *[other] 无法读取 { $count } 本图书：{ $names }
    }
ko-import-unreadable-more =
    { $count ->
        [one] 无法读取 { $count } 本图书：{ $names } 以及另外 { $more } 本
       *[other] 无法读取 { $count } 本图书：{ $names } 以及另外 { $more } 本
    }
ko-import-note-up-to-date = 没有可导入的内容：Verso 已有全部数据。
ko-import-note-one-way = 仅单向导入；KOReader 的文件不会更改。

## Updates, Rollback & What's New

update-blocked = 请正常启动 Verso 以安装更新。
update-action = 更新
update-later = 稍后
update-skip = 跳过此版本
update-no-notes = 此版本没有更新说明。
update-meta-line = 下载 { $size } · 发布于 { $date }
update-meta-two-lines =
    下载 { $size }
    发布于 { $date }
update-meta-file-line = 来自{ $device }上的文件 · 发布于 { $date }
update-meta-file-two-lines =
    来自{ $device }上的文件
    发布于 { $date }
update-file-parts = 同时安装：{ $names }
update-file-blocked = 请先将 { $files } 复制到 zip 旁边，或在下载中移除该下载。
update-whats-new = 更新内容
update-title = 更新
downloads-title = 下载
update-installing-module = 正在安装 { $name }
update-removing-module = 正在移除 { $name }
update-waiting-check = 正在等待更新检查完成…
update-refused-title = 无法重启
update-refused-body = Verso 无法保存阅读状态，因此保持打开。更新已下载，再次尝试时将安装。
update-preparing = 正在准备…
update-downloading-progress = 正在下载… { $done } / { $total }
update-checking-files = 正在检查已下载的文件…
update-updating = 正在更新…
update-restarting = 正在重启…
update-restarts-soon = Verso 即将重启。
update-to-version = 更新到 { $version }
update-note-unchanged = 未做任何更改：Verso { $version } 仍已安装。
update-note-kept = 图书、设置和阅读位置保持不变。
update-note-restarts = 下载完成后 Verso 将自动重启。图书、设置和阅读位置保持不变。
go-back-title = 退回到 Verso { $version }？
go-back-confirm = 退回
go-back-message = Verso 将重启为版本 { $previous }，且不再提示 { $current }。图书、设置和阅读位置保持不变。
go-back-going = 正在退回…
rollback-reason-exit = 启动时出错停止（错误 { $code }）。
rollback-reason-abort = 启动时因内部错误停止。
rollback-reason-signal = 启动时崩溃（信号 { $signal }）。
rollback-reason-hang = 两分钟内未打开。
rollback-reason-interrupted = 启动时两次被中断，例如因重启。
rollback-reason-install = 无法放置其文件。
rollback-reason-other = 启动器给出的原因：“{ $reason }”。
rollback-new-version = 新版本
rollback-previous-version = 上一版本
rollback-download-undone = 下载已撤销
rollback-module-requested = 按你的要求撤销了对下载的更改。{ $version } 仍已安装。
rollback-module-failed = 下载更改后 Verso 无法启动，因此已撤销更改。{ $version } 仍已安装。
rollback-title-previous = 回到上一版本
rollback-title-version = 回到 Verso { $version }
rollback-summary-requested = 按你的要求，Verso 已回到 { $version }。
rollback-summary-failed = { $from } 无法启动，因此 Verso 已回到 { $to }。
rollback-wont-offer-again = 不再提示 { $version }。
whats-new-from = 自 Verso { $version } 起
whats-new-updated-title = 已更新到 Verso { $version }
whats-new-title = Verso { $version } 更新内容

## Settings: Top-Level, Pages & Shared

settings-title = 设置
settings-search-placeholder = 搜索设置
settings-no-match = 没有匹配的设置
settings-save-failed = 无法保存{ $what }
settings-summary-lookup = 翻译：{ $translate }
settings-summary-help = 设置向导、问题报告与关于
settings-summary-about = 型号、内存、存储与 CPU
settings-page-about = 关于此{ $device }
settings-page-reading = 阅读
settings-page-display = 显示
settings-page-library = 书库
settings-page-lookup = 词典与翻译
settings-page-wifi = Wi-Fi 与传输
settings-page-updates = 更新与下载
settings-page-help = 帮助
settings-page-advanced = 高级
settings-page-dark-mode = 深色模式
settings-page-sleep-screen = 睡眠屏幕
settings-page-sleep-options = 图片
settings-page-sleep-picture = 睡眠图片
settings-page-language = 语言
settings-page-translate = 翻译
settings-page-library-folders = 书库文件夹
settings-page-home = 主页
settings-page-covers = 封面
settings-page-progress-bars = 进度条
settings-page-top-drawer = 顶部抽屉
settings-page-keyboard-layouts = 键盘布局
settings-page-text = 文本
settings-page-page-layout = 页面排版
settings-page-pages = 页面
settings-page-tap-zones = 点击区域
settings-page-highlights = 高亮
settings-page-text-files = 文本文件
settings-page-interface = 界面
settings-page-interface-font = 界面字体
settings-page-progress-sync = 进度同步
settings-page-sync-server = 服务器
settings-page-sync-options = 同步选项
settings-page-refresh = 完整刷新
settings-page-catalogs = 在线书目
settings-page-catalog-one = 书目
settings-page-catalog-folder = 图书保存到
settings-page-catalog-preset = 书目预设
settings-short-lookup = 词典
settings-short-updates = 更新
settings-short-about = 关于
settings-short-keyboard-layouts = 键盘布局
settings-short-sync-options = 同步选项
settings-kw-display = 屏幕, 显示, 方向
settings-kw-library = 图书, 位置, 文件夹
settings-kw-lookup = 查词, 释义, 词典, 翻译
settings-kw-wifi = 无线, 网络, 传输
settings-kw-updates = 版本, 升级, 更新
settings-kw-help = 支持, 缺陷, 报告
settings-kw-dark-mode = 夜间, 反色, 深色
settings-kw-sleep-screen = 屏幕保护, 壁纸, 封面, 睡眠
settings-kw-sleep-options = 屏幕保护, 壁纸, 顺序, 适配, 背景, 图片, 随机, 选中
settings-kw-sleep-picture = 屏幕保护, 壁纸, 图片, 照片, 图像, 选中, 固定, 单张
settings-kw-language = 语言, 英语, 俄语, 界面
settings-kw-translate = deepl, google, 翻译
settings-kw-top-drawer = 图块, 快捷设置, 抽屉
settings-kw-home = 最近, 统计, 阅读统计, 开始阅读
settings-kw-covers = 缩略图, 角标, 拉伸, 宽高比, 边距
settings-kw-progress-bars = 阅读, 百分比, 圆点
settings-kw-keyboard-layouts = 打字, 语言, 键盘, 布局
settings-kw-text = 字体, 字号, 字重, 粗体, 行距, 字距, 对比度, 对齐, 两端对齐, 段落, 缩进, 断字, 图书样式, css, 排版
settings-kw-page-layout = 页边距, 栏, 顶栏, 底栏, 页眉, 页脚, 进度线, 章节标记, 状态栏
settings-kw-pages = 页码, 图书页码, 出版社, 实际页数, 编号, 脚注, 尾注, 笔记
settings-kw-tap-zones = 触摸, 翻页, 左手, 半屏, 书签, rtl, 阿拉伯语, 希伯来语, 从右到左
settings-kw-highlights = 下划线, 删除线, 高亮
settings-kw-text-files = txt, 纯文本, readme
settings-kw-interface = 外观, 语言, 界面
settings-kw-interface-font = 字体, 界面, 菜单, inter
settings-kw-progress-sync = 同步, bookorbit, koreader, crosspoint, 服务器, kosync, 位置
settings-kw-sync-server = 同步, bookorbit, koreader, crosspoint, kosync, 地址, 登录, 密码, 详情, 标题, 元数据
settings-kw-sync-options = 同步, 打开, 唤醒, 间隔, wi-fi, 电池, 匹配
settings-kw-refresh = 残影, 闪屏, 刷新, 墨水屏
settings-kw-catalogs = opds, calibre, 下载图书
settings-kw-catalog-one = opds 书目
settings-kw-catalog-folder = 下载, 图书存放位置
settings-kw-catalog-preset = 预设, calibre, kavita, komga
settings-kw-about = 设备, 系统, 型号, 内存, ram, 存储, cpu, 固件, 运行时间, 监控, 版本
settings-what-auto-rotate = 自动旋转
settings-what-auto-wifi = 自动 Wi-Fi
settings-what-corner-tap = 角落点击
settings-what-reading-mark = 阅读标记
settings-what-dark-mode = 深色模式
settings-what-deepl-key = DeepL API 密钥
settings-what-drawer-tiles = 顶部抽屉图块
settings-what-exit-confirm = 退出确认
settings-what-folder-previews = 文件夹预览
settings-what-hanging = 悬挂标点
settings-what-highlight-colour = 高亮颜色
settings-what-highlight-style = 高亮样式
settings-what-home = 主页
settings-what-interface-font = 界面字体
settings-what-keyboard-layouts = 键盘布局
settings-what-kindle-store = Kindle 商店设置
settings-what-koreader = KOReader 进度
settings-what-language = 语言
settings-what-notes-progress = 笔记不计入进度
settings-what-orientation = 屏幕方向
settings-what-page-animation = 翻页动画
settings-what-page-buttons = 翻页按钮
settings-what-double-tap = 双击
settings-what-page-layout = 页面排版
settings-what-page-chars = 每页字数
settings-what-page-numbers = 页码
settings-what-page-refresh = 页面刷新
settings-what-screen-refresh = 菜单刷新
settings-what-progress-bars = 进度条
settings-what-progress-sync = 进度同步
settings-what-provider = 翻译服务
settings-what-rtl-turns = 从右到左翻页
settings-what-series-numbers = 系列序号
settings-what-format-tags = 格式标签
settings-what-settings = 设置
settings-what-skip-hidden = 跳过隐藏部分
settings-what-sleep-screen = 睡眠屏幕
settings-what-stretch-covers = 拉伸封面
settings-what-sync-address = 同步地址
settings-what-sync-options = 同步选项
settings-what-sync-password = 同步密码
settings-what-sync-server = 同步服务器
settings-what-sync-username = 同步用户名
settings-what-tap-zones = 点击区域
settings-what-transfer-code = 传输码
settings-what-text = 文本设置
settings-what-text-files = 文本文件
settings-what-prelayout = 后台预排版
settings-what-text-shaping = 文本整形
settings-what-font-hinting = 字体微调
settings-what-update-checks = 更新检查

## Settings: About

about-note-off = 页面打开时读取数值。
about-note-3s = 每 3 秒重新读取。数值包含重新读取的开销。
about-interval-3s = 3 秒
about-model = 型号
about-firmware = 固件
about-uptime = 运行时间
about-ram-pair = { $avail } / { $total } MB
about-ram-pair-est = { $avail } / { $total } MB（估计）
about-ram-free-total = RAM 可用 / 总量
about-verso-ram = Verso 已用 RAM
about-storage-free-total = 存储可用 / 总量
about-system-cpu = 系统 CPU
about-verso-cpu = Verso CPU
about-load = 负载
about-mib = { $value } MB
about-with-share = { $value } · { $percent }%
about-uptime-under-min = <1 分
about-uptime-min = { $minutes } 分
about-uptime-hours-min = { $hours } 时 { $minutes } 分
about-uptime-days-hours = { $days } 天 { $hours } 时
about-storage-gb = { $free } / { $total } GB
about-storage-mb = { $free } / { $total } MB
about-device = 设备
about-resources = 资源
about-auto-refresh = 自动刷新
about-refresh = 刷新
about-refresh-search = 刷新系统信息
about-kw-device = 型号, 固件, 版本, 运行时间
about-kw-resources = 内存, ram, 存储, cpu, 负载
about-kw-interval = 实时, 间隔, 定时
about-kw-refresh = 更新, 重新读取

## Settings: Advanced

advanced-shaping-full = 完整
advanced-shaping-light = 轻量
advanced-shaping-full-note = 使用 HarfBuzz，支持“fi”“Th”等连字，并完整支持阿拉伯语、印地语等文字。图书排版最慢。
advanced-shaping-light-note = 使用 HarfBuzz 并启用字距调整但不启用连字；图书排版快 10–30%，阿拉伯语、希伯来语和其他复杂文字自动使用“完整”。默认选项。
advanced-shaping-freetype-note = 最简单的整形方式。图书排版约快三倍，但没有连字，间距和断字可能较粗糙。
advanced-summary-shaping = { $shaping }文本整形
advanced-summary-hanging = 悬挂标点
advanced-summary-confirm-exit = 退出确认
advanced-summary-kindle-store-kept = Kindle 商店保持运行
advanced-summary-developer = 开发者模式
advanced-shaping = 文本整形
advanced-hanging = 悬挂标点
advanced-hanging-note = 行末标点悬挂到页边距中。
advanced-next-book = 两项均从下一本打开的图书起生效。
advanced-prelayout = 后台预排版
advanced-prelayout-auto = 自动
advanced-prelayout-charging = 仅充电时
advanced-prelayout-note = 空闲时预处理图书，使其打开更快。
advanced-kw-prelayout = 电池, 充电, 预处理图书, 缓存, 性能
advanced-confirm-exit = 退出前确认
advanced-confirm-exit-note = 关闭 Verso 前询问，并在 SSH 运行时询问是否停止它。
advanced-kindle-store = 停止 Kindle 商店
advanced-kindle-store-note = Verso 运行期间释放约 10 MB 内存。下次启动 Verso 时生效。
advanced-developer = 开发者
advanced-kw-shaping = 连字, 文字, 字体
advanced-kw-hanging = 排版, 页边距
advanced-kw-confirm-exit = 退出, 关闭, ssh
advanced-kw-kindle-store = 内存, ram, amazon, 商店, 服务
advanced-kw-developer = 调试

## Settings: Dark Mode & Display & Interface

dark-preset-fewer-flashes = 更少闪屏
dark-preset-fewer-flashes-note = 深色模式从不闪屏。残影会在翻页和图片中累积。
dark-preset-balanced = 均衡
dark-preset-balanced-note = 闪屏频率与浅色模式相同，且仅刷新图片中的变化部分。默认选项。
dark-preset-less-ghosting = 更少残影
dark-preset-less-ghosting-note = 每 12 页、章节开头和图片处闪屏。残影最少。
dark-preset-custom = 自定义
dark-preset-custom-note = 你自己的组合。点击预设以从某个预设重新开始。
dark-use = 使用深色模式
dark-preset = 预设
dark-preset-search = 深色模式预设
dark-full-refresh = 完整刷新
dark-refresh-as-light = 与浅色相同
dark-refresh-every-6 = 每 6 页
dark-refresh-every-12 = 每 12 页
dark-refresh-every-24 = 每 24 页
dark-refresh-never = 从不
dark-full-refresh-search = 深色模式下的完整刷新
dark-chapter-flash = 章节开头闪屏
dark-chapter-flash-search = 深色模式下章节开头闪屏
dark-pictures = 图片与封面
dark-pictures-no-flash = 不闪屏
dark-pictures-changed = 变化区域
dark-pictures-full = 完整闪屏
dark-pictures-search = 深色模式下的图片与封面
dark-kw-use = 夜间
dark-kw-refresh = 残影, 闪屏
dark-kw-pictures = 闪屏, 图像
display-auto-rotate-portrait = 竖屏时自动旋转
display-auto-rotate-landscape = 横屏时自动旋转
display-summary-no-refresh = 不完整刷新
display-summary-refresh-every-page = 每页完整刷新
display-summary-refresh-every-pages =
    { $count ->
        [one] 每 { $count } 页完整刷新
       *[other] 每 { $count } 页完整刷新
    }
display-summary-dark = 深色模式
display-orientation = 屏幕方向
display-auto-rotate-note = 竖屏和横屏保持该形状，只允许上下颠倒。
display-refresh-every-page = 每页
display-full-refresh-note = 清除残影。章节和图片处始终闪屏。
refresh-pages = 图书页面
refresh-pages-search = 图书页面的完整刷新
refresh-screens = 菜单与书库
refresh-screens-search = 菜单与书库的完整刷新
refresh-screens-note = 每次打开或关闭屏幕以及列表每页都计数。书库封面已经会闪屏。
refresh-every-screen = 每个屏幕
refresh-every-3 = 每 3 个
refresh-summary-screens =
    { $count ->
        [one] 菜单每个屏幕刷新
       *[other] 菜单每 { $count } 个屏幕刷新
    }
display-page-animation = 翻页动画
display-page-animation-note = 翻页时划过页面的动画。
display-hinting = 字体自带微调
display-hinting-note = 使用字体设计者内置的微调信息绘制字形。
display-kw-hinting = 清晰, 锐利, 像素, 网格, 字形
display-kw-orientation = 旋转, 横屏, 竖屏
display-kw-auto-rotate = 传感器, 方向, 竖屏, 横屏, 锁定
display-kw-flash = 残影, 闪屏
display-kw-animation = 动画, 滑动, 翻页
interface-font-not-found = 未找到 { $font }，使用 Inter
interface-page-sub = 字体、深色模式、顶部抽屉、键盘布局与语言
interface-kw-keyboard = 语言, 打字, 俄语, 丹麦语
keyboard-kw-layout = 键盘, 布局, 语言
keyboard-layouts-note = 开启多个时，键盘上的地球键可在它们之间切换。

## Settings: Drawer, Help, Library, Lookup & Text Files

drawer-tile-wifi-note = 开启或关闭 Wi-Fi
drawer-tile-bluetooth-note = 开启或关闭蓝牙
drawer-tile-ssh-note = 通过 Wi-Fi 的开发者访问
drawer-tile-dark-note = 开启或关闭深色模式
drawer-tile-orientation-note = 旋转屏幕
drawer-tile-refresh-note = 清除残影
drawer-tile-transfer-note = 通过浏览器传输图书和文件
drawer-tile-settings-note = 全部选项
drawer-tile-sleep-note = 等同于电源键
drawer-tile-exit-note = 返回{ $device }主屏幕
drawer-tile-report-note = 保存问题报告
drawer-tile-page-animation-note = 开启或关闭动画
drawer-tile-swap-buttons-note = 每个按钮反向翻页
drawer-tile-sync-note = 立即同步阅读位置
drawer-tile-screenshot-note =
    { $count ->
        [one] 点击后 { $count } 秒截图
       *[other] 点击后 { $count } 秒截图
    }
drawer-tile-about-note = 设备、内存、存储与 CPU
drawer-tiles-count =
    { $count ->
        [one] { $count } 个图块
       *[other] { $count } 个图块
    }
drawer-shown-count = { $shown } / { $max }
drawer-shown = 已显示
drawer-more-tiles = 更多图块
drawer-always-last = 始终在最后
drawer-full = 最多 12 个图块。请先关闭一个。
help-create-report = 创建问题报告
help-creating-report = 正在创建报告…
help-open-guide = 用户手册
help-open-guide-note = Verso 手册，适用于此版本：安装、阅读、书库、词典和设置。手册为英文。
help-kw-guide = 手册, 指南, 说明
help-run-setup = 再次运行设置向导
help-run-setup-note = 再次显示首次设置页面：书库文件夹、翻页、页面和 KOReader。
help-create-report-note = 包含版本、设置和近期日志的文本文件，用于缺陷报告。不包含书名。
help-kw-setup = 首次, 欢迎
help-kw-report = 缺陷, 日志, 反馈, 支持
# The user guide's title in the reader. The guide is in English, so this one is never translated.
user-guide-title = Verso User Guide
library-preview-stack = 叠放
library-preview-latest = 最新
library-preview-icon = 图标
library-preview-covers-note = 四本封面组成网格，最近阅读的在前。
library-preview-stack-note = 三本封面叠放，最近阅读的在前。
library-preview-latest-note = 最近阅读图书的封面。
library-preview-icon-note = 文件夹图标与图书数量。
library-folders-note = Verso 显示此处开启的文件夹及其子文件夹中的 EPUB、PDF、FB2、漫画、Markdown 和文本图书。关闭某个文件夹后，其图书和阅读进度仍保留在{ $device }上。
library-folders-count =
    { $count ->
        [one] { $count } 个文件夹
       *[other] { $count } 个文件夹
    }
library-covers-grids = 封面网格
library-covers-stacked = 叠放封面
library-covers-latest = 最新封面
library-covers-icons = 文件夹图标
library-summary-grids = 封面网格
library-summary-stacked = 叠放封面
library-summary-latest = 最新封面
library-summary-icons = 文件夹图标
library-covers-stretched = 已拉伸
library-covers-series = 系列序号
library-covers-formats = 格式
library-koreader-import = KOReader 导入
library-kw-folders = 图书, 位置, 添加文件夹
library-kw-text-files = txt, 纯文本
library-kw-home = 最近, 统计, 阅读统计
library-kw-covers = 缩略图, 角标, 拉伸, 宽高比, 边距
library-kw-koreader = 进度, 位置, koreader
library-reset-stats = 重置阅读统计
library-reset-stats-note = 删除每本图书的阅读时间、页数和会话数。已读完日期保留。
library-reset-stats-title = 重置全部阅读统计？
library-reset-stats-message = 每本图书的阅读时间、页数和会话数将被删除，连续阅读和日历也会清除。已读完日期和每日目标保留。此操作无法撤销。
library-kw-reset-stats = 统计, 阅读时间, 连续, 清除, 删除, 重新开始
catalog-none = 无
catalog-count-one = 1 个书目
catalog-count =
    { $count ->
        [one] { $count } 个书目
       *[other] { $count } 个书目
    }
catalog-add = 添加书目
catalog-empty-note = 添加书目后，可通过 Wi-Fi 在此设备上下载其中的图书。
catalog-save-to = 图书保存到
catalog-folder-default = 图书最多的文件夹
catalog-folder-default-row = 图书最多的文件夹
catalog-folder-auto = 内置默认
catalog-preset = 预设
catalog-preset-other = 其他
catalog-name = 名称
catalog-address = 地址
catalog-username = 用户名
catalog-password = 密码
catalog-login = 登录
catalog-test-connection = 测试连接
catalog-test-idle = 检查地址和登录信息而不下载。
catalog-testing = 正在测试连接…
catalog-test-ok = 已连接：地址和登录信息有效。
catalog-test-error = { $error }。
catalog-test-login = 用户名或密码错误
catalog-test-forbidden = 服务器拒绝此书目
catalog-test-not-a-catalog = 此地址不是 OPDS 书目
catalog-connected-toast = 已连接：地址和登录信息有效。
catalog-enter-password = 输入密码
catalog-not-set = 未设置
catalog-remove = 移除
catalog-remove-title = 移除书目？
catalog-remove-message = 要移除“{ $name }”吗？已下载的图书仍保存在书库中。此操作无法撤销。
catalog-removed-elsewhere = 此书目已在别处移除。
catalog-save-failed = 无法保存书目
catalog-http-warning = 此书目不加密：你的登录信息可能被网络上的他人读取。
catalog-kw-open = opds, calibre, 在线图书, 下载图书
catalog-kw-add = 新书目, opds
catalog-kw-save-to = 下载文件夹, 图书存放位置
catalog-kw-preset = calibre, calibre-web, cops, kavita, komga, gutenberg, standard ebooks
catalog-kw-name = 书目名称
catalog-kw-address = opds url, 服务器地址
catalog-kw-login = 用户名, 密码
catalog-kw-test = 检查连接
catalog-kw-remove = 删除书目
catalog-kw-folder = 下载文件夹
catalog-kw-folder-default = 自动文件夹
settings-what-catalog-folder = 下载图书的存放位置
catalog-prev = 上一页
catalog-next = 下一页
catalog-loading = 正在加载…
catalog-truncated = 仅显示前 { $limit } 项；服务器上还有更多
catalog-search-failed = 无法搜索此书目
catalog-search-placeholder = 搜索此书目
catalog-download = 下载
catalog-download-format = 下载 { $format }
catalog-sample = 试读
catalog-not-available = Verso 不支持
catalog-in-library = 已在书库中
catalog-book-gone = 此书已不在书库中
catalog-state-waiting = 等待中
catalog-state-preparing = 正在准备…
catalog-state-downloading = 正在下载 { $percent }%
catalog-state-finishing = 正在完成…
catalog-state-downloaded = 已下载
catalog-sheet-error = { $error }
catalog-err-login = 用户名或密码错误
catalog-err-wifi-off = 请开启 Wi-Fi 以下载此书
catalog-err-not-connected = 正在连接 Wi-Fi…
catalog-err-no-connection = 无法连接 Wi-Fi
catalog-err-unreachable = 无法访问书目
catalog-err-timeout = 书目响应超时
catalog-err-busy = 书目繁忙。请稍后重试
catalog-err-status = 服务器应答 { $code }
catalog-err-forbidden = 服务器拒绝此次下载
catalog-err-not-found = 此书已不在书目中
catalog-err-too-large = 此书过大，无法下载
catalog-err-space = { $device }空间不足
catalog-err-unreadable = 无法读取已下载的图书
catalog-err-live-edited = 实时数据已更改。请重新下载
catalog-err-unsupported = Verso 无法读取此格式
catalog-err-unknown-catalog = 此书已不再保存
catalog-err-disk = 无法保存图书
catalog-web-invalid = 请检查名称、地址和登录信息后重试。
catalog-web-not-found = 此书目已不再保存
catalog-web-save-failed = 无法保存书目。
home-recent-books-summary = 最近图书
home-reading-stats-summary = 阅读统计
home-continue-only = 仅显示继续阅读
home-recent-books = 最近图书
home-recent-books-note = 显示最近打开的图书，没有在读图书时显示未打开的图书。
home-reading-stats = 阅读统计
home-reading-stats-note = 在主页底部显示阅读统计卡片。阅读时间仍会记录。
home-kw-recent = 开始阅读, 书架, 封面
home-kw-stats = 统计, 时间, 连续, 卡片
covers-folder-previews = 文件夹预览
covers-stretch = 拉伸封面以填充
covers-stretch-note = 无页边距填充封面框。
covers-series-badges = 封面上的系列序号
covers-series-badges-note = 来自每本书的系列元数据。
covers-kw-previews = 缩略图
covers-kw-stretch = 宽高比, 边距, 边框, 适配
covers-kw-series = 角标
covers-format-tags = 图书上的格式
covers-format-tags-note = 在封面和列表视图中显示 PDF、CBZ、FB2 等格式。最常见的 EPUB 不显示。
covers-kw-formats = pdf, epub, cbz, fb2, 文件类型, 扩展名, 角标
progress-style-solid = 实心
progress-style-dotted = 点状
progress-by-length = 按长度
progress-style = 样式
progress-style-search = 进度条样式
progress-length = 条长随书长变化
progress-length-note = 更长的图书显示更长的条。
progress-kw-style = 阅读, 百分比, 圆点
progress-kw-length = 大小, 页数
folders-add = 添加文件夹
lookup-dictionaries = 词典
lookup-page-sub = 词典、获取词典与翻译
lookup-dictionaries-sub = StarDict 词典集、顺序与文件夹
lookup-get-dictionaries = 获取词典
lookup-get-dictionaries-sub = 可免费下载的词典
lookup-kw-dictionaries = stardict, 查词, 释义, 单词, 语言
lookup-kw-get-dictionaries = 下载, 安装, wiktionary, 同义词词典
text-files-any-size = 任意大小
text-files-over-kb = 超过 { $kb } KB
text-files-min-heading = 最小大小（KB）
text-files-min-placeholder = 大小（KB）
text-files-range-error = 请输入 0 到 100,000
text-files-show = 显示文本文件
text-files-kb = { $kb } KB
text-files-min-size = 最小大小
text-files-note = Verso 列出不小于此大小的 .txt 文件。名为 README、LICENSE 等的文件始终隐藏。0 显示所有大小。
text-files-kw-show = txt, 纯文本
text-files-kw-min = txt, kb, 小, readme

## Settings: Reading, Page Layout, Text, Tap Zones, Highlights

page-layout-top-bottom = 顶栏与底栏
page-layout-top = 顶栏
page-layout-bottom = 底栏
page-layout-progress-only = 仅进度线
page-layout-none = 不显示栏
zones-standard = 标准
zones-left-handed = 左手
zones-halves = 左右半屏
zones-standard-note = 点击左侧返回，点击其他位置前进。
zones-left-handed-note = 点击右侧返回，点击其他位置前进。
zones-halves-note = 点击左半屏返回，点击右半屏前进。
zones-swipe-tail = 左右滑动也可翻页。点击中间打开阅读器菜单。
zones-rtl-turned-off = 从右到左翻页已关闭
zones-summary-corner = 角落点击添加书签已关闭
zones-summary-mark = 阅读标记已关闭
zones-label = 点击区域
zones-corner = 点击右上角添加书签
zones-reading-mark = 长按侧边页边距可标记一行
zones-rtl = 为从右到左图书翻转翻页方向
zones-rtl-note = 在阿拉伯语、希伯来语等从右到左的图书中，点击、滑动、翻页动画、进度条和菜单滑块均从右到左运行。
zones-kw-label = 触摸, 翻页, 左手
zones-kw-corner = 移除书签
zones-kw-reading-mark = 阅读标记, 圆点, 读到哪
zones-kw-rtl = rtl, 阿拉伯语, 希伯来语, 从右到左, 方向
tap-zone-back = 返回
tap-zone-next = 前进
tap-zone-menu = 菜单
pages-screen = 屏幕页
pages-book = 图书页码
pages-summary-notes-out = 笔记不计入进度
pages-summary-notes-skipped = 已跳过笔记
pages-numbers = 页码
pages-numbers-note = 用于目录、阅读器菜单以及高亮和搜索结果列表。若图书有出版社页码，图书页码即出版社页码。
pages-hide-notes = 笔记不计入进度
pages-hide-notes-note = 适用于带注释标记的图书；目录会为单本图书单独设置。
pages-skip-hidden = 翻页时跳过隐藏章节
pages-skip-hidden-note = 从正文翻页时跳过不计入进度的注释。
pages-chars = 每页字数
pages-chars-note = 在没有出版社页码的图书中，多少字符构成一个生成的页面。
pages-kw-chars = 生成, 字符, 图书页码, 稳定页
pages-kw-numbers = 图书页码, 出版社, 实际页数, 编号
pages-kw-hide-notes = 脚注, 尾注, 隐藏, 非线形, 百分比
pages-kw-skip-hidden = 脚注, 尾注, 注释, 非线形, 翻页
reading-summary-zones = { $zone } 点击区域
reading-summary-font = { $font } { $size } pt
reading-summary-koreader = KOReader 检查
reading-summary-sync = 进度同步
reading-swap-buttons = 对调翻页按钮
reading-swap-buttons-note = 每个按钮向另一方向翻页。
reading-double-tap = 双击翻页
reading-double-tap-note = 双击 Kindle 背面或侧面可翻到下一页。
reading-koreader = 检查 KOReader 进度
reading-koreader-note = 打开图书时，提示 KOReader 中较新的位置。
reading-kw-sync = bookorbit, 服务器, 位置
reading-kw-swap = 反转, 按键
reading-kw-double-tap = 点击, 背面, 边框, 手势, 下一页
reading-kw-koreader = 同步, 位置, koreader
highlights-style = 样式
highlights-colour = 颜色
highlights-note-colour = “高亮”会以此样式和颜色保存新高亮。在高亮详情中选择样式或颜色，或长按“高亮”，也会更改此处设置。
highlights-note-mono = “高亮”会以此样式保存新高亮。在高亮详情中选择样式，或长按“高亮”，也会更改此处设置。
highlights-kw-style = 下划线, 删除线
highlights-kw-colour = 颜色
text-summary = { $font } · { $size } pt
text-applies-all-books = 适用于所有图书
text-sample-1 = 晨光熹微中，海面平缓而泛白，一行海鸥在港墙上方缓缓盘旋。
text-sample-2 = 她把信折了两折，夹进书页间，趁着雾气未散踏上了崖边小径。

## Settings: Sleep Screen

sleep-show-book-cover = 图书封面
sleep-show-pictures = 图片
sleep-show-cover-while-reading = 阅读时显示封面
sleep-order-shuffle = 随机
sleep-order-in-order = 按顺序
sleep-order-selected = 选定
sleep-fit-fill = 填充
sleep-fit-fit = 适配
sleep-bg-transparent = 透明
sleep-bg-white = 白色
sleep-bg-black = 黑色
sleep-cover-note = 正在阅读或最后阅读的图书封面。使用自己的图片请选择“图片”。
sleep-summary-cover-fill = 填充封面
sleep-summary-cover-on-white = 白色背景
sleep-folder-note = 通过 USB 或 Wi-Fi 传输 → 文件 → 睡眠图片，将 PNG 或 JPEG 图片放入 verso/sleep。
sleep-subfolders-note = 不使用 verso/sleep 子文件夹中的图片。
sleep-show = 显示
sleep-show-search = 睡眠屏幕显示内容
sleep-cover-fill = 用封面填满屏幕
sleep-cover-fill-search = 睡眠封面填满屏幕
sleep-cover-background = 封面背景
sleep-cover-background-search = 睡眠封面背景
sleep-order = 顺序
sleep-order-search = 睡眠图片顺序
sleep-picture = 图片
sleep-none = 无
# $folder is sleep-folder-note.
sleep-picture-empty = 还没有可用的图片。{ $folder }
sleep-fit = 适配
sleep-fit-search = 睡眠图片适配方式
sleep-background = 背景
sleep-background-search = 睡眠图片背景
sleep-background-note = 在图片透明部分和“适配”留边处显示。选择“透明”则显示你离开时的屏幕。
# $folder is sleep-folder-note.
sleep-pictures-note =
    { $ready ->
        [0] 没有可用的图片：改为显示图书封面
        [one] { $ready } 张图片可用
       *[other] { $ready } 张图片可用
    }。{ $folder }
sleep-pictures-note-skipped =
    { $ready ->
        [0] 没有可用的图片：改为显示图书封面
        [one] { $ready } 张图片可用
       *[other] { $ready } 张图片可用
    }，已跳过 { $skipped } 张。{ $folder }
sleep-kw-show = 屏幕保护, 壁纸, 封面, 图片
sleep-kw-cover-fill = 屏幕保护, 裁切, 缩放, 比例, 留边, 适配
sleep-kw-cover-background = 屏幕保护, 白色, 黑色, 留边
sleep-kw-order = 屏幕保护, 随机, 单张, 固定, 一张
sleep-kw-fit = 屏幕保护, 裁切, 缩放
sleep-kw-background = 屏幕保护, 透明, 叠加, 白色, 黑色

## Settings: Translate, Updates, Wi-Fi & Progress Sync

translate-summary-deepl-tier = DeepL（{ $tier }）
translate-summary-deepl-no-key = DeepL（无密钥）
translate-note-google = Google 翻译无需配置即可使用。
translate-note-google-with-key = Google 翻译已启用。切回时你的 DeepL { $tier } 密钥将保留。
translate-note-deepl-with-key = 正在使用已保存的 DeepL { $tier } API 密钥。DeepL 不支持的语言回退到 Google 翻译。
translate-note-deepl-no-key = 未保存 DeepL API 密钥 — 在添加前使用 Google 翻译。请在 Wi-Fi 传输 → 翻译中粘贴密钥。
translate-enter-key = 输入 DeepL API 密钥
translate-deepl-key = DeepL API 密钥
translate-type-key = 输入密钥
translate-key-saved = DeepL API 密钥已保存
translate-enter-api-key = 输入 API 密钥
translate-provider = 服务
translate-provider-search = 翻译服务
translate-remove-key = 移除密钥
translate-remove-key-search = 移除 DeepL 密钥
translate-wifi-transfer = Wi-Fi 传输
translate-key-removed = DeepL API 密钥已移除
translate-kw-provider = deepl, google
translate-kw-key = 令牌
translate-kw-transfer = 粘贴, 密钥
updates-summary-available = Verso { $version } 已发布
updates-summary-auto = 自动检查
updates-summary-manual = 按需检查
updates-button = 更新
updates-card-download = 下载 { $size }
updates-card-download-skipped = 下载 { $size } · 已跳过
updates-card-download-checked = 下载 { $size } · 检查于 { $when }
updates-card-from-file = 可安装{ $device }上的文件
updates-card-from-file-blocked = 已在{ $device }上，等待更多文件
updates-refused-older = { $name } 适用于较旧的 Verso。
updates-refused-not-release = { $name } 不是 0.6.0 或更新版本的 Verso 发行 zip。
updates-refused-needs-newer = { $name } 需要更新的 Verso。
updates-refused-not-signed = { $name } 未经 Verso 签名，已忽略。
updates-refused-damaged = { $name } 已损坏。
updates-dev-on = 开发者模式已开启
updates-dev-off = 开发者模式已关闭
updates-dev-off-restart = 开发者模式已关闭。请重启{ $device }以允许休眠。
updates-install-search = 安装更新
updates-version = 版本
updates-check = 检查更新
updates-whats-new = 更新内容
updates-auto-off = 关闭。Verso 仅按需检查。
updates-auto-dev = 开发安装版已关闭。
updates-auto-every = 每 { $hours } 小时，在启动或唤醒且 Wi-Fi 开启时检查。
updates-auto-check = 自动检查
updates-auto-check-search = 自动检查更新
updates-go-back = 退回到 { $version }
updates-downloads = 下载
updates-installed-version = 已安装：Verso { $version }
updates-kw-version = 关于, 构建
updates-kw-check = 升级, 新版本
updates-kw-whats-new = 发行说明, 更改
updates-kw-go-back = 降级, 回滚, 上一版本
wifi-summary-on = 开
wifi-summary-off = 关
wifi-summary-auto = 自动
wifi-note-turning-on = 正在开启…
wifi-note-turning-off = 正在关闭…
wifi-note-checking = 正在检查 Wi-Fi…
wifi-note-manual-until-sleep = 开启直到{ $device }休眠，随后转为自动。
wifi-note-auto-on = 自动。需要时开启。
wifi-note-auto-off = 自动。需要前保持关闭。
wifi-note-on-ssh = 开启。关闭 Wi-Fi 也会停止 SSH。
wifi-note-on-saved = 开启。使用{ $device }设置中保存的网络。
wifi-note-off = 关闭。开启以使用已保存的 Wi-Fi 网络。
wifi-note-unknown = 无法读取 Wi-Fi 状态。请重新打开设置重试。
wifi-auto-note-available = 需要时开启 Wi-Fi，3 分钟后关闭。
wifi-auto-note-later = 下次打开 Verso 时生效。
wifi-auto-label = 自动 Wi-Fi
wifi-transfer = Wi-Fi 传输
wifi-transfer-code-label = 要求输入传输码
wifi-transfer-code-note = 关闭后，同一 Wi-Fi 上的任何人都可打开 Wi-Fi 传输。仅请在可信网络上关闭。
wifi-section-developers = 开发者
wifi-ssh-label = SSH 服务器
wifi-kw-wifi = 无线, 网络, 互联网
wifi-kw-auto = 无线, 网络
wifi-kw-transfer = 上传, 发送, 电脑, 浏览器
wifi-kw-code = 传输码, pin, 密码, 配对, 登录
wifi-kw-ssh = 终端, 远程, 开发者
ssh-note-starting = 正在启动…
ssh-note-stopping = 正在停止…
ssh-note-port-keys = 端口 { $port }，仅密钥登录
ssh-note-host-ip =
    ssh -p { $port } root@{ $host }.local
    或 root@{ $ip }。Verso 关闭后继续运行。关闭可节省电量。
ssh-note-ip =
    ssh -p { $port } root@{ $ip }
    Verso 关闭后继续运行。关闭可节省电量。
ssh-note-waiting-wifi = 已开启。正在等待 Wi-Fi 连接…
ssh-note-no-wifi-connection = 已开启，但 Wi-Fi 尚未连接。请在{ $device }设置中检查网络。
ssh-note-no-network = 已开启，但没有网络。请开启 Wi-Fi 以连接。
sync-dir-auto = 自动
sync-dir-manual = 手动
sync-preset-other = 其他
sync-summary-check-only = { $server } · 仅检查
sync-summary-send-only = { $server } · 仅发送
sync-summary-manual = { $server } · 手动
sync-ago-just-now = 刚刚
sync-ago-minutes =
    { $count ->
        [one] { $count } 分钟前
       *[other] { $count } 分钟前
    }
sync-ago-hours =
    { $count ->
        [one] { $count } 小时前
       *[other] { $count } 小时前
    }
sync-ago-earlier = 更早
sync-note-wrong-login = 用户名或密码错误。自动同步会等待你更改登录信息。
sync-note-synced = 已同步（{ $when }）。
sync-note-unreachable = 无法访问服务器。尝试于 { $when }。
sync-note-error = { $error }。尝试于 { $when }。
sync-note-idle = 发送尚未发送的位置，并检查当前打开的图书。
sync-now = 立即同步
sync-label = 同步
sync-search = 进度同步
sync-off-note = 通过 BookOrbit 或 KOReader 同步服务器，在手机、网页阅读器或其他电子阅读器上接着阅读。
sync-check-server = 检查服务器
sync-send-position = 发送我的位置
# The row on Progress sync that opens Sync options; a short form of its title.
sync-options-row = 同步选项
sync-kw-sync = 同步, 位置, bookorbit, koreader, crosspoint, 服务器
sync-kw-check = 同步, 自动, 手动, 拉取
sync-kw-send = 同步, 自动, 手动, 推送
sync-kw-actions = 检查, 发送
sync-http-warning = 此服务器不加密：你的登录信息和阅读位置可能被网络上的他人读取。
sync-koreader-note = KOReader 的公开服务器。请先在 KOReader 中创建账户。
sync-crosspoint-library-note = 请先在 CrossPoint Sync 应用或其网站上创建账户。该应用默认隐藏没有书名或文件名的图书。
sync-server-login-missing = { $server } · 未设置登录信息
sync-username = 用户名
sync-password = 密码
sync-test-connection = 测试连接
sync-server-address-heading = 服务器地址
sync-enter-password = 输入密码
sync-server-search = 同步服务器
sync-not-set = 未设置
sync-address = 地址
sync-address-search = 同步服务器地址
sync-login = 用户名与密码
sync-testing = 正在测试连接…
sync-test-ok = 已连接：地址和登录信息有效。
sync-test-unreachable = 无法访问服务器。
sync-test-error = { $error }。
sync-test-idle = 检查地址和登录信息而不进行同步。
sync-connected-toast = 已连接
sync-server-kw-preset = bookorbit, koreader, crosspoint, kosync
sync-server-kw-address = 服务器, url
sync-server-kw-login = 登录, 账户, 用户名
sync-server-kw-test = 检查, 登录
sync-send-details = 发送图书详情
sync-send-details-note = 随位置一起发送每本图书的书名、作者、语言和文件名，以便服务器识别。
sync-server-kw-details = 同步, 元数据, 标题, 作者, 文件名
sync-opt-minutes =
    { $count ->
        [one] { $count } 分钟
       *[other] { $count } 分钟
    }
sync-opt-never = 从不
sync-opt-always = 始终
sync-opt-open-only = 仅打开时
sync-opt-wake-only = 仅唤醒时
sync-opt-checks-off = 检查关闭
sync-opt-no-reading-send = 阅读中不发送
sync-opt-every-min =
    { $count ->
        [one] 每 { $count } 分钟
       *[other] 每 { $count } 分钟
    }
sync-opt-wifi-never = 从不开启 Wi-Fi
sync-opt-wifi-always = 始终开启 Wi-Fi
sync-opt-default = 默认
sync-opt-check-open = 打开图书时检查
sync-opt-check-wake = { $device }唤醒时检查
sync-opt-check-manual-note = 仅在“检查服务器”为“自动”时使用。
sync-opt-both-checks-off-note = 两项都关闭时，检查等同于手动（仅“立即同步”时检查）。
sync-opt-send-reading = 阅读时发送
sync-opt-send-every-note = 经过此时间后在翻页时发送。关闭和休眠时始终发送。
sync-opt-send-manual-note = 仅在“发送我的位置”为“自动”时使用。
sync-opt-turn-wifi = 同步时开启 Wi-Fi
sync-opt-wifi-auto-note = 在打开、唤醒或关闭图书时，达到此电量或充电时。立即同步始终开启 Wi-Fi。
sync-opt-wifi-manual-note = 仅在启用自动 Wi-Fi 时使用（设置 → Wi-Fi 与传输）。
sync-opt-kw-check-open = 同步, 检查, 打开, 图书
sync-opt-kw-check-wake = 同步, 检查, 唤醒, 睡眠
sync-opt-kw-send-every = 同步, 发送, 间隔, 阅读, 分钟
sync-opt-kw-wifi = 同步, 无线, 电池
sync-opt-match = 匹配图书方式
sync-opt-match-contents = 文件内容
sync-opt-match-filename = 文件名
sync-opt-match-note = 与其他设备保持一致。
sync-opt-by-filename = 按文件名
sync-opt-kw-match = 同步, 匹配, 文档, 二进制, 文件名, calibre

## Dictionaries & Lookup (#19)

# $error is a technical reason; $folder a path.
dicts-warn-folder-settings = 无法读取词典文件夹设置，因此仅搜索 Verso 的文件夹。{ $error }
dicts-warn-folder-absent = { $folder } 不可用。
dicts-warn-folder-limit = { $folder } 中文件过多，部分词典可能缺失。
dicts-warn-sets-not-added = 无法将新词典添加到词典集。{ $error }
dicts-warn-prefs-unreadable = 无法读取词典偏好设置，因此所有词典均按发现顺序开启。更改词典将替换已保存的偏好设置。{ $error }
dicts-err-forget-present = 只能忘记缺失的词典。请先重新扫描。
dicts-err-delete-failed = 无法删除词典。{ $error }
dicts-err-delete-missing = 此词典已不再安装。
dicts-err-delete-not-native = 只能在此删除 Verso 文件夹中的词典。
dicts-err-delete-read-detail = 无法读取已安装的词典。
dicts-err-delete-stopped = 词典服务已停止。请重试。
dicts-err-prefs-reread = 词典偏好设置已被重新读取，因此未做任何更改。请重新操作。
dicts-err-prefs-too-big = 词典偏好设置超过 1 MiB 上限。请先移除未使用的词典集或忘记缺失的词典。
dicts-assigned-to = 已分配到 { $name }
dicts-built-in = 内置
dicts-card-always-bottom = 始终在底部
dicts-card-away-from-word = 在远离单词处打开
dicts-card-away-sub = 关：小卡片在远离单词处打开
dicts-delete = 删除
dicts-delete-dictionary = 删除…
dicts-delete-dictionary-message = 要删除“{ $name }”吗？其文件将从 Verso 的词典文件夹中移除，并会从所有词典集中忘记。此操作无法撤销。
dicts-delete-dictionary-title = 删除词典
dicts-delete-set-message = 要删除“{ $name }”吗？其词典顺序、开关选择和语言将被移除。使用它的图书将切换到对应语言的词典集或“默认”。
dicts-delete-set-title = 删除词典集
dicts-deleting = 正在删除…
dicts-detail-from-pack = 来自获取词典：{ $name }。
dicts-detail-read-error = 读取错误：
dicts-detail-source = 来源：
dicts-detail-source-path = 来源路径：
dicts-details = 详情
dicts-details-title = 词典详情
dicts-disable = 禁用
dicts-edit-language-codes = 编辑语言代码
dicts-editor-languages-placeholder = 语言代码
dicts-editor-set-placeholder = 词典集名称
dicts-enable = 启用
dicts-enter-set-name = 输入词典集名称
dicts-folders = 文件夹
dicts-forget = 忘记词典
dicts-forget-sub = 从所有词典集中移除其偏好设置
dicts-get-dictionaries = 获取词典
dicts-hint-languages = 语言代码以英文逗号分隔：en, ru, fr。留空则清除。分配语言会将其从原词典集移出。
dicts-hint-new = 新词典集默认关闭所有词典。按希望的尝试顺序开启它们。
dicts-hint-rename = 为此词典集选择一个名称。
dicts-invalid-language-tag = 无效的语言标签
dicts-languages = 语言
dicts-loc-needs-preparation = 需要准备 · { $location }
dicts-loc-read-error = 读取错误 · { $location }
dicts-lookup-card = 查词卡片
dicts-missing = 缺失
dicts-missing-details = 此词典已不在磁盘上。在你忘记它之前，其顺序和开关选择仍保留在每个词典集中。
dicts-missing-title = 缺失的词典
dicts-move-error = 无法移动此词典。请点击“重新扫描”后重试。
dicts-new-set = 新词典集
dicts-no-read-error = 没有读取错误。
dicts-not-installed = 未安装
dicts-note-card = 卡片按你上次离开时的大小打开：× 旁的展开按钮可切换。横屏时，“底部”指右侧。
dicts-note-checking = 正在检查词典…
dicts-note-dictionary-other = 此词典位于另一个文件夹，因此只能在此关闭。
dicts-note-dictionary-pack = 此词典来自获取词典。请在那里移除。
dicts-remove-in-get-dictionaries = 在获取词典中移除
dicts-note-empty-set = 未找到词典。请添加文件夹或将 StarDict 文件复制到 Verso 的词典文件夹中。
dicts-note-set = 查词会按编号顺序尝试词典。点击圆圈可开启或关闭相应词典。
dicts-note-sets = 更改立即保存。点击行进行管理。
dicts-note-warnings = 某些文件夹或偏好设置有问题。点击此处查看详情。
dicts-note-wordforms = 当词典中没有某个单词的词条时，用于查找原形。点击行查看详情。
dicts-problems-title = 词典问题
dicts-rename = 重命名
dicts-rescan = 重新扫描
dicts-retry-reading = 重试读取
dicts-save-prefs-error = 无法保存词典偏好设置：{ $error }
dicts-save-setting-error = 无法保存设置
dicts-section-options = 选项
dicts-set-default = 默认
dicts-set-fallback-sub = 未分配词典集的图书使用的后备词典集
dicts-set-languages-sub = 语言：{ $languages }
dicts-set-no-languages = 未分配语言
dicts-title = 词典
dicts-title-dictionary = 词典
dicts-title-new-set = 新词典集
dicts-title-rename-set = 重命名词典集
dicts-title-set = 词典集
dicts-title-set-languages = 设置语言
dicts-unassigned = 未分配
dicts-unavailable = 该词典已不可用
dicts-unreadable-tap = 无法读取 · 点击查看详情
dicts-wordforms = 词形
dicts-wordforms-builtin-detail = 内置于 Verso。
dicts-wordforms-details-title = { $language }词形
dicts-wordforms-error-detail = 无法读取，因此 { $language } 单词没有原形。重新扫描会再试。
dicts-wordforms-files = hunspell 文件夹中的文件：{ $files }
dicts-wordforms-footer = 当词典中没有所选 { $language } 单词的词条时，Verso 改为查找其原形。
dicts-wordforms-hunspell-detail = 来源：Hunspell 词典 { $dictionary }（{ $encoding }）。
dicts-wordforms-need-attention =
    { $count ->
        [one] { $count } 项需要处理
       *[other] { $count } 项需要处理
    }
dicts-wordforms-none = 未安装
dicts-wordforms-not-installed-detail = 未安装。当发行版本提供时，{ $language }词形位于 设置 → 更新与下载 → 下载。
dicts-wordforms-not-used = 未使用（{ $why }）：{ $files }
dicts-wordforms-offer-sub = 未安装 · 需下载 { $size }
dicts-wordforms-pack-detail = 来源：{ $source }
dicts-wordforms-row-title = { $language }词形
dicts-wordforms-russian-available = 俄语可用
dicts-wordforms-unsupported-detail = Hunspell 词典 { $dictionary } 使用 { $encoding } 编码，Verso 无法读取，因此 { $language } 单词没有原形。请安装其 UTF-8 副本并点击重新扫描。
dicts-wordforms-unsupported-sub = 不支持的编码 { $encoding } · 请使用 UTF-8 副本
dicts-wordforms-unused-first = 仅使用按名称排序的第一个
dicts-wordforms-unused-own = { $language } 使用自己的词形
lookup-action-extend = 扩展
lookup-action-highlight = 高亮
lookup-action-note = 笔记
lookup-action-search = 搜索
lookup-bar-dict = 词典
lookup-bar-extend = 扩展
lookup-bar-highlight = 高亮
lookup-bar-note = 笔记
lookup-bar-search = 搜索
lookup-bar-translate = 翻译
lookup-bar-wiki = 维基
lookup-base-forms-of =
    { $count ->
        [one] “{ $query }”的原形
       *[other] “{ $query }”的原形
    }
lookup-char-count =
    { $count ->
        [one] { $count } 个字符
       *[other] { $count } 个字符
    }
lookup-choice-chosen = 已选择
lookup-choice-this-book = 本书
lookup-choose-language = 选择语言
lookup-connecting-wifi = 正在连接 Wi-Fi…
lookup-dict-current = 当前
lookup-download = 下载
lookup-download-size = 下载（{ $size }）
lookup-empty-query = 查一个词
lookup-entry-count =
    { $count ->
        [one] { $count } 个词条
       *[other] { $count } 个词条
    }
lookup-forms-hint = 俄语词形可为 читала 找到 читать 等原形。
lookup-found-count = 找到 { $count } 条
lookup-layout-error = 无法排版此文本：{ $error }
lookup-looking-up = 正在查询…
lookup-entry-no-text = 此词条没有受支持的文本释义。
lookup-entries-omitted = [其余词条已省略]
lookup-manage = 管理词典
lookup-match-base-form = { $headwords }（原形）
lookup-match-current = 当前
lookup-match-parts = { $headwords }（拆分）
lookup-msg-disabled = 所有词典均已禁用。请打开词典启用一个。
lookup-msg-incomplete = 搜索不完整：部分词典无法读取。请打开管理词典查看详情。
lookup-msg-missing = 未找到词典。请将 StarDict 词典添加到 Verso 的 dictionaries/ 文件夹，然后打开词典并点击重新扫描。
lookup-msg-no-result = 未找到释义。请编辑上方的单词，或切换词典集。
lookup-msg-no-result-long = 未找到释义。请尝试其他词典集。
lookup-msg-read-error = 无法读取此词条。请打开管理词典查看详情，或选择其他结果。
lookup-parts-of = “{ $query }”的组成部分
lookup-picker-back = 返回
lookup-picker-choose-set = 为本书选择词典集
lookup-picker-no-languages = 没有已分配的语言
lookup-picker-set-change = 词典集：{ $set } · 更改
lookup-preparing = 正在准备…
lookup-provider-deepl-api-key = 使用你的 API 密钥
lookup-provider-deepl-no-from = 不支持从{ $language }翻译，由 Google 应答
lookup-provider-deepl-no-into = 不支持翻译为{ $language }，由 Google 应答
lookup-provider-google = Google 翻译
lookup-provider-google-sub = 无需设置
lookup-retry = 重试
lookup-save-prefs-error = 无法保存词典偏好设置
lookup-searching = 正在搜索…
lookup-submit = 查询
lookup-tab-dictionary = 词典
lookup-tab-translate = 翻译
lookup-tab-wikipedia = 维基百科
lookup-title-dictionary = 查词
lookup-title-translate = 翻译文本
lookup-title-wikipedia = 搜索维基百科
lookup-translate-already-in = 这已是{ $language }
lookup-translate-already-in-body = 它与目标翻译语言相同。请为其选择另一种语言。
lookup-translate-auto = 自动
lookup-translate-auto-detected = 自动（{ $language }）
lookup-translate-detect-auto = 自动检测
lookup-translate-fallback-from = { $service } · DeepL 不支持从{ $language }翻译
lookup-translate-fallback-into = { $service } · DeepL 不支持翻译为{ $language }
lookup-translate-fallback-no-key = { $service } · 未保存 DeepL 密钥
lookup-translate-into-which = 翻译成哪种语言？
lookup-translate-unasked = 编辑上方文字以翻译。
lookup-translate-waiting = 正在翻译…
lookup-wiki-empty-article = 此条目没有可显示的文本。
lookup-wiki-no-article-edit = 请编辑上方文字，或选择另一种语言。
lookup-wiki-no-exact = 没有精确匹配 · { $count }
lookup-wiki-opening = 正在打开“{ $title }”…
lookup-wiki-other-matches = 其他匹配
lookup-wiki-redirected = 重定向自“{ $from }”
lookup-wiki-result-count =
    { $count ->
        [one] { $count } 条结果
       *[other] { $count } 条结果
    }
lookup-wiki-searching = 正在搜索{ $language }维基百科…
lookup-wiki-unasked = 编辑上方文字以查询。
lookup-word-placeholder = 单词
online-err-busy = 此网络的请求过多。请等待一分钟后重试。
online-err-choose-another-language = 请选择另一种语言。
online-err-connecting = 请稍后重试。
online-err-no-article = 它可能已被移动或删除。
online-err-no-connection = 请检查已保存的网络是否在范围内，然后重试。
online-err-query-too-long = 请一次查询几个单词。
online-err-quota = 已达到每月字符限额。请在设置中切换到 Google，或稍后重试。
online-err-refused = 应答为“{ $code }”。请稍后重试。
online-err-status = 应答错误 { $code }。请稍后重试。
online-err-text-too-long = 请一次最多选择 4,000 个字符。
online-err-timeout = 连接可能较慢。
online-err-title-busy = { $service }繁忙
online-err-title-connecting = Wi-Fi 仍在连接
online-err-title-language = { $service }不支持此语言
online-err-title-no-article = 未找到条目
online-err-title-no-connection = 无法连接 Wi-Fi
online-err-title-problem = { $service }出现问题
online-err-title-query-too-long = 查询内容过长
online-err-title-quota = { $service }配额已用尽
online-err-title-same-language = 两种语言相同
online-err-title-text-too-long = 翻译内容过长
online-err-title-timeout = { $service }响应超时
online-err-title-tls = 无法建立安全连接
online-err-title-unauthorized = { $service }拒绝了 API 密钥
online-err-title-unreachable = 无法访问{ $service }
online-err-title-wifi-off = Wi-Fi 已关闭
online-err-tls = 请检查{ $device }的日期和时间是否正确，然后重试。
online-err-too-large = 应答过大，无法显示。
online-err-unauthorized = 请在 设置 → 词典与翻译 → 翻译 中检查 DeepL API 密钥，或在 Wi-Fi 传输中粘贴。
online-err-unreachable = 此网络可能无法访问互联网。
online-err-unreadable = 无法读取应答。
online-err-wifi-off = 请从顶部抽屉或{ $device }设置中开启，然后重试。

## Setup, Wi-Fi Transfer, Downloads & Get Dictionaries (#20)

setup-page-welcome = 欢迎
setup-page-library = 书库
setup-page-turning = 翻页
setup-page-layout = 你的页面
setup-page-koreader = 来自 KOReader
setup-page-ready = 就绪
setup-skip = 跳过
setup-back = 返回
setup-next = 下一步
setup-finish = 开始阅读
setup-skip-setup = 跳过设置
setup-start = 开始
setup-add-folder = 添加其他文件夹…
setup-welcome-subtitle = 开始前还有几个选项。每项之后都可在设置中更改。
setup-library-intro = Verso 显示此处开启的文件夹及其子文件夹中的 EPUB、PDF、FB2、漫画、Markdown 和文本图书。
setup-turning-hint-portrait = 点击上方页面试一试。左右滑动也可翻页。
setup-turning-hint-landscape = 点击左侧页面试一试。左右滑动也可翻页。
setup-zone-back = 返回：上一页。
setup-zone-next = 前进：下一页。
setup-zone-menu = 菜单：目录、笔记、字号等。
setup-zone-bookmark = 书签：标记此页，或移除其标记。
setup-corner-note = 再次点击可移除书签。
setup-gesture-menu = 点击页面中间打开菜单。
setup-gesture-drawer = 从顶部向下滑动可打开亮度、Wi-Fi 和设置。
setup-gesture-lookup = 长按单词可在词典中查询。
setup-gesture-bookmark = 点击右上角可为页面添加书签。
setup-updates-every = 每 { $hours } 小时，仅在 Wi-Fi 已开启时。
setup-ready-rerun = 再次运行设置向导：设置 → 帮助。
setup-koreader-intro = 为书库中的每本图书从 KOReader 导入阅读进度、高亮、笔记和书签。
setup-waiting-library = 正在等待书库扫描…
setup-page-count = { $current } / { $total }
transfer-stop-title = 停止 Wi-Fi 传输？
transfer-stop-message = 仍有文件正在接收。现在停止将取消它。
transfer-keep-waiting = 继续等待
transfer-stop-button = 停止
transfer-restart-title = 重启 Verso 以应用更改
transfer-restart-button = 重启
transfer-exit-button = 退出
transfer-restart-message = 你通过 Wi-Fi 更改了 Verso 的数据。Verso 启动时读取这些数据，在此之前可能会覆盖你的更改。请立即重启以应用。
transfer-exit-message = 你通过 Wi-Fi 更改了 Verso 的数据。请退出 Verso 并重新打开以应用更改；在此之前它可能会覆盖更改。退出不会保存。
transfer-later-toast = 在 Verso 再次启动前，它可能会覆盖你的更改。
transfer-restarting = 正在重启…
transfer-stopping = 正在停止…
transfer-start-again = 再次启动
transfer-saved-networks = Verso 使用{ $device }设置中保存的网络。
transfer-starting-title = 正在开启 Wi-Fi…
transfer-waiting-title = 正在等待 Wi-Fi 连接…
transfer-no-network-title = Wi-Fi 尚未连接
transfer-no-network-note = 请在{ $device }设置中检查网络，然后重试。
transfer-stopped-title = Wi-Fi 传输已停止
transfer-stopped-idle-note = 无活动 10 分钟后停止，以节省电量。
transfer-stopped-slept-note = 在{ $device }休眠时停止。
transfer-failed-wifi-title = 无法开启 Wi-Fi
transfer-failed-wifi-note = 请重试，或在{ $device }设置中开启 Wi-Fi。
transfer-failed-port-title = 80 端口已被占用
transfer-failed-port-note = { $device }上的另一程序正在使用它。
transfer-failed-server-title = 无法启动 Wi-Fi 传输
transfer-failed-server-note = 请重试。verso.log 中有详细信息。
transfer-open-prompt = 在手机或电脑上打开
transfer-or-ip = 或 { $ip }
transfer-code-label = 传输码
transfer-code-note = 仅限同一 Wi-Fi 网络。二维码包含传输码。
transfer-locked-label = 登录已锁定
transfer-locked-note = 错误传输码次数过多。请点击“完成”，然后再次打开 Wi-Fi 传输获取新传输码。
transfer-no-code-label = 无需传输码
transfer-no-code-note = 此 Wi-Fi 网络上的任何人都可打开。请在 设置 → Wi-Fi 与传输 中重新开启传输码。
transfer-received-label = 已接收
transfer-received-empty = 你发送的图书和词典会显示在这里。
transfer-activity-receiving = 正在接收…
transfer-activity-deleted = 已删除：{ $name }
transfer-activity-dictionary = 词典：{ $name }
transfer-setting-catalogs-saved = 已从网页保存书目
transfer-setting-sync-saved = 同步登录信息已保存
transfer-setting-translate = 翻译：{ $provider }
downloads-install = 安装
downloads-remove = 移除
downloads-row-installed = 已安装 · { $size }
downloads-row-available = 下载 { $size }
downloads-row-from-file = 来自{ $device }上的文件 · { $size }
downloads-row-update-first = 下载 { $size } · 请先更新 Verso
downloads-checking = 正在检查下载…
downloads-note = 安装或移除字体会让 Verso 重启。图书、设置和阅读位置保持不变。
downloads-empty-title = 还没有下载
downloads-empty-note = 发行版本提供可选字体和词形时会显示在这里。
downloads-update-first = 请先更新 Verso
downloads-update-first-note = 下载来自最新发行版本 Verso { $version }。请在 设置 → 更新与下载 中更新。
module-remove-title = 移除 { $name }？
module-remove-message = Verso 将重启回主页以移除它。其 { $size } 文件将在下次更新或下载时删除。
module-install-message = { $about }{ $download } 下载，安装后 { $unpacked }。Verso 将重启回主页以安装。
module-install-from-file-message = { $about }从{ $device }上的 { $size } 文件安装，无需下载。安装后 { $unpacked }。Verso 将重启回主页以安装。
module-fonts-reopen-note = Verso 需要重新排版图书。首次打开时可能需要更长时间。
module-blocked-remove = 请正常启动 Verso 以移除下载。
module-blocked-install = 请正常启动 Verso 以安装下载。
get-dicts-heading-books = 你的图书所用语言
get-dicts-heading-others = 其他语言
get-dicts-state-installed = 已安装
get-dicts-state-update = 更新
get-dicts-state-waiting = 等待中
get-dicts-state-preparing = 正在准备…
get-dicts-state-downloading = 正在下载 { $percent }%
get-dicts-state-unpacking = 正在解包…
get-dicts-state-installing = 正在安装…
get-dicts-state-removing = 正在移除…
get-dicts-thesaurus = { $language }同义词词典
get-dicts-licence = 许可证：{ $licence }。
get-dicts-source = 来源：{ $url }
get-dicts-search-placeholder = 语言或词典
get-dicts-needs-newer = 更新 Verso
get-dicts-failed = 失败
get-dicts-note-fetching = 正在获取词典列表…
get-dicts-note-stale = 显示来自 { $date } 的列表。{ $error }
get-dicts-note-checking = 正在检查新词典…
get-dicts-note-ready = 词典在后台安装，完成后立即可用。点击查看详情。
get-dicts-toast-removed = 已移除 { $name }
get-dicts-toast-ready = { $name } 已就绪
get-dicts-empty-search = 没有匹配的词典
get-dicts-empty = 没有可显示的词典
pack-sheet-installed = 已安装：{ $unpacked }。
pack-sheet-removing = 正在移除其 { $unpacked }。
pack-sheet-large = 较大的下载：{ $download }，安装后 { $unpacked }。请先连接充电器。
pack-sheet-update = 更新：下载 { $download }，安装后 { $unpacked }。
pack-sheet-available = 下载 { $download }，安装后 { $unpacked }。
pack-sheet-needs-newer = 需要 Verso { $version } 或更新版本。请在 设置 → 更新与下载 中更新 Verso。
get-dicts-action-update = 更新
get-dicts-action-stop = 停止

## Weekdays & Reading Stats (#25)

weekday-short-1 = 周一
weekday-short-2 = 周二
weekday-short-3 = 周三
weekday-short-4 = 周四
weekday-short-5 = 周五
weekday-short-6 = 周六
weekday-short-7 = 周日
weekday-initial-1 = 一
weekday-initial-2 = 二
weekday-initial-3 = 三
weekday-initial-4 = 四
weekday-initial-5 = 五
weekday-initial-6 = 六
weekday-initial-7 = 日
stats-books-count =
    { $count ->
        [one] { $count } 本图书
       *[other] { $count } 本图书
    }
stats-books-empty-all = 尚无已读图书。
stats-books-empty-finished = 尚无已读完图书。
stats-books-finished-count =
    { $count ->
        [one] { $count } 本已读完
       *[other] { $count } 本已读完
    }
stats-calendar-landscape-note = { $duration } · { $days } 天
stats-calendar-tap-hint = 点击某天查看阅读时段
stats-cell-hours-min = { $hours } 时 { $minutes } 分
stats-chart-daily = 每日阅读
stats-chart-days-read = 已读 { $days } 天
stats-chart-days-read-goal = 已读 { $days } 天 · 目标 { $goal }
stats-chart-monthly = 每月阅读
stats-chart-weekly = 每周阅读
stats-chart-yearly = 每年阅读
stats-chart-pages-goal = 已读 { $days } 天 · 目标 { $goal } 页
stats-compact-min = { $minutes } 分
stats-compact-pages = { $pages } 页
stats-daily-goal-heading = 每日阅读目标
stats-daily-goal-label = 每日目标
stats-day-empty = 这一天没有阅读记录。
stats-day-summary = { $duration } · { $pages } · { $sessions }
stats-day-title = { $weekday }，{ $date }
stats-days =
    { $count ->
        [one] { $count } 天
       *[other] { $count } 天
    }
stats-days-compact = { $days } 天
stats-empty-note = 打开一本书读几页。你的阅读时间、连续阅读和记录将显示在这里。
stats-empty-title = 还没有阅读统计
stats-filter-all = 全部
stats-filter-finished = 已读完
stats-finished-date = 已读完：{ $date }
stats-finished-on = 于 { $date } 读完
stats-first-read = 首次阅读：{ $date }
stats-goal-kind-pages = 页数
stats-goal-kind-time = 时长
stats-goal-left = 还剩 { $duration }
stats-goal-met = 目标已达成
stats-goal-pages-label =
    { $count ->
        [one] { $formatted } 页
       *[other] { $formatted } 页
    }
stats-goal-pages-left =
    { $count ->
        [one] 还剩 { $formatted } 页
       *[other] 还剩 { $formatted } 页
    }
stats-goal-pages-pill =
    { $count ->
        [one] 目标：{ $goal } 页
       *[other] 目标：{ $goal } 页
    }
stats-goal-pages-today-progress =
    { $count ->
        [one] 今日：{ $done } / { $goal } 页
       *[other] 今日：{ $done } / { $goal } 页
    }
stats-goal-pill = 目标：{ $goal }
stats-goal-today-progress = 今日：{ $done } / { $goal }
stats-group-by-book = 按图书分组
stats-kpi-avg-day = 平均 / 阅读日
stats-kpi-books-finished = 已读完图书
stats-kpi-days-read = 阅读天数
stats-kpi-pages-read = 阅读页数
stats-kpi-reading-pace = 阅读速度
stats-kpi-time-read = 阅读时长
stats-legend-less = 少
stats-legend-more = 多
stats-longest-label = 最长
stats-month-finished =
    { $count ->
       *[other] { $count } 本已读完
    }
stats-no-sessions = 没有阅读时段
stats-no-time-logged = 未记录时长
stats-pace-wpm = { $wpm } 词/分
stats-pages =
    { $count ->
        [one] { $formatted } 页
       *[other] { $formatted } 页
    }
stats-period-month = { $year }年{ $month }
stats-period-range = { $y1 } – { $y2 }
stats-period-week = { $year }年{ $m1 }{ $d1 }日 – { $m2 }{ $d2 }日
stats-reading-sessions = 阅读时段（{ $count }）
stats-removed-from-library = 已从书库移除
stats-removed-tag = 已移除
stats-reset = 重置
stats-reset-book = 重置
stats-reset-book-title = 重置阅读统计？
stats-reset-book-message = 将删除《{ $title }》的阅读时间、页数和阅读时段。已读完日期保留。此操作无法撤销。
stats-reset-done = 阅读统计已重置
stats-reset-error = 无法重置阅读统计
stats-save-goal-error = 无法保存目标
stats-save-setting-error = 无法保存设置
stats-sessions-count =
    { $count ->
        [one] { $count } 个阅读时段
       *[other] { $count } 个阅读时段
    }
stats-set-goal = 设置目标
stats-short-hours = { $hours } 时
stats-short-hours-min = { $hours } 时 { $minutes } 分
stats-short-kpages = { $thousands } 千
stats-span-all-time = 全部时间
stats-span-month = 月
stats-span-week = 周
stats-span-year = 年
stats-status-finished = 已读完
stats-status-rereading = 重读中
stats-streak-label = 连续阅读
stats-tab-books = 图书
stats-tab-calendar = 日历
stats-tab-overview = 概览
stats-thousands-sep = ,
stats-title = 阅读统计
stats-under-min-short = <1 分
stats-untimed-finished = 已标记为读完。Verso 中未记录阅读时间（为导入或更早读完）。
stats-untimed-finished-on = 于 { $date } 标记为读完。Verso 中未记录阅读时间（为导入或更早读完）。
stats-untitled = 无标题
stats-zero-mins = 0 分钟

## Wi-Fi Transfer Web App (#27)

web-book-added = 已添加“{ $title }”。
web-book-added-as = 已添加“{ $title }”（保存为 { $filename }）。
web-book-dnf = 未读完
web-book-dnf-progress = 未读完 · { $percent }%
web-book-done = 已读完
web-book-done-rereading = 已读完 · 重读 { $percent }%
web-book-download-title = 下载 { $name }
web-book-finished-title = 于 { $date } 读完
web-book-invalid-header = { $name }：此文件不是有效的 { $format }。其他文件请使用“文件”标签页。
web-book-new = 新
web-book-unsupported = { $name }：此处只能添加 EPUB、PDF、FB2、漫画（CBZ、CBT）、Markdown 和文本（TXT）图书。其他文件请使用“文件”标签页。
web-book-word = 图书
web-books-drop = 将图书拖放到此处，或
web-books-empty = 书库中还没有图书。
web-books-formats = 支持 .epub、.pdf、.fb2、.fbz、.fb2.zip、.cbz、.cbt、.md、.markdown 和 .txt 文件。
web-books-group-loose = 散落图书
web-books-group-root-loose = { $root }（散落）
web-books-readonly = 图书为只读，直到 Verso 重启，因为你已在“文件”中更改其数据。请在{ $device }上点击“完成”，然后重启。
web-books-search-empty = 没有图书匹配“{ $query }”。
web-cancel = 取消
web-catalog-add = 添加书目
web-catalog-address = 地址
web-catalog-confirm-delete = 这将从 Verso 移除该书目。已下载的图书仍保存在书库中。
web-catalog-delete-failed = 无法移除书目。
web-catalog-edit = 编辑 { $name }
web-catalog-empty = 还没有书目。添加一个即可在此{ $device }上通过 Wi-Fi 从其中下载图书。
web-catalog-http-hint = 此书目不加密：你的登录信息可能被网络上的他人读取。
web-catalog-name = 名称
web-catalog-password = 密码
web-catalog-password-hint = 密码不会再次显示：留空以保留已保存的密码。此页面不加密，网络上的他人可能读取登录信息：仅请在可信网络上输入。
web-catalog-password-placeholder = 已保存（留空则保留）
web-catalog-preset = 预设
web-catalog-readonly = 书目为只读，直到 Verso 重启，因为你已在“文件”中更改其数据。请在{ $device }上点击“完成”，然后重启。
web-catalog-remove = 移除
web-catalog-save = 添加书目
web-catalog-save-edited = 已保存书目。
web-catalog-save-failed = 无法保存书目。
web-catalog-saved = 已添加“{ $name }”。
web-catalog-username = 用户名
web-choose-dest-first = 请先选择目标文件夹。
web-choose-files = 选择文件
web-close = 关闭
web-confirm-delete-all-title = 删除“{ $name }”的全部内容？
web-confirm-delete-book = 这将从{ $device }移除图书文件和你的阅读进度。
web-confirm-delete-dict = 这将从 Verso 的文件夹中移除该词典及其索引缓存。
web-confirm-delete-file = 这将从{ $device }移除该文件。
web-confirm-delete-folder-fallback = 这将移除该文件夹及其中的所有内容。
web-confirm-delete-koreader = KOReader 及其全部设置、阅读进度和高亮将被删除。此操作无法撤销。
web-confirm-delete-library = 这是或包含书库文件夹：其中的每本图书连同阅读进度都会被删除。此操作无法撤销。
web-confirm-delete-link = 这将从{ $device }上移除该链接（不会删除目标）。
web-confirm-delete-shot = 这将从{ $device }移除该截图。
web-confirm-delete-title = 删除“{ $name }”？
web-create = 创建
web-deepl-key-hint = 免费密钥（deepl.com 每月最多 500,000 字符）以 :fx 结尾；Pro 密钥会自动识别。DeepL 不支持的语言回退到 Google 翻译。你的密钥仅保存在此{ $device }上，不会出现在问题报告中。此页面不加密，网络上的他人可能读取密钥：仅请在可信网络上粘贴。
web-deepl-key-label = DeepL API 密钥
web-deepl-key-placeholder = 粘贴 DeepL API 密钥（免费密钥以 :fx 结尾）
web-deepl-key-removed = 已移除 DeepL API 密钥。
web-deepl-key-saved = 已保存 DeepL API 密钥并切换到 DeepL。
web-deepl-paste-first = 请先粘贴 DeepL API 密钥。
web-deepl-remove = 移除密钥
web-deepl-save = 保存密钥
web-deepl-saved-badge = ✓ 已保存
web-delete = 删除
web-delete-book-failed = 无法删除图书。
web-delete-dict-failed = 无法删除词典。
web-delete-everything = 全部删除
web-delete-failed = 无法删除。
web-delete-label = 删除 { $name }
web-delete-shot-failed = 无法删除截图。
web-deleted-item = 已删除“{ $name }”。
web-dict-fallback-name = 词典
web-dict-incomplete = 词典文件不完整。
web-dict-installed = 已安装 { $name }。
web-dict-start-failed = 无法开始上传词典。
web-dict-unpacking = 正在解包…
web-dict-unsupported-archive = { $name }：不支持的归档格式。请先解包，或重新打包为 .zip、.tar.gz 或 .tar.bz2。
web-dict-unsupported-file = { $name }：请发送 .zip、.tar.gz 或 .tar.bz2 归档，或零散的 StarDict 文件。其他文件请使用“文件”标签页。
web-dict-upload-cancelled = 已取消词典上传。
web-dict-upload-incomplete = 词典上传未完成。请重试。
web-dict-words =
    { $count ->
        [one] { $formatted } 个词
       *[other] { $formatted } 个词
    }
web-dicts-drop = 将 StarDict 归档或零散文件拖放到此处，或
web-dicts-empty = 还没有安装词典。
web-dicts-formats = 支持 .zip、.tar.gz、.tar.bz2，或零散的 .ifo/.idx/.dict/.syn 文件。
web-dicts-installed =
    { $count ->
        [one] 已安装 { $count } 部词典
       *[other] 已安装 { $count } 部词典
    }
web-dismiss = 关闭
web-download = 下载
web-download-all-zip = 全部下载（.zip）
web-download-label = 下载 { $name }
web-enter-name = 请输入名称。
web-files-drop = 将文件拖放到此处，或
web-files-files-count =
    { $count ->
        [one] { $count } 个文件
       *[other] { $count } 个文件
    }
web-files-folders-count =
    { $count ->
        [one] { $count } 个文件夹
       *[other] { $count } 个文件夹
    }
web-files-live-note = Verso 重启后才会使用此处的更改：请在{ $device }上点击“完成”，然后重启。在此之前“图书”标签页为只读。
web-restart-first = 请先重启 Verso 以应用你的编辑：在{ $device }上点击“完成”。
web-files-show-hidden = 显示隐藏文件
web-files-shortcut-books = 图书
web-files-shortcut-fonts = 字体
web-files-shortcut-dictionaries = 词典
web-files-shortcut-exports = 导出
web-files-shortcut-screenshots = 截图
web-files-shortcut-sleep = 睡眠图片
web-files-shortcut-reports = 报告
web-files-shortcut-everything = 全部
web-folder-create-failed = 无法创建文件夹。
web-folder-created = 已创建文件夹“{ $name }”。
web-folder-empty = 此文件夹为空。
web-folder-holds = 此文件夹包含 { $files } 和 { $folders }（{ $size }）。其中的所有内容都会被删除。
web-folder-holds-more = 此文件夹包含超过 { $files } 和 { $folders }（{ $size }）。其中的所有内容都会被删除。
web-folder-name-placeholder = 文件夹名称
web-folder-open-failed = 无法打开该文件夹。
web-folder-readonly = 此文件夹为只读。
web-footer-source = 源代码 (AGPLv3)
web-gone-body = 请再次在{ $device }上打开 Wi-Fi 传输，然后刷新此页面。
web-gone-title = Wi-Fi 传输已停止
web-hl-all = 全部高亮
web-hl-all-error = 无法加载高亮。
web-hl-all-filter-empty = 没有高亮匹配这些筛选条件。
web-hl-all-results =
    { $count ->
        [one] { $count } 条结果
       *[other] { $count } 条结果
    }
web-hl-all-search-label = 搜索全部高亮
web-hl-all-search-placeholder = 搜索全部高亮…
web-hl-books-count =
    { $count ->
        [one] { $count } 本图书有高亮
       *[other] { $count } 本图书有高亮
    }
web-hl-bookmarks-count =
    { $count ->
        [one] { $count } 个书签
       *[other] { $count } 个书签
    }
web-hl-by-book = 按图书
web-hl-chip-bookmarks = 书签
web-hl-chip-notes = 笔记
web-hl-color-blue = 蓝色
web-hl-color-green = 绿色
web-hl-color-orange = 橙色
web-hl-color-pink = 粉色
web-hl-color-yellow = 黄色
web-hl-count =
    { $count ->
        [one] { $count } 条高亮
       *[other] { $count } 条高亮
    }
web-hl-copy = 复制
web-hl-copied = 已复制
web-hl-download-label = 下载《{ $name }》的高亮
web-hl-download-title = 下载 Markdown 高亮
web-hl-empty = 还没有高亮。
web-hl-filter-label = 筛选高亮
web-hl-notes-count =
    { $count ->
        [one] { $count } 条笔记
       *[other] { $count } 条笔记
    }
web-hl-preview-bookmark = 书签
web-hl-preview-error = 无法加载本书的高亮。
web-hl-preview-label = 预览《{ $name }》的高亮
web-hl-preview-loading = 正在加载高亮…
web-hl-preview-note = 笔记
web-hl-preview-search-empty = 没有高亮匹配“{ $query }”。
web-hl-preview-search-label = 搜索本书的高亮
web-hl-preview-search-placeholder = 搜索高亮…
web-hl-preview-title = 预览高亮
web-hl-preview-untitled = 无标题
web-hl-preview-untitled-chapter = 无标题章节
web-hl-search-empty = 没有带高亮的图书匹配“{ $query }”。
web-hl-show-more = 显示更多（剩余 { $count }）
web-hl-style-highlight = 高亮
web-hl-style-strikethrough = 删除线
web-hl-style-underline = 下划线
web-hl-view-label = 高亮视图
web-kept-existing = 保留了已有文件：{ $name }。
web-loading = 正在加载…
web-login-busy = 请稍等片刻后重试。
web-login-locked = 错误传输码次数过多。登录已锁定：请在{ $device }上点击“完成”，然后再次打开 Wi-Fi 传输获取新传输码。
web-login-new-code = 尝试次数过多。{ $device }现在显示新传输码。
web-login-wrong = 该传输码无效。请检查{ $device }上的传输码。
web-more-queued =
    { $count ->
       *[other] 还有 { $count } 项排队
    }
web-move = 移动
web-move-confirm-title = 移动“{ $name }”？
web-move-dialog-title = 移动“{ $name }”
web-move-failed = 无法移动。
web-move-here = 移到此处
web-move-label = 移动 { $name }
web-needs-documents-move = { $device }将图书存放在“documents”中：一旦移动，{ $device }的主屏幕将找不到它们。
web-needs-documents-rename = { $device }将图书存放在“documents”中：一旦重命名，{ $device }的主屏幕将找不到它们。
web-needs-koreader-move = KOReader 需要此文件夹：一旦移动，KOReader 将无法启动。
web-needs-koreader-rename = KOReader 需要此文件夹：一旦重命名，KOReader 将无法启动。
web-needs-library-move = 这是或包含 Verso 的书库文件夹：一旦移动，在你于 设置 → 书库 中添加新位置之前，Verso 将不会显示其中的图书。
web-needs-library-rename = 这是或包含 Verso 的书库文件夹：一旦重命名，在你于 设置 → 书库 中添加新位置之前，Verso 将不会显示其中的图书。
web-new-folder-btn = + 新建文件夹
web-new-folder-label = 新文件夹名称
web-new-name-label = 新名称
web-no-folders-here = 此处没有文件夹。
web-ok = 确定
web-provider-google = Google 翻译
web-readonly = 只读
web-rename = 重命名
web-rename-confirm-title = 重命名“{ $name }”？
web-rename-dialog-title = 重命名“{ $name }”
web-rename-failed = 无法重命名。
web-rename-label = 重命名 { $name }
web-replace = 替换
web-replace-body = 此文件夹中已存在同名文件。
web-replace-title = 替换“{ $name }”？
web-save = 保存
web-save-to = 保存到：
web-search-books-label = 搜索图书
web-search-books-placeholder = 搜索图书…
web-search-highlighted-label = 搜索带高亮的图书
web-settings-catalogs = 书目
web-settings-sync = 同步
web-settings-translation = 翻译
web-shot-close = 关闭预览
web-shot-next = 下一张截图
web-shot-prev = 上一张截图
web-shot-view = 查看 { $name }
web-shot-viewer-label = 截图预览 — 使用左右方向键浏览，Esc 关闭
web-shots-count =
    { $count ->
        [one] { $count } 张截图
       *[other] { $count } 张截图
    }
web-shots-empty = 还没有截图。请在{ $device }上点击顶部抽屉中的“截图”图块，3 秒后截图。
web-shots-newest = 最新
web-shots-oldest = 最旧
web-shots-sort-label = 截图排序
web-signin-code-label = 传输码
web-signin-connect = 连接
web-signin-prompt = 输入{ $device }上显示的传输码。
web-signin-warning = 此页面不加密：仅请在可信网络上使用 Wi-Fi 传输。
web-size-b = { $value } B
web-size-gb = { $value } GB
web-size-kb = { $value } KB
web-size-mb = { $value } MB
web-status-battery = 电量 { $percent }%
web-status-battery-charging = 电量 { $percent }%，充电中
web-status-free = 可用 { $size }
web-sync-address = 服务器地址
web-sync-address-needs-password = 新服务器需要重新输入密码。
web-sync-enter-password = 请先输入密码。
web-sync-http-hint = 此服务器不加密：你的登录信息和阅读位置可能被网络上的他人读取。
web-sync-koreader-hint = KOReader 的公开服务器在{ $device }上选择，因此不使用此地址。
web-sync-crosspoint-hint = CrossPoint Sync 的托管服务器在{ $device }上选择，因此不使用此地址。
web-sync-login = 进度同步登录
web-sync-mode-off = 进度同步已关闭。请在{ $device }上开启并选择服务器：设置 → 阅读 → 进度同步。
web-sync-mode-on = 请在{ $device }上开启或关闭同步并选择服务器：设置 → 阅读 → 进度同步。
web-sync-password = 密码
web-sync-password-hint = 此{ $device }上仅保存密码的哈希值，且不再显示：留空则保留已保存的密码。此页面不加密，网络上的他人可能读取登录信息：仅请在可信网络上输入。
web-sync-password-placeholder = 已保存（留空则保留）
web-sync-readonly = 同步设置是只读的，直到 Verso 重启，因为你已在“文件”中更改其数据。请在{ $device }上点击“完成”，然后重启。
web-sync-save-failed = 无法保存同步设置。
sync-web-address-too-long = 地址过长。
sync-web-address-spaces = 地址不能包含空格。
sync-web-address-scheme = 地址需以 https:// 或 http:// 开头。
sync-web-address-needs-password = 新服务器需要重新输入密码。
sync-web-invalid-username = 用户名无效。
sync-web-password-empty = 请输入密码。
sync-web-password-too-long = 密码过长。
web-sync-saved = 已保存同步登录信息。请在{ $device }上点击“测试连接”进行检查。
web-sync-username = 用户名
web-tab-books = 图书
web-tab-dictionaries = 词典
web-tab-files = 文件
web-tab-highlights = 高亮
web-tab-screenshots = 截图
web-tab-settings = 设置
web-translate-hint-deepl = DeepL（{ $tier }）已针对支持的语言启用；其他语言回退到 Google 翻译。
web-translate-hint-deepl-no-key = 已选择 DeepL，但尚未保存 API 密钥 — 在下方粘贴前使用 Google 翻译。
web-translate-hint-google = Google 翻译已启用。无需 API 密钥即可使用。
web-translate-readonly = 翻译设置是只读的，直到 Verso 重启，因为你已在“文件”中更改其数据。请在{ $device }上点击“完成”，然后重启。
web-translate-save-failed = 无法保存翻译设置。
web-translate-switched-deepl = 已切换到 DeepL。
web-translate-switched-google = 已切换到 Google 翻译。
web-translation-provider = 翻译服务
web-upload-cancelled = 已取消 { $name }。
web-upload-failed-status = 上传失败（{ $status }）。
web-upload-incomplete = { $name }：上传未完成。请重试。
web-uploaded-file = 已上传 { $name }。
web-uploading = 正在上传

## Text Sheet, Reader Menu, Layout, Reader, Search & Notes (#29)

text-sheet-tab-text = 文本
text-sheet-tab-format = 格式
text-sheet-font = 字体
text-sheet-font-cap = 字体
text-sheet-size-cap = 字号
text-sheet-weight-cap = 字重
text-sheet-line-spacing-cap = 行距
text-sheet-contrast-cap = 对比度
text-sheet-word-spacing-cap = 字距
text-sheet-word-spacing = 字距
text-sheet-alignment-cap = 对齐
text-sheet-paragraphs-cap = 段落
# Under Paragraphs: the gap between paragraphs with Spaced or Both.
text-sheet-paragraph-spacing = 间距
text-sheet-paragraph-spacing-cap = 段落间距
text-sheet-hyphenation = 断字
text-sheet-book-styles = 图书样式
text-sheet-book-margins = 图书页边距
text-sheet-align-book = 图书
text-sheet-align-left = 左对齐
text-sheet-align-justify = 两端对齐
text-sheet-para-book = 图书
text-sheet-para-indent = 缩进
text-sheet-para-spaced = 间隔
text-sheet-para-both = 两者
text-sheet-pt = { $value } pt
font-publisher = 出版社字体
font-inter-default = Inter（默认）
font-loading = 正在加载字体…
font-more = 更多字体…
font-more-faces = { $faces } · 下载 { $size }
font-more-size = 下载 { $size }
reader-menu-contents = 目录
reader-menu-notes = 笔记
reader-menu-view = 视图
reader-menu-layout = 排版
layout-title = 页面排版
layout-bar-top = 顶栏
layout-bar-bottom = 底栏
layout-margin-side = 侧边
layout-margin-top = 顶部
layout-margin-bottom = 底部
layout-progress-off = 关
layout-progress-top = 顶部
layout-progress-bottom = 底部
layout-margin-mm = { $value } mm
layout-picker-nothing = 无
layout-bars-cap = 栏
layout-progress-line-cap = 进度线
layout-chapter-marks = 章节标记
layout-margins-cap = 页边距
layout-margins-mm-cap = 页边距（毫米）
layout-reset = 重置
layout-tap-slot-hint = 点击位置可更改其显示内容
reader-opening-book = 正在打开图书
reader-laying-out = 正在排版…
reader-book-fallback = 图书
reader-save-place-error = 无法保存你的位置
reader-save-text-error = 无法保存文本设置
reader-open-picture-error = 无法打开此图片
reader-no-panels-found = 此页未找到分格
reader-select-text-error = 无法选择文本
reader-highlight-style-error = 无法记住高亮样式
reader-save-dict-set-error = 无法保存本书的词典集
reader-save-wiki-lang-error = 无法保存本书的维基百科语言
reader-save-translate-lang-error = 无法保存翻译语言
reader-save-translate-service-error = 无法保存翻译服务
reader-save-card-size-error = 无法保存卡片大小
reader-back-previous = 回到之前位置
reader-back-page = 回到第 { $page } 页
end-read-in = 阅读用时 { $time }
end-read-in-days =
    阅读用时 { $time }，共 { $days } { $days ->
        [one] 天
       *[other] 天
    }
end-undo = 撤销
end-home = 主页
end-next-book = 下一本：{ $title }
end-finished = 已读完
offer-lost = 找不到你的 KOReader 位置。已从开头打开。
offer-another-device = 另一台设备
offer-card-title = { $device }：第 { $page } 页 · { $percent }%
offer-ahead = 比此页靠后
offer-behind = 比此页靠前
offer-ahead-at = { $age } · 比此页靠后
offer-behind-at = { $age } · 比此页靠前
offer-go-there = 前往那里
offer-stay-here = 留在这里
sync-pill-go-there = { $device }：第 { $page } 页 · 前往
image-fit = 适配
bookmark-remove-title = 移除书签及其笔记？
bookmark-remove-several-message = 此页有多个书签，其中一个带有笔记。移除它们会同时删除该笔记。
bookmark-remove-one-message = 此书签带有笔记。移除书签会同时删除该笔记。
bookmark-remove-action = 移除
search-title = 在书中搜索
search-placeholder = 单词或短语
search-submit = 搜索
search-return = 返回
search-return-page = 返回第 { $page } 页
search-result-page = { $chapter } · 第 { $page } 页
search-results = 结果
search-show-bar = 显示搜索栏
search-counter = { $current } / { $total }
search-prompt = 输入单词或短语
search-error = 无法搜索本书：{ $error }
search-searching = 正在搜索… { $percent }%
search-searching-matches =
    { $count ->
        [one] 目前 { $count } 处匹配
       *[other] 目前 { $count } 处匹配
    } · { $percent }%
search-no-matches = 没有匹配“{ $query }”的结果
search-matches =
    { $count ->
        [one] { $count } 处匹配
       *[other] { $count } 处匹配
    }
search-first-matches =
    { $count ->
        [one] 前 { $count } 处匹配
       *[other] 前 { $count } 处匹配
    }
notes-title = 笔记
notes-note-title = 笔记
notes-bookmark-label = 书签
notes-not-ready = 高亮尚未准备好保存。请稍后重试。
notes-highlight-missing = 此高亮已不在这里。
notes-filter-all = 全部
notes-filter-highlights = 高亮
notes-filter-bookmarks = 书签
notes-import-button = 从 KOReader 导入
notes-export = 导出
notes-exporting = 正在导出…
notes-exported-to = 已导出到 { $path }
notes-export-error = 无法导出：{ $error }
notes-jump-passage = 跳到选段
notes-jump-page = 跳到页面
notes-remove = 移除
notes-add-note = 添加笔记
notes-edit-note = 编辑笔记
notes-delete-note = 删除笔记
notes-adjust = 调整
notes-retry-saving = 重试保存
notes-koreader-path-placeholder = KOReader 元数据路径
notes-write-placeholder = 写一条笔记
notes-locating = 正在定位…
notes-unresolved = 未解析
notes-row-note = 笔记：{ $note }
notes-blank-page = 无文本页面
notes-page-short = 第 { $page } 页
notes-page-with-book = 第 { $screen } 页（图书第 { $book } 页）
notes-no-color-highlights = 没有{ $color }高亮
notes-empty-highlights = 还没有高亮
notes-empty-bookmarks = 还没有书签
notes-empty-all = 还没有高亮或书签
notes-loading = 正在加载笔记…
notes-load-error = 无法加载高亮：{ $error }
notes-saved = 已保存
notes-saved-after-retry = 重试后已保存
notes-save-error = 无法保存高亮和笔记：{ $error }
notes-bookmark-error = 无法为页面添加书签：{ $error }
notes-limit-note = 一条笔记最多可容纳 { $limit } 个字符。
notes-import-validating = 正在读取并校验…
notes-import-error =
    无法预览此导入：{ $error }

    请重新预览以继续。
notes-import-path-changed = 路径已更改。请预览新文件以查看其内容。
notes-import-choose-file = 选择 metadata.epub.lua 文件并预览导入。
notes-import-confirm = 确认导入
notes-import-preview = 预览导入
notes-import-text-changed = 文本排版已更改。请重新预览导入。
notes-import-highlights-changed = 高亮已更改。请重新预览导入。
notes-import-summary =
    新增：{ $highlights ->
        [one] { $highlights } 条高亮
       *[other] { $highlights } 条高亮
    }，{ $bookmarks ->
        [one] { $bookmarks } 个书签
       *[other] { $bookmarks } 个书签
    } · { $duplicates } 条已导入 · { $unresolved } 条未解析 · { $unsupported } 条不支持
notes-import-unresolved-highlights = 未解析的高亮将导入但不带页码。
notes-import-unresolved-bookmarks = 未解析的书签将不导入。
notes-import-one-way = 单向导入。KOReader 文件保持不变。
extend-previous = 上一个
extend-next = 下一个
extend-done = 完成
extend-save = 保存
extend-cancel = 取消

## Home, Books, Library & Book Details (#31)

common-delete = 删除
book-author-unknown = 未知作者
book-details-author = 作者：{ $author }
book-details-file = 文件：{ $path }
book-details-format = 格式：{ $format }
book-details-language = 语言：{ $language }
book-details-metadata-error = 元数据错误：{ $error }
book-details-series = 系列：{ $series }
book-details-status = 状态：{ $status }
book-details-status-pinned = 状态：{ $status }（已固定到主页）
book-details-status-removed = 状态：{ $status }（已从主页移除）
book-details-title = 详情
book-stats-days-read = 阅读天数：{ $days }
book-stats-first-read = 首次阅读：{ $date }
book-stats-heading = 阅读统计
book-stats-pace = 阅读速度：{ $pace } 词/分
book-stats-pages-read = 阅读页数：{ $pages }
book-stats-time-read = 阅读时长：{ $duration }
book-status-did-not-finish = 未读完
book-status-finished = 已读完
book-status-new = 新
book-status-rereading = 重读 { $percent }%
home-card-library = 书库
home-card-stats = 阅读统计
home-card-stats-short = 统计
home-choose-folders = 选择文件夹
home-continue-reading = 继续阅读
home-crash-details = 详情
home-crash-help = 请通过 Wi-Fi 传输 → 文件 → 报告（或 USB）复制它并附加到缺陷报告。需要完整设备信息，请使用 设置 → 帮助 → 创建问题报告。
home-crash-notice = Verso 意外关闭。已保存一份报告。
home-crash-saved-to = 问题报告已保存到：
home-crash-title = Verso 意外关闭
home-finding-books = 正在查找图书
home-finding-books-ellipsis = 正在查找图书…
home-folder-missing = Verso 找不到你的书库文件夹。它可能已被重命名、移动或删除。
home-no-books = 还没有图书。Verso 支持 EPUB、PDF、FB2、漫画、Markdown 和文本文件。
home-open-library-prompt = 从书库打开一本书开始阅读
home-recent-heading = 最近图书
home-send-books = 通过 Wi-Fi 发送图书
home-start-reading = 开始阅读
home-stats-goal-met = 目标已达成 · 今日 { $amount }
home-stats-goal-met-short = 今日目标已达成
home-stats-goal-min = 今日 { $done } / { $goal }
home-stats-goal-min-short = { $done }/{ $goal }
home-stats-goal-pages-short =
    { $count ->
        [one] { $done }/{ $goal } 页
       *[other] { $done }/{ $goal } 页
    }
home-stats-goal-pages-today =
    { $count ->
        [one] 今日 { $done } / { $goal } 页
       *[other] 今日 { $done } / { $goal } 页
    }
home-stats-none-week = 本周无记录
home-stats-none-yet = 尚无阅读
home-stats-pages-week = 本周 { $amount }
home-stats-today = 今日 { $duration }
home-stats-week = 本周 { $duration }
home-title = 主页
home-update-action = 更新
home-update-available = Verso { $version } 已发布
home-update-from-file = 来自文件的 Verso { $version }
library-action-delete = 删除
library-action-delete-dots = 删除…
library-action-details = 详情
library-action-folder-details = 详情
library-action-mark-all-finished = 全部标记为已读完
library-action-mark-all-unfinished = 全部标记为未读完
library-action-mark-dnf = 标记为未读完
library-action-mark-finished = 标记为已读完
library-action-mark-unfinished = 标记为未读完
library-action-move = 移动
library-action-new-folder = 新建文件夹…
library-action-open = 打开
library-action-paste = 粘贴
library-action-pin = 固定到主页
library-action-remove-home = 从主页移除
library-action-rename = 重命名…
library-action-search-folder = 在此文件夹中搜索
library-action-search-group = 在此分组中搜索
library-action-select = 选择
library-action-select-all = 全选
library-action-synopsis = 简介
library-action-unpin = 取消固定到主页
library-add-books-hint = 添加图书后点击刷新。
library-clash-apply-all = 应用到其余
library-clash-book = “{ $name }”或其 KOReader 数据已存在于此。
library-clash-file = “{ $name }”已存在于此。
library-clash-folder = 名为“{ $name }”的文件夹已存在于此。
library-clash-keep-both = 两者都保留
library-clash-skip = 跳过
library-clash-title = 名称已被占用
library-count-items =
    { $count ->
        [one] 1 项
       *[other] { $count } 项
    }
library-count-other-files =
    { $count ->
        [one] 1 个其他文件
       *[other] { $count } 个其他文件
    }
library-count-results =
    { $count ->
        [one] 1 条结果
       *[other] { $count } 条结果
    }
library-counting-folder = 正在统计文件夹内容…
library-counting-selection = 正在统计所选项…
library-create-button = 创建
library-delete-book-body = “{ $title }”及其阅读进度将从此设备移除。
library-delete-book-error = 无法删除图书：{ $error }
library-delete-book-title = 删除图书？
library-delete-books-with-progress =
    { $count ->
        [one] 1 本图书及其阅读进度
       *[other] { $count } 本图书及其阅读进度
    }
library-delete-folder-body = “{ $name }”及其中的所有内容将从此设备移除：{ $items }。
library-delete-folder-empty =
    { $count ->
        [0] 空文件夹“{ $name }”将从此设备移除。
        [1] “{ $name }”及其中的 1 个空文件夹将从此设备移除。
       *[other] “{ $name }”及其中的 { $count } 个空文件夹将从此设备移除。
    }
library-delete-folder-partial = { $error }。在停止前已移除 { $books }。
library-delete-folder-title = 删除文件夹？
library-delete-selection-body = { $items }将从此设备移除。
library-delete-selection-title = 删除所选项？
library-delete-selection-with-folders = 所选项及其文件夹中的所有内容将从此设备移除：{ $items }。
library-deleted-book-keep-sidecar = 已删除“{ $name }”，但无法移除其 KOReader 数据
library-deleted-items = 已删除 { $items }
library-deleted-items-sidecars = 已删除 { $items }（保留了 { $books } 的 KOReader 数据）
library-deleted-name = 已删除“{ $name }”
library-deleted-partial-header = 已删除 { $total } 项中的 { $deleted } 项：
library-deleted-sidecars-stayed = 已删除，但其 KOReader 数据仍保留：
library-deleting = 正在删除…
library-deleting-items = 正在删除 { $items }…
library-deletion-incomplete-title = 删除不完整
library-empty = 空
library-empty-books = 还没有图书
library-empty-folder = 此文件夹为空
library-empty-genres = 没有分类。分类来自图书自身的标签：EPUB 主题、calibre 标签、Markdown 标签。
library-empty-group = 此分组为空
library-empty-series = 没有系列。系列来自 EPUB、FB2 和 calibre 元数据。
library-finding-books = 正在查找图书
library-finding-books-ellipsis = 正在查找图书…
library-folder-books-including-subfolders = { $books }，含子文件夹
library-folder-created = 已创建文件夹
library-folder-details-title = 文件夹详情
library-folder-name-placeholder = 文件夹名称
library-folder-path = 文件夹路径
library-folder-renamed = 已重命名文件夹
library-go-to-page = 转到页面
library-loading-states = 正在加载阅读状态…
library-mark-confirm-finished = 标记为已读完
library-mark-confirm-unfinished = 标记为未读完
library-mark-folder-finished-body =
    { $count ->
        [one] 将“{ $name }”及其子文件夹中的 1 本图书标记为已读完？阅读位置保留。
       *[other] 将“{ $name }”及其子文件夹中的 { $count } 本图书标记为已读完？阅读位置保留。
    }
library-mark-folder-finished-title = 标记文件夹为已读完？
library-mark-folder-finished-unknown-body = 将“{ $name }”及其子文件夹中的图书标记为已读完？阅读位置保留。
library-mark-folder-unfinished-body =
    { $count ->
        [one] 将“{ $name }”及其子文件夹中的 1 本图书标记为未读完？它们将回到你停止阅读的位置。
       *[other] 将“{ $name }”及其子文件夹中的 { $count } 本图书标记为未读完？它们将回到你停止阅读的位置。
    }
library-mark-folder-unfinished-title = 标记文件夹为未读完？
library-mark-folder-unfinished-unknown-body = 将“{ $name }”及其子文件夹中的图书标记为未读完？它们将回到你停止阅读的位置。
library-mark-group-finished-body =
    { $count ->
        [one] 将“{ $name }”中的 1 本图书标记为已读完？阅读位置保留。
       *[other] 将“{ $name }”中的 { $count } 本图书标记为已读完？阅读位置保留。
    }
library-mark-group-finished-title = 全部标记为已读完？
library-mark-group-finished-unknown-body = 将“{ $name }”中的图书标记为已读完？阅读位置保留。
library-mark-group-unfinished-body =
    { $count ->
        [one] 将“{ $name }”中的 1 本图书标记为未读完？它们将回到你停止阅读的位置。
       *[other] 将“{ $name }”中的 { $count } 本图书标记为未读完？它们将回到你停止阅读的位置。
    }
library-mark-group-unfinished-title = 全部标记为未读完？
library-mark-group-unfinished-unknown-body = 将“{ $name }”中的图书标记为未读完？它们将回到你停止阅读的位置。
library-marked-dnf = 已标记为未读完
library-marked-finished = 已标记为已读完
library-marked-group-finished = 已将“{ $name }”中的 { $books } 标记为已读完
library-marked-group-partial = 无法保存图书状态：{ $error }。已标记 { $books }。
library-marked-group-unfinished = 已将“{ $name }”中的 { $books } 标记为未读完
library-marked-unfinished = 已标记为未读完
library-marking-progress = 正在标记“{ $name }”…
library-missing-folders-line1 =
    { $count ->
        [1] Verso 找不到书库文件夹 { $paths }。它可能已被重命名、移动或删除。
       *[other] Verso 找不到书库文件夹 { $paths }。它们可能已被重命名、移动或删除。
    }
library-missing-folders-line2 =
    { $count ->
        [1] 请重新选择文件夹，或在其恢复后点击刷新。
       *[other] 请重新选择文件夹，或在其恢复后点击刷新。
    }
library-move-cancelled =
    { $skipped ->
        [0] 已移动 { $total } 项中的 { $moved } 项 · 其余留在原位
       *[other] 已移动 { $total } 项中的 { $moved } 项 · 跳过 { $skipped } 项 · 其余留在原位
    }
library-move-failed-header =
    { $skipped ->
        [0] 停止前已移动 { $total } 项中的 { $moved } 项。
       *[other] 停止前已移动 { $total } 项中的 { $moved } 项（跳过 { $skipped } 项）。
    }
library-move-incomplete-title = 移动不完整
library-move-partial-toast = 停止前已移动 { $total } 项中的 { $moved } 项
library-moved-items =
    { $skipped ->
        [0] 已移动 { $items }
       *[other] 已移动 { $items } · 跳过 { $skipped } 项
    }
library-new-folder-title = 新建文件夹
library-no-books-found-in = 在 { $paths } 中未找到图书。
library-no-books-short = 没有图书
library-open-book-removed = 图书已移除
library-open-state-unreadable = 无法读取此图书保存的位置。请稍后重试。
library-page-of = 第 { $page } / { $pages } 页
library-paste-choose-dest = 选择目标文件夹
library-paste-choose-other = 选择其他文件夹
library-paste-inside-moving = 无法粘贴到正在移动的文件夹中
library-paste-or-cancel-first = 请先粘贴或取消
library-pin-limit = 最多可固定 { $max } 本图书。请先取消固定一本。
library-pinned = 已固定到主页
library-removed-from-home = 已从主页移除
library-rename-button = 重命名
library-rename-folder-title = 重命名文件夹
library-row-dnf = 未读完
library-save-choices-error = 无法保存排序与视图：{ $error }
library-save-nav-error = 无法保存书库导航：{ $error }
library-save-status-error = 无法保存图书状态：{ $error }
library-scanning = 正在扫描…
library-scope-author = 此作者
library-scope-folder = 此文件夹
library-scope-genre = 此分类
library-scope-group = 此分组
library-scope-series = 此系列
library-search-empty-scope = 此范围内没有图书。
library-search-no-match = 没有匹配的图书。请尝试其他书名、作者或文件名。
library-search-placeholder = 书名、作者、系列或分类
library-search-title = 搜索
library-selection-changed = 所选项已更改；请重新选择
library-selection-count =
    { $count ->
        [one] 已选 1 项
       *[other] 已选 { $count } 项
    }
library-selection-moving = 正在移动 { $items }
library-selection-word = 已选
library-starts-with = 以 { $start } 开头
library-synopsis-empty = 此书没有简介
library-synopsis-empty-sheet = 此书没有简介。
library-synopsis-error = 无法读取简介：{ $error }
library-synopsis-title = 简介
library-title = 书库
library-unpinned = 已取消固定到主页
library-updated = 书库已更新
library-view-label = 视图
library-view-list = 列表
library-view-tiles = 平铺
