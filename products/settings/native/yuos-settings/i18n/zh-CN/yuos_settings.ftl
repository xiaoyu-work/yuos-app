app = 设置
dbus-connection-error = 无法连接到 DBus
ok = 确定
unknown = 未知
number = { $number }

## Freedesktop desktop entries

xdg-entry-about = 关于
xdg-entry-about-comment = 设备名称、硬件信息、操作系统默认设置
xdg-entry-a11y = 无障碍
xdg-entry-a11y-comment = 屏幕阅读器、放大镜、高对比度以及色彩滤镜
xdg-entry-appearance = 外观
xdg-entry-appearance-comment = 主题色和个性化
xdg-entry-applications = 应用程序
xdg-entry-applications-comment = 默认应用程序、自动启动应用程序和 X11 应用程序兼容性设置
xdg-entry-bluetooth-comment = 管理蓝牙设备
xdg-entry-date-time = 日期与时间
xdg-entry-date-time-comment = 时区、自动时钟设置和时间格式
xdg-entry-default-apps = 默认应用程序
xdg-entry-default-apps-comment = 默认网络浏览器、邮件客户端、文件管理器和其他应用程序
xdg-entry-desktop = 桌面
xdg-entry-displays = 显示器
xdg-entry-displays-comment = 管理显示器设置
xdg-entry-dock = 程序坞
xdg-entry-dock-comment = 可选的应用程序和小部件的工具栏
xdg-entry-input = 输入设备
xdg-entry-input-comment = 键盘与光标设置
xdg-entry-keyboard = 键盘
xdg-entry-keyboard-comment = 输入源、切换、特殊字符输入、快捷键
xdg-entry-mouse = 鼠标
xdg-entry-mouse-comment = 鼠标速度、加速度和自然滚动
xdg-entry-network = 网络与无线
xdg-entry-network-comment = 管理网络连接
xdg-entry-notifications = 通知
xdg-entry-notifications-comment = 勿扰模式、锁屏通知和每个应用程序的设置
xdg-entry-panel = 面板
xdg-entry-panel-comment = 主系统栏，用于菜单和小部件
xdg-entry-power = 电源与电池
xdg-entry-power-comment = 电源模式和节能选项
xdg-entry-region-language = 区域与语言
xdg-entry-region-language-comment = 根据您的区域格式化日期、时间和数字
xdg-entry-sound = 声音
xdg-entry-sound-comment = 设备、警报和应用程序的音频设置
xdg-entry-installed-apps = 已安装的应用
    .description = 查看并卸载这台电脑上的所有应用
installed-apps-loading = 正在加载应用…
installed-apps-uninstall = 卸载
installed-apps-uninstalling = 正在卸载…
installed-apps-confirm = 卸载“{ $name }”？
installed-apps-confirm-body = “{ $name }”及其文件将从这台电脑上移除。
installed-apps-also = 同时会移除：{ $names }
installed-apps-failed = 无法卸载“{ $name }”：{ $reason }

startup-apps = 自动启动应用程序
xdg-entry-startup-apps-comment = 配置登录时运行的应用程序
xdg-entry-system = 系统与账户
xdg-entry-system-comment = 系统信息、账户和固件更新
xdg-entry-time-language = 时间与语言
xdg-entry-touchpad = 触摸板
xdg-entry-touchpad-comment = 触摸板速度、点击选项和手势
xdg-entry-users = 用户
xdg-entry-users-comment = 身份验证和用户账户
xdg-entry-vpn-comment = VPN 连接和配置文件
xdg-entry-wallpaper = 壁纸
xdg-entry-wallpaper-comment = 壁纸图片、颜色和幻灯片选项
xdg-entry-window-management = 窗口管理
xdg-entry-window-management-comment = Super 键操作、窗口控制选项和额外的窗口平铺选项
xdg-entry-wired = 有线连接
xdg-entry-wired-comment = 有线连接和配置文件
xdg-entry-wireless-comment = Wi-Fi 连接和配置文件
xdg-entry-workspaces = 工作区
xdg-entry-workspaces-comment = 工作区方向、总览和多显示屏行为
xdg-entry-x11-applications = X11 应用程序兼容性
xdg-entry-x11-applications-comment = X11 窗口系统应用程序缩放、主要显示器和全局快捷键

## Network & Wireless

add-network = 添加网络
    .profile = 添加配置
add-vpn = 添加 VPN
airplane-on = 飞行模式已开启。
cable-unplugged = 网线已拔出
connect = 连接
connected = 已连接
connecting = 正在连接…
disconnect = 断开连接
forget = 忘记
known-networks = 已知网络
network-and-wireless = 网络与无线
network-provider-unavailable = NetworkManager 不可用：{ $detail }
no-networks = 未找到任何网络。
no-vpn = 没有可用的 VPN 连接。
password = 密码
password-confirm = 确认密码
remove = 移除
settings = 设置
ai-search-no-results = 没有匹配 “{ $query }” 的设置页面。
ai-search-ask-yu = 让 Yu OS 帮你找设置
ai-search-ask-yu-hint = 点击打开 Yu AI 浮层，让它替你检索。
username = 用户名
visible-networks = 可见网络
identity = 标识
auth-dialog = 需要认证
    .vpn-description = 请输入 VPN 服务要求的用户名和密码。
    .wifi-description = 输入密码或加密密钥。您也可以通过路由器上的“WPS”按钮来连接。
    .wifi-failed = 密码错误或连接失败，请重试。
forget-dialog = 忘记此 Wi-Fi 网络？
    .description = 未来使用此 Wi-Fi 网络时需要重新输入密码。
network-device-state =
    .activated = 已连接
    .config = 正在连接
    .deactivating = 正在断开连接
    .disconnected = 已断开连接
    .failed = 连接失败
    .ip-check = 正在检查连接
    .ip-config = 正在请求 IP 和路由信息
    .need-auth = 需要认证
    .prepare = 正在准备连接
    .secondaries = 等待次要连接
    .unavailable = 不可用
    .unknown = 未知状态
    .unmanaged = 未管理
    .unplugged = 网线已拔出
remove-connection-dialog = 确定移除连接配置文件？
    .vpn-description = 未来使用此网络时需要重新输入密码。
    .wired-description = 未来使用此网络时需要重新创建配置文件。
vpn = VPN
    .connections = VPN 连接
    .error = 添加 VPN 配置失败
    .remove = 移除连接配置文件
    .select-file = 选择 VPN 配置文件
vpn-error = VPN 错误
    .config = 添加 VPN 配置失败
    .connect = 连接 VPN 失败
    .connection-editor = 连接编辑器失败
    .connection-settings = 获取活跃连接设置失败
    .updating-state = 更新网络管理器状态失败
    .wireguard-config-path = WireGuard 配置文件路径无效
    .wireguard-config-path-desc = 所选文件必须在本地文件系统上。
    .wireguard-device = 创建 WireGuard 设备失败
    .with-password =
        使用 nmcli 设置 VPN { $field ->
           *[username] 用户名
            [password] 密码
            [password-flags] 密码标志
        }失败
wired = 有线网络
    .adapter = 有线网络适配器 { $id }
    .connections = 有线连接
    .devices = 有线设备
    .remove = 移除连接配置文件
wifi = Wi-Fi
    .adapter = Wi-Fi 适配器 { $id }
    .forget = 忘记此网络
wireguard-dialog = 添加 WireGuard 设备
    .description = 为 WireGuard 配置选择设备名称。

## Networking: Online Accounts

online-accounts = 在线账户
    .desc = 添加账户、IMAP与SMTP设置、企业登录

# Bluetooth

activate = 激活
confirm = 确认
enable = 启用
bluetooth = 蓝牙
    .status = 当蓝牙设置打开时，此系统显示为 { $aliases }。
    .connected = 已连接
    .connecting = 正在连接
    .disconnecting = 正在断开连接
    .connect = 连接
    .disconnect = 断开连接
    .forget = 忘记
    .dbus-error = 与 DBus 交互时发生错误：{ $why }
    .disabled = 蓝牙服务已禁用
    .inactive = 蓝牙服务未激活
    .unknown = 无法激活蓝牙服务。是否已安装 Bluez？
bluetooth-paired = 已连接过的设备
    .connect = 连接
    .battery = 电量 { $percentage }%
bluetooth-confirm-pin = 确认蓝牙 PIN 码
    .description = 请确认以下 PIN 码与 { $device } 上显示的是否匹配
bluetooth-available = 附近设备
bluetooth-adapters = 蓝牙适配器

## Accessibility

accessibility = 无障碍
    .vision = 视觉
    .on = 开启
    .off = 关闭
    .unavailable = 不可用
    .screen-reader = 屏幕阅读器
    .high-contrast = 高对比度模式
    .invert-colors = 颜色反转
    .color-filters = 色彩滤镜
hearing = 听觉
    .mono = 播放立体声音频为单声道
default = 默认
magnifier = 放大镜
    .controls =
        或使用这些快捷键：{ $zoom_in ->
            [zero] { "" }
           *[other]
                { "" }
                按 { $zoom_in } 放大，
        }{ $zoom_out ->
            [zero] { "" }
           *[other]
                { "" }
                按 { $zoom_out } 缩小，
        }
        按 Super 并滚动鼠标
    .scroll_controls = 按 Super 并使用鼠标或触摸板滚动来启用缩放
    .show_overlay = 显示放大镜叠加层
    .increment = 缩放增量
    .signin = 登录时启动放大镜
    .applet = 在面板上的小部件中切换放大镜开关
    .movement = 放大视图移动
    .continuous = 跟随指针连续移动
    .onedge = 当指针到达边缘时
    .centered = 保持指针居中
color-filter = 色彩滤镜类型
    .unknown = 未知滤镜已激活
    .greyscale = 灰度
    .deuteranopia = 绿色/红色（绿色弱视，绿色盲）
    .protanopia = 红色/绿色（红色弱视，红色盲）
    .tritanopia = 蓝色/黄色（蓝色弱视，蓝色盲）

## Desktop

desktop = 桌面

## Desktop: Wallpaper

wallpaper = 壁纸
    .change = 图片更换间隙
    .fit = 壁纸适应方式
    .folder-dialog = 选择壁纸文件夹
    .image-dialog = 选择壁纸图片
    .plural = 壁纸
    .same = 所有显示器使用相同壁纸
    .slide = 幻灯片
video-wallpaper = 视频壁纸
    .sound = 视频壁纸声音
    .trim = 剪辑
    .trim-title = 剪辑视频壁纸
    .apply = 设为壁纸
add-color = 添加颜色
add-image = 添加图片
all-displays = 所有显示器
colors = 颜色
dialog-add = 添加
fill = 填充
fit-to-screen = 适应屏幕
open-new-folder = 打开新文件夹
recent-folders = 最近文件夹
x-minutes =
    { $number } { $number ->
        [one] 分钟
       *[other] 分钟
    }
x-hours =
    { $number ->
        [one] 小时
       *[other] { $number } 小时
    }
never = 从不

## Desktop: Appearance

appearance = 外观
accent-color = 主题色
app-background = 窗口背景
auto = 自动
close = 关闭
color-picker = 取色器
copied-to-clipboard = 已复制到剪切板
copy-to-clipboard = 复制到剪切板
dark = 暗色模式
export = 导出
hex = 十六进制
import = 导入
light = 亮色模式
mode-and-colors = 模式和颜色
recent-colors = 最近使用的颜色
reset-to-default = 重置为默认值
rgb = RGB
window-hint-accent = 活动窗口提示颜色
window-hint-accent-toggle = 使用主题色作为活动窗口提示色
auto-switch = 自动在亮色与暗色模式之间切换
    .sunrise = 日出时切换到亮色模式
    .sunset = 日落时切换到暗色模式
    .next-sunrise = 下次日出时切换到亮色模式
    .next-sunset = 下次日落时切换到暗色模式
container-background = 容器背景
    .desc-detail = 容器背景色用于导航侧栏、侧边抽屉、对话框等小部件。默认情况下，容器背景色会自动从窗口背景派生。
    .reset = 重置为自动
    .desc = 用于导航侧栏、侧边抽屉、对话框等小部件
control-tint = 控件色调
    .desc = 用于标准按钮、搜索输入框、文本输入框等组件的背景
frosted = 系统界面磨砂玻璃效果
    .desc = 对面板、程序坞、小部件、启动器和应用程序库应用背景模糊效果
enable-export = 将此主题应用到 GNOME 应用程序
    .desc = 并非所有工具包都支持自动切换。非 Yu OS 应用程序可能需要在主题更改后重新启动。
icon-theme = 图标主题
    .desc = 为应用程序应用另一套图标集
text-tint = 界面文字色调
    .desc = 用于派生在各种界面背景上都具有足够对比度的文字颜色
settings-corners = 圆角
style = 样式
    .round = 圆角
    .slightly-round = 微圆角
    .square = 方角
interface-density = 界面密度
    .comfortable = 适中
    .compact = 紧凑
    .spacious = 宽裕
window-management-appearance = 窗口管理
    .active-hint = 活动窗口提示大小
    .gaps = 平铺窗口周围的间隙

### Experimental

experimental-settings = 实验性设置
icons-and-toolkit = 图标和工具包主题
interface-font = 系统字体
monospace-font = 等宽字体

## Desktop: Notifications

notifications = 通知

## Desktop: Panel

panel = 面板
add = 添加
add-applet = 添加小部件
all = 全部
applets = 小部件
center-segment = 中间区段
end-segment = 结束区段
large = 大
no-applets-found = 未找到小部件…
panel-bottom = 底部
panel-left = 左侧
panel-right = 右侧
panel-top = 顶部
search-applets = 搜索小部件…
small = 小
start-segment = 开始区段
panel-appearance = 外观
    .match = 匹配桌面
    .light = 亮色
    .dark = 暗色
panel-behavior-and-position = 行为和位置
    .layout = 面板形态
    .autohide = 自动隐藏面板
    .dock-autohide = 自动隐藏程序坞
    .position = 屏幕位置
    .alignment = 对齐方式
    .all-displays = 在所有显示器上显示面板
    .display = 在显示器上显示
panel-layout = 面板形态
    .floating-dock = 悬浮程序坞
    .full-width = 固定全长栏
panel-alignment = 对齐方式
    .left = 居左
    .center = 居中
panel-icon-size = 图标大小
    .medium = 标准
panel-style = 大小和外观
    .anchor-gap = 面板与屏幕边缘的间距
    .dock-anchor-gap = 程序坞与屏幕边缘的间距
    .extend = 延伸面板至屏幕边缘
    .dock-extend = 延伸程序坞至屏幕边缘
    .appearance = 外观
    .size = 大小
    .height = 面板高度
    .edge-gap = 边缘间距
    .icon-size = 图标大小
    .liquid-glass = 液态玻璃折射效果
    .magnify = 图标悬停放大动效
    .genie = 神灯最小化动画
    .live-island = 灵动岛状态胶囊
    .background-opacity = 背景不透明度
panel-dock-widgets = 程序坞实时组件
    .enable = 在程序坞中显示实时组件
    .weather = 实时天气
    .cpu = CPU 与内存曲线
    .network = 网络速率曲线
    .progress = 点阵时间进度
    .now-playing = 正在播放控制卡
    .pomodoro = 专注计时器
    .quick-actions = 快捷动作
panel-items = 面板项目
    .agent = Yu Agent 按钮
    .media = 正在播放
    .badges = 通知角标
    .seconds = 在时钟中显示秒数
    .date = 在时钟中显示日期
    .battery-percent = 显示电池百分比
panel-applets = 配置
    .dock-desc = 配置程序坞部件
    .desc = 配置面板小部件
panel-missing = 缺少面板配置
    .desc = 由于使用自定义配置或配置文件已损坏，面板配置文件丢失。
    .fix = 重置为默认值

## Desktop: Dock

dock = 程序坞

## Desktop: Window management

window-management = 窗口管理
super-key = Super 键动作
    .launcher = 打开启动器
    .workspaces = 打开工作区
    .applications = 打开应用程序
    .disable = 禁用
edge-gravity = 悬浮窗口吸附到附近边缘
window-controls = 窗口控制
    .maximize = 显示最大化按钮
    .minimize = 显示最小化按钮
    .active-window-hint = 显示活动窗口提示
focus-navigation = 焦点导航
    .focus-follows-cursor = 焦点跟随光标
    .focus-follows-cursor-delay = 焦点跟随光标延迟（毫秒）
    .cursor-follows-focus = 光标跟随焦点

## Desktop: Workspaces

workspaces = 工作区
workspaces-behavior = 工作区行为
    .dynamic = 动态工作区
    .dynamic-desc = 自动移除空的工作区
    .fixed = 固定数量工作区
    .fixed-desc = 在总览视图中添加或移除工作区。
workspaces-multi-behavior = 多显示器行为
    .span = 工作区跨显示器
    .separate = 显示器有独立工作区
workspaces-overview-thumbnails = 工作区总览缩略
    .show-number = 显示工作区编号
    .show-name = 显示工作区名称
workspaces-orientation = 工作区方向
    .vertical = 垂直
    .horizontal = 水平
hot-corner = 热角
    .top-left-corner = 启用左上角热角以打开工作区

## Display

-requires-restart = 需要重启
color = 颜色
    .depth = 色深
    .profile = 颜色配置文件
    .sidebar = 颜色配置文件
    .temperature = 色温
display = 显示
    .arrangement = 显示器排列
    .arrangement-desc = 拖动显示器来重新排列
    .enable = 启用显示器
    .external = { $size } { $output } 的外部显示器
    .laptop = { $size } 的笔记本显示器
    .options = 显示选项
    .refresh-rate = 刷新率
    .resolution = 分辨率
    .scale = 缩放
    .additional-scale-options = 其他缩放选项
mirroring = 镜像
    .id = 镜像 { $id }
    .dont = 不镜像
    .mirror = 镜像到 { $display }
    .project =
        投影到 { $display ->
            [all] 所有显示器
           *[other] { $display }
        }
    .project-count =
        正在投影到 { $count } 个其他{ $count ->
            [1] 显示器
           *[other] 显示器
        }
night-light = 夜间模式
    .auto = 自动（日落到日出）
    .desc = 通过更暖的颜色减少蓝光
orientation = 方向
    .standard = 标准
    .rotate-90 = 旋转 90 度
    .rotate-180 = 旋转 180 度
    .rotate-270 = 旋转 270 度
vrr = 可变刷新率
    .enabled = 已启用
    .force = 始终启用
    .auto = 自动
    .disabled = 已禁用
scheduling = 日程
    .manual = 手动日程
dialog = 对话框
    .title = 保留这些显示设置？
    .keep-changes = 保留更改
    .change-prompt = 显示设置将在 { $time } 秒后自动还原。
    .revert-settings = 还原设置

## Sound

sound = 声音
sound-output = 输出
    .volume = 输出音量
    .device = 输出设备
    .level = 输出电平
    .config = 配置
    .balance = 平衡
    .left = 左
    .right = 右
sound-input = 输入
    .volume = 输入音量
    .device = 输入设备
    .level = 输入电平
sound-alerts = 警告音
    .volume = 警告音音量
    .sound = 警告音效
sound-applications = 应用程序
    .desc = 应用程序音量和设置

## Power

power = 电源与电池
battery = 电池
    .minute =
        { $value } { $value ->
            [1] 分钟
           *[other] 分钟
        }
    .hour =
        { $value } { $value ->
            [1] 小时
           *[other] 小时
        }
    .day =
        { $value } { $value ->
            [1] 天
           *[other] 天
        }
    .less-than-minute = 不到一分钟
    .and = 和
    .remaining-time =
        { $time }后{ $action ->
            [full] 充满
           *[other] 电量耗尽
        }
connected-devices = 已连接设备
    .unknown = 未知设备
power-mode = 电源模式
    .battery = 延长电池续航
    .battery-desc = 降低功耗并保持静音运行
    .balanced = 平衡
    .balanced-desc = 静音运行和适中的功耗
    .performance = 高性能
    .performance-desc = 最高性能和功耗
    .no-backend = 未找到后端服务。请安装 system76-power 或 power-profiles-daemon。
power-saving = 节能选项
    .turn-off-screen-after = 在此时间后关闭屏幕
    .auto-suspend = 自动待机
    .auto-suspend-ac = 接通电源时自动挂起
    .auto-suspend-battery = 使用电池时自动挂起

power-action = 盖子和电源按钮控制
    .button-battery = 使用电池时，按电源按钮将
    .button-ac = 接通电源时，按电源按钮将
    .lid-battery = 使用电池时，合上盖子将
    .lid-ac = 接通电源时，合上盖子将
    .nothing = 不执行任何操作
    .suspend = 睡眠
    .hibernate = 休眠
    .poweroff = 关机
    .display = 关闭显示器

## Input

acceleration-desc = 根据速度自动调整跟踪灵敏度
disable-while-typing = 打字时禁用触摸板
input-devices = 输入设备
primary-button = 主按键
    .desc = 设置物理按键的顺序
    .left = 左
    .right = 右
scrolling = 滚动
    .two-finger = 双指滚动
    .edge = 单指边缘滚动
    .speed = 滚动速度
    .natural = 自然滚动
    .natural-desc = 滚动内容而不是视图

long-right-press = 长按右键
    .action = 操作
    .desc = 选中文字后按住右键，结果显示在鼠标旁边
    .off = 关闭
    .translate = 翻译
    .rewrite = 重写
    .language = 翻译成
    .custom = 自定义 Prompt
    .prompt = Prompt
    .prompt-placeholder = 例如：用简单的话解释这段内容
translate-language = 语言
    .zh-hans = 简体中文
    .zh-hant = 繁體中文
    .en = 英语
    .ja = 日语
    .ko = 韩语
    .fr = 法语
    .de = 德语
    .es = 西班牙语

## Input: Keyboard

slow = 慢
fast = 快
short = 短
long = 长
keyboard = 键盘
keyboard-sources = 输入源
    .desc = 可以使用 Super + 空格键组合切换输入源。可以在键盘快捷键设置中自定义。
    .move-up = 上移
    .move-down = 下移
    .settings = 设置
    .view-layout = 查看键盘布局
    .remove = 移除
    .add = 添加输入源
keyboard-special-char = 特殊字符输入
    .alternate = 备用字符键
    .compose = 组合键 (Compose Key)
    .compose-desc = 组合键允许输入种类繁多的字符。使用方法：按下组合键，然后依次输入字符序列。例如，按下组合键后依次输入 C 和 o 可输入 ©，而按下组合键后依次输入 a 和 ‘ 则可输入 á。
    .caps = 大写锁定键
keyboard-typing-assist = 打字
    .repeat-rate = 重复率
    .repeat-delay = 重复延迟
keyboard-numlock-boot = 数字锁定
    .boot-state = 启动时状态
    .last-boot = 上次启动
    .on = 开启
    .off = 关闭
    .set = 设置数字锁定启动状态
added = 已添加
type-to-search = 输入即可搜索…
show-extended-input-sources = 显示扩展输入源

## Input: Keyboard: Shortcuts

keyboard-shortcuts = 键盘快捷键
    .desc = 查看并自定义快捷键
add-another-keybinding = 添加另一个快捷键
cancel = 取消
command = 命令
custom = 自定义
debug = 调试
disabled = 已禁用
input-source-switch = 切换键盘语言输入源
migrate-workspace-prev = 将工作区移至上一个输出
migrate-workspace-next = 将工作区移至下一个输出
migrate-workspace =
    将工作区移至{ $direction ->
       *[down] 下方
        [left] 左侧
        [right] 右侧
        [up] 上方
    }输出
navigate = 导航
replace = 替换
shortcut-name = 快捷键名称
system-controls = 系统控制
terminate = 终止
toggle-stacking = 切换窗口堆叠
type-key-combination = 输入按键组合
custom-shortcuts = 自定义快捷键
    .add = 添加快捷键
    .context = 添加自定义快捷键
    .none = 暂无自定义快捷键
modified = 已修改 { $count } 项
nav-shortcuts = 导航快捷键
    .prev-output = 聚焦上一个输出
    .next-output = 聚焦下一个输出
    .last-workspace = 聚焦最后一个工作区
    .prev-workspace = 聚焦上一个工作区
    .next-workspace = 聚焦下一个工作区
    .focus =
        聚焦{ $direction ->
           *[down] 下方
            [in] 内部
            [left] 左侧
            [out] 外部
            [right] 右侧
            [up] 上方
        }窗口
    .output =
        切换到{ $direction ->
           *[down] 下方
            [left] 左侧
            [right] 右侧
            [up] 上方
        }输出
    .workspace = 切换到工作区 { $num }
manage-windows = 管理窗口
    .close = 关闭窗口
    .maximize = 最大化窗口
    .fullscreen = 窗口全屏
    .minimize = 最小化窗口
    .resize-inwards = 向内调整窗口大小
    .resize-outwards = 向外调整窗口大小
    .toggle-sticky = 切换窗口置顶
move-windows = 移动窗口
    .direction =
        将窗口向{ $direction ->
           *[down] 下
            [left] 左
            [right] 右
            [up] 上
        }移动
    .display =
        将窗口移动到{ $direction ->
           *[down] 下方
            [left] 左侧
            [right] 右侧
            [up] 上方
        }的显示器
    .workspace =
        将窗口移动到{ $direction ->
           *[below] 下方
            [left] 左侧
            [right] 右侧
            [above] 上方
        }的工作区
    .workspace-num = 将窗口移动到工作区 { $num }
    .prev-workspace = 将窗口移动到上一个工作区
    .next-workspace = 将窗口移动到下一个工作区
    .last-workspace = 将窗口移动到最后一个工作区
    .next-display = 将窗口移动到下一个显示器
    .prev-display = 将窗口移动到上一个显示器
    .send-to-prev-workspace = 将窗口移动到上一个工作区
    .send-to-next-workspace = 将窗口移动到下一个工作区
system-shortcut = 系统快捷键
    .app-library = 打开应用程序库
    .brightness-down = 降低显示器亮度
    .brightness-up = 提高显示器亮度
    .display-toggle = 切换内部显示
    .home-folder = 打开主目录
    .keyboard-brightness-down = 降低键盘背光亮度
    .keyboard-brightness-up = 提高键盘背光亮度
    .launcher = 打开启动器
    .log-out = 登出
    .lock-screen = 锁定屏幕
    .mute = 静音
    .mute-mic = 麦克风静音
    .play-pause = 播放/暂停
    .play-next = 下一曲
    .play-prev = 上一曲
    .poweroff = 关机
    .screenshot = 截图
    .suspend = 待机
    .terminal = 打开终端
    .touchpad-toggle = 切换触摸板
    .volume-lower = 降低音量
    .volume-raise = 提高音量
    .web-browser = 打开网络浏览器
    .window-switcher = 切换打开的窗口
    .window-switcher-previous = 反向切换打开的窗口
    .workspace-overview = 打开工作区总览
window-tiling = 窗口平铺
    .horizontal = 设置水平布局
    .vertical = 设置垂直布局
    .swap-window = 交换窗口
    .toggle-tiling = 开关窗口平铺
    .toggle-stacking = 开关窗口堆叠
    .toggle-floating = 开关窗口悬浮
    .toggle-orientation = 切换布局方向
replace-shortcut-dialog = 是否替换快捷键？
    .desc = { $shortcut } 已被 { $name } 占用。如果替换它，{ $name } 将被停用。
zoom-in = 放大
zoom-out = 缩小

## Input: Mouse

mouse = 鼠标
    .speed = 鼠标速度
    .acceleration = 启用鼠标加速度

## Input: Input Method

input-method = 输入法
xdg-entry-input-method-comment = 候选框颜色、排列、候选词数量与输入状态
im-candidate-appearance = 候选框外观
im-appearance = 外观模式
    .auto = 跟随系统
    .light = 浅色
    .dark = 深色
im-panel-color = 候选框背景色
im-highlight-color = 高亮颜色
im-layout = 候选词排列
    .horizontal = 横排
    .vertical = 竖排
im-font-size = 字体大小
im-behavior = 候选词与行为
im-page-size = 每页候选词数量
im-share-state = 共享输入状态
    .all = 全局共享
    .program = 按应用
    .no = 独立窗口
im-wheel-paging = 滚轮翻页候选词
im-inline-preedit = 行内显示拼音
im-prediction = 词组联想预测
im-cloud-pinyin = 云拼音

## Input: Touchpad

point-and-click = 光标与点按
click-behavior = 点击行为
    .click-finger = 双指点按或轻点（右键）
    .button-areas = 点按右下角（右键）
pinch-to-zoom = 双指捏合缩放
    .desc = 使用双指捏合手势缩放内容（适用于支持缩放的应用程序）
tap-to-click = 轻点来点按
    .desc = 启用单指轻触进行主点击，双指轻触进行次点击，三指轻触进行中键点击
tap-and-drag = 轻点并拖移
drag-lock = 拖移锁定
three-finger-drag = 三指拖移
touchpad = 触控板
    .acceleration = 指针加速
    .speed = 跟踪速度

## Input: Gestures

gestures = 更多手势
    .four-finger-down = 四指向下滑动
    .four-finger-left = 四指向左滑动
    .four-finger-right = 四指向右滑动
    .four-finger-up = 四指向上滑动
    .three-finger-any = 三指任意方向滑动
gesture-fingers = 手指
    .off = 关闭
    .three = 三指
    .four = 四指
    .both = 三指或四指
gesture-switch-spaces = 在桌面间轻扫
gesture-mission-control = 调度中心
gesture-launcher-pinch = 应用启动器（四指捏合）
switch-workspaces = 切换工作区
    .horizontal = 四指左右滑动
    .vertical = 四指上下滑动
switch-between-windows = 在窗口间切换
open-application-library = 打开应用程序库
open-workspaces-view = 打开工作区总览

## Time & Language

time = 时间与语言
time-date = 日期与时间
    .auto = 自动设置
    .auto-ntp = 当时区设置好后，日期与时间将自动更新
time-zone = 时区
    .auto = 自动设置时区
    .auto-info = 需要位置服务和互联网连接
time-format = 日期与时间格式
    .twenty-four = 24 小时制
    .show-seconds = 显示秒数
    .first = 每周第一天
    .show-date = 在时间小部件中显示日期
    .friday = 星期五
    .saturday = 星期六
    .sunday = 星期日
    .monday = 星期一
time-region = 区域与语言
formatting = 格式设置
    .dates = 日期
    .time = 时间
    .date-and-time = 日期与时间
    .numbers = 数字
    .measurement = 度量单位
    .paper = 纸张
preferred-languages = 首选语言
    .desc = 语言的排序决定了用户界面所使用的语言。更改将在下次登录后生效。
add-language = 添加语言
    .context = 添加语言
install-additional-languages = 安装其他语言
region = 区域

## Applications

applications = 应用程序
application-settings = 应用设置

## Applications: Default Applications

default-apps = 默认应用程序
    .web-browser = 网络浏览器
    .file-manager = 文件管理器
    .mail-client = 邮件客户端
    .music = 音乐
    .video = 视频
    .photos = 照片
    .calendar = 日历
    .terminal = 终端
    .other-associations = 其他关联
    .text-editor = 文本编辑器
    .not-installed = 未安装

## Applications: Startup Applications

startup-apps = 自动启动应用程序
    .add = 添加应用程序
    .user = 登录时启动的应用程序
    .none = 未添加自动启动应用程序
    .remove-dialog-title = 移除 { $name } 吗？
    .remove-dialog-description = 是否删除此自动启动应用程序？
    .add-startup-app = 添加自动启动应用程序

## Applications: Legacy Applications

legacy-applications = X11 应用程序兼容性
legacy-app-global-shortcuts = X11 应用程序中的全局快捷键
    .desc = 全局快捷键允许其他应用程序识别在应用程序中执行的击键和鼠标按钮事件，以实现按下通话或按下静音等功能。默认情况下，X11 应用程序中禁用全局快捷键，以确保其他应用程序无法监控包含敏感信息的键盘和鼠标事件。
    .none = 无按键
    .modifiers = 修饰键 (Super、Shift、Control、Alt)
    .combination = 当修饰键 Super、Control 或 Alt 被按下时的所有按键
    .all = 所有按键
    .mouse = X11 应用程序中的鼠标按钮事件
legacy-app-scaling = X11 窗口系统应用程序缩放
    .scaled-gaming = 为游戏和全屏应用优化
    .gaming-description = 与 Wayland 应用相比，X11 应用程序可能看起来稍大/稍小
    .scaled-applications = 为应用程序优化
    .applications-description = 游戏和全屏 X11 应用可能与您的显示分辨率不匹配
    .scaled-compatibility = 最大兼容性模式
    .compatibility-description = X11 应用程序在高分辨率屏幕上可能显示模糊
    .preferred-display = 游戏和全屏 X11 应用程序的首选显示器
    .no-display = 无

## System

system = 系统与账户
ai-budget = 预算
ai-budget-description = 查看和设置所有应用共用的每月 AI 使用上限。
ai-budget-help = 上限按应用合计的整数用量单位计算，不是金额。输入 0 表示不限额。接近上限时，Yu OS 会提醒你，并阻止会超出上限的新调用。
ai-budget-period = 统计月份
ai-budget-used = 已使用单位
ai-budget-saved-limit = 上次确认的每月上限
ai-budget-limit = 新的每月上限
ai-budget-unlimited = 不限额
ai-budget-invalid = 请用 0–9 输入 0 到 9223372036854775807 之间的整数。
ai-budget-refresh = 刷新
ai-budget-loading = 正在加载 AI 预算…
ai-budget-saving = 正在保存 AI 预算…
ai-budget-load-failed = 无法加载 AI 预算。{ $detail }
ai-budget-save-failed = 无法确认新的 AI 预算。{ $detail }
notifications-settings = 通知与专注
notifications-settings-description = 选择通知渠道并设置勿扰时段。
notifications-settings-help = 这些选项适用于 Yu OS 通知。弹出通知静音是独立的显示设置。
notifications-web = Web 通知
notifications-desktop = 桌面通知
notifications-ntfy = ntfy 推送
notifications-ntfy-requires-topic = 请先配置 ntfy 主题，再启用此渠道。
notifications-quiet-start = 勿扰开始时间（UTC）
notifications-quiet-end = 勿扰结束时间（UTC）
notifications-quiet-time-help = 使用 24 小时制 HH:MM。两项都留空即可关闭定时勿扰。
notifications-critical-bypass = 勿扰时允许关键通知
notifications-invalid-time = 请为勿扰时段输入有效的 24 小时时间，或将两项都留空。
notifications-refresh = 刷新
notifications-loading = 正在加载通知设置…
notifications-saving = 正在保存通知设置…
notifications-load-failed = 无法加载通知设置。{ $detail }
notifications-save-failed = 无法确认通知设置。{ $detail }
yuos-sign-in = 登录
yuos-sign-in-description = 自动登录每次开机只执行一次。解锁屏幕和管理员操作仍需要验证。
yuos-auto-login = 开机自动登录
yuos-login-on = 开机后自动登录 { $user }。
yuos-login-off = 开机后需要输入密码登录。
yuos-login-enable = 开机自动登录此账户
yuos-login-disable = 恢复开机登录验证
yuos-system-updates = 系统更新
yuos-update-description = 检查并安装已签名的 Yu OS 和桌面更新。
yuos-update-check = 检查更新
yuos-update-download = 下载并准备安装
yuos-update-restart = 重启并安装
yuos-update-automatic = 自动更新
yuos-update-automatic-help = 每天检查并准备已签名的更新，下次重启时安装。
yuos-update-auto-restart = 自动重启
yuos-update-auto-restart-help = 只有无人登录且系统允许时，才会自动重启安装。
yuos-setting-turn-on = 开启
yuos-setting-turn-off = 关闭
yuos-settings-refresh = 刷新
yuos-settings-working = 正在等待 Yu OS…
yuos-update-unchecked = 尚未完成更新检查。
yuos-update-available = 有可用的 Yu OS 更新。
yuos-update-current = 已安装的 Yu OS 软件包是最新版本。
yuos-update-ready = 更新将在下次重启时、登录之前安装。
yuos-update-save-work = 重启前请保存工作。更新期间会关闭应用。

## System: About

about = 关于
about-device = 设备名称
    .desc = 此名称将显示给其他网络或蓝牙设备
about-hardware = 硬件
    .model = 硬件型号
    .memory = 内存
    .processor = 处理器
    .graphics = 图形处理器
    .disk-capacity = 磁盘容量
about-os = 操作系统
    .os = 操作系统
    .os-architecture = 操作系统架构
    .kernel = 内核版本
    .desktop-environment = 桌面环境
    .windowing-system = 窗口系统
about-related = 相关设置
    .support = 获取支持

## System: Firmware

firmware = 固件

## System: Users

users = 用户
    .admin = 管理员
    .standard = 标准用户
    .profile-add = 选择个人资料图像
administrator = 管理员
    .desc = 管理员可以为所有用户更改设置、添加和移除其他用户
add-user = 添加用户
change-password = 修改密码
remove-user = 删除用户
full-name = 全名
invalid-username = 无效的用户名
password-mismatch = 密码与确认密码必须匹配
save = 保存
amplification = 音量增强
    .desc = 允许将音量提高到150%
network-name = 网络名称
place-here = 将小部件放置于此
qr-code-unavailable = 二维码不可用
share = 分享网络
scan-to-connect-description = 扫描二维码即可连接到该网络。
sound-device-port-unplugged = 未插入
sound-hd-audio = 高清音频
sound-usb-audio = USB 音频
sound-device-profiles = 设备配置文件
shadows-floating = 悬浮窗口
    .clip = 匹配系统角落并且应用阴影
shadows-tiling = 平铺窗口
    .clip = 匹配系统角落
    .shadow = 应用阴影
shadow-and-corners = 窗口阴影与角落
workspaces-overview = 工作区总览
    .action-on-typing = 输入操作
    .none = 无
    .launcher = 开启启动器
    .applications = 打开应用程序
xdg-entry-about-keywords = Yu OS;关于
xdg-entry-wireless = Wi-Fi
xdg-entry-comment = Yu OS 桌面的设置应用程序
xdg-entry-mouse-keywords = Yu OS;鼠标;加速度;滚动;
xdg-entry-notifications-keywords = Yu OS;通知;锁屏;
xdg-entry-startup-apps-keywords = Yu OS;自动启动;应用程序;
xdg-entry-wired-keywords = Yu OS;有线;LAN;网络;连接;
xdg-entry-appearance-keywords = Yu OS;主题色;颜色;图标;字体;主题
xdg-entry-dock-keywords = Yu OS;程序坞;面板;小部件
xdg-entry-panel-keywords = Yu OS;面板;小部件
xdg-entry-time-language-comment = 管理系统日期、时间、地区和语言
xdg-entry-desktop-keywords = Yu OS;桌面;
xdg-entry-x11-applications-keywords = Yu OS;X11;应用程序;游戏;兼容性;
xdg-entry-touchpad-keywords = Yu OS;触摸板;手势;
xdg-entry-system-keywords = Yu OS;系统;信息;账户;固件;
xdg-entry-wireless-keywords = Yu OS;WiFi;Wi-Fi;网络;连接;
xdg-entry-a11y-keywords = Yu OS;无障碍;A11y;屏幕;阅读器;放大镜;对比;对比度;颜色;色彩;
xdg-entry-date-time-keywords = Yu OS;时间;时区;
xdg-entry-desktop-comment = 壁纸、外观、面板、程序坞、窗口管理和工作区设置
xdg-entry-bluetooth-keywords = Yu OS;蓝牙;
xdg-entry-network-keywords = Yu OS;网络;无线;WiFi;VPN;
xdg-entry-workspaces-keywords = Yu OS;工作区;方向;总览;显示屏;
xdg-entry-wallpaper-keywords = Yu OS;壁纸;背景;幻灯片;
xdg-entry-users-keywords = Yu OS;用户;账户;
xdg-entry-vpn-keywords = Yu OS;VPN;网络;连接;OpenVPN;OpenConnect;
xdg-entry-time-language-keywords = Yu OS;系统;时间;日期;地区;语言;
xdg-entry-input-keywords = Yu OS;输入;键盘;鼠标;
xdg-entry-sound-keywords = Yu OS;声音;音频;警报;Pipewire;
xdg-entry-power-keywords = Yu OS;电源;电池
xdg-entry-default-apps-keywords = Yu OS;默认;应用程序
xdg-entry-keywords = Yu OS;设置;
xdg-entry-region-language-keywords = Yu OS;地区;语言;日期;格式;时间;当地;本地化;
xdg-entry-applications-keywords = Yu OS;默认;应用程序;自动启动;X11;兼容性
xdg-entry-keyboard-keywords = Yu OS;键盘;输入;输入源;快捷键;
xdg-entry-window-management-keywords = Yu OS;窗口;管理;平铺;Super;键;
xdg-entry-displays-keywords = Yu OS;显示器;屏幕;
no-search-results = 无网络符合您的搜索。
workspaces-navigation = 导航
    .wraparound = 使用快捷键和手势在第一个和最后个工作区间切换

agent = AI
agent-model-types = 模型
agent-llm = 语言模型
agent-decision = 决策模型
agent-decision-status-unavailable = 已配置，本地服务不可用
agent-tts = 语音合成
agent-stt = 语音识别
agent-imagegen = 图像生成
agent-embed = 语义向量
agent-provider-local = 本地
agent-models-loading = 加载中…
agent-models-download = 下载
agent-models-downloading = 下载中…
agent-models-preparing = 准备中…
agent-models-installed = 已下载
agent-models-remove = 删除
agent-models-retry = 重试
agent-models-load-failed = 无法获取模型状态
agent-models-remove-error = 删除失败
agent-models-error-network = 下载失败，请检查网络连接
agent-models-error-http = 下载服务暂时不可用
agent-models-error-checksum = 下载文件不完整
agent-models-error-disk = 磁盘空间不足或无法写入
agent-models-error-unknown = 下载失败
agent-status = 状态
agent-configuration = 配置
agent-actions = 操作
agent-status-ready = 就绪
agent-status-not-ready = 未配置
agent-status-loading = 加载中…
agent-status-load-error = 无法读取配置
agent-providers-loading = 加载中…
agent-providers-empty = 无可用提供方
agent-provider = 提供方
agent-model = 模型
agent-model-custom = 自定义模型
agent-model-custom-option = 自定义…
agent-key-mode = API 密钥
agent-key-mode-stored = 已保存
agent-key-mode-env = 环境变量
agent-key-mode-none = 无需凭证
agent-key-input = 密钥
agent-key-env = 变量名
agent-save = 保存
agent-test = 测试连接
agent-reset = 重置
agent-apply-ok = 已保存
agent-apply-failed = 保存失败
agent-test-ok = 测试成功
agent-test-failed = 测试失败
agent-oauth-sign-in = 使用 GitHub 登录
agent-oauth-sign-out = 退出登录
agent-oauth-cancel = 取消登录
agent-oauth-signed-in = 已登录
agent-oauth-user-code = 验证码
agent-oauth-failed = 登录失败
agent-oauth-expired = 验证码已过期
agent-oauth-denied = 授权已拒绝
agent-oauth-models-failed = 无法获取模型列表

passwords = 密码
passwords-search = 搜索密码
passwords-add = 添加
passwords-site = 网站
passwords-username = 用户名
passwords-password = 密码
passwords-agent-access = Agent 访问
passwords-agent-deny = Agent: 禁止
passwords-agent-ask = Agent: 询问
passwords-agent-allow = Agent: 允许
passwords-logins = 网站密码
passwords-credentials = 系统与 Agent 凭据
passwords-saved = 已保存
passwords-loading = 加载中…
passwords-empty = 暂无保存的密码
passwords-copy = 复制
passwords-copied = 已复制
passwords-show = 显示
passwords-hide = 隐藏
passwords-delete = 删除
passwords-site-required = 请输入网站地址
passwords-site-invalid = 网站地址无效
passwords-password-required = 请输入密码
passwords-admin-title = 输入管理员密码
passwords-admin-body = 查看或复制已保存的密码需要管理员密码。
passwords-admin-password = 密码
passwords-admin-unlock = 解锁
passwords-admin-wrong = 密码不正确，请重试。

## Battery
battery-page = 电池
battery-page-description = 电池健康、低电量提醒与充电提示。
battery-health = 最大容量
battery-cycles = 循环次数
battery-status = 状态
battery-model = 电池
battery-none = 未检测到电池。
battery-warning = 低电量提醒
battery-warning-off = 关闭
battery-charger-toasts = 接入或拔出充电器时提示

## Lock screen
lock-screen-page = 锁屏
lock-screen-page-description = 何时锁定屏幕以及保持唤醒的条件。
lock-screen-after = 闲置后锁定
lock-screen-never = 永不
lock-screen-minutes = { $minutes } 分钟
lock-screen-after-note = 屏幕关闭时自动锁定，可在“电源”中修改时间。
lock-screen-before-sleep = 睡眠前锁定
lock-screen-audio = 播放音频时不锁定
lock-screen-now = 立即锁定

## Desktop widgets
widgets-page = 小组件与提示
widgets-page-description = 桌面时钟、音量与亮度指示器，以及状态提示。
widgets-clock = 桌面时钟
widgets-clock-show = 在桌面显示时钟
widgets-clock-position = 位置
widgets-clock-size = 大小
widgets-position-top-left = 左上
widgets-position-top-right = 右上
widgets-position-center = 居中
widgets-position-bottom-left = 左下
widgets-position-bottom-center = 底部居中
widgets-position-bottom-right = 右下
widgets-small = 小
widgets-medium = 中
widgets-large = 大
widgets-extra-large = 特大
widgets-osd = 音量与亮度指示器
widgets-osd-show = 调节时显示指示器
widgets-osd-delay = 自动隐藏
widgets-alerts = 状态提示
widgets-alert-caps = 大写锁定
widgets-alert-numlock = 数字锁定
widgets-alert-layout = 键盘布局切换
widgets-alert-output = 音频输出切换
widgets-alert-input = 麦克风切换
widgets-alert-vpn = VPN 连接或断开
widgets-alert-dnd = 勿扰模式切换
widgets-alert-playing = 正在播放

## Night light page
night-light-page-description = 夜间使用更暖的屏幕色调，减轻眼睛疲劳。
night-light-off = 关闭
night-light-on = 开启
night-light-schedule = 日落到日出（19:00–07:00）
night-light-warmth = 色温
night-light-warmth-low = 低
night-light-warmth-high = 高
night-light-warmth-max = 最暖

## Storage page
storage = 存储
storage-description = 磁盘用量和回收站。
storage-disks = 磁盘
storage-usage = 已用 { $used } / { $size }（{ $percent }），可用 { $avail }
storage-trash = 回收站
storage-trash-size = 大小
storage-empty-trash = 清空回收站
storage-trash-emptied = 回收站已清空。

## Printers page
printers = 打印机
printers-description = 打印机、默认打印机和测试页。
printers-none = 尚未添加打印机。
printers-default = 默认打印机
printers-test-page = 打印测试页
printers-no-default = 没有默认打印机。
printers-add = 添加打印机…

## Device security page
security = 设备安全
security-description = 安全启动、TPM、磁盘加密和固件。
security-on = 开启
security-off = 关闭
security-none = 未检测到
security-secure-boot = 安全启动
security-tpm = 安全芯片
security-encryption = 磁盘加密
security-apparmor = AppArmor
security-lockdown = 内核锁定
security-firmware-check = 检查固件更新
security-firmware-current = 固件已是最新。
security-firmware-updates = 以下设备有可用更新：{ $devices }。运行 `fwupdmgr update` 安装。

## Firewall page
firewall = 防火墙
firewall-description = 阻止传入的网络连接。
firewall-note = 阻止不是由本机发起的传入连接。修改时需要输入管理员密码。
firewall-ssh = 允许远程登录（SSH）
firewall-airdrop = 允许 AirDrop

## Sharing page
sharing = 共享
sharing-description = 远程登录到本设备。
sharing-ssh = 远程登录（SSH）
sharing-connect = 连接方式
sharing-note = 允许网络上的其他电脑用你的密码登录本设备。修改时需要输入管理员密码。

online-accounts = 互联网账户
online-accounts-description = Google、Microsoft 和邮件账户。
online-accounts-status = 状态
online-accounts-connected = 已连接
online-accounts-not-connected = 未连接
online-accounts-sign-in = 登录
online-accounts-sign-out = 退出登录
online-accounts-mail = 邮件账户
online-accounts-mail-open = 打开邮件
online-accounts-note = 登录时会打开终端完成 Google 或 Microsoft 授权。日历等应用会使用这些账户。

## Privacy page
privacy = 隐私
privacy-description = 文件历史和缓存的预览图。
privacy-recent = 记住最近使用的文件
privacy-recent-age = 历史保留时间
privacy-day = 1 天
privacy-week = 7 天
privacy-month = 30 天
privacy-forever = 永久
privacy-clear-recent = 清除最近使用的文件
privacy-clear-thumbnails = 清除缩略图缓存
privacy-cleared = 已清除。
privacy-permissions-note = 相机、麦克风、文件等应用访问权限在“应用程序”中管理。

## Backup page
backup = 备份
backup-description = 把主文件夹复制到外接磁盘。
backup-connect = 连接外接磁盘以备份主文件夹。
backup-destination = 备份磁盘
backup-no-drive = 请先选择备份磁盘。
backup-last = 上次备份
backup-never = 从未
backup-daily = 每天自动备份
backup-now = 立即备份
backup-done = 备份完成。

## System sounds page
system-sounds = 系统声音
system-sounds-description = 通知、截图、音量和电源的提示音。
system-sounds-enable = 播放系统声音
system-sounds-test = 播放测试声音
system-sounds-startup = 开机时播放声音

## Motion page
motion = 动态效果
motion-description = 窗口和桌面动画。
motion-reduce = 减弱动态效果
text-size = 文字大小
text-size-description = 桌面和应用文字的大小。

## Desktop icons page
desktop-icons = 桌面图标
desktop-icons-description = 桌面显示内容、图标大小与网格间距。
desktop-icons-show = 在桌面显示
desktop-icons-folder-content = 桌面文件夹内容
desktop-icons-mounted-drives = 已装载驱动器
desktop-icons-trash = 回收站图标
desktop-icons-size-spacing = 图标大小与间距
desktop-icons-size = 图标大小
desktop-icons-grid-spacing = 网格间距

