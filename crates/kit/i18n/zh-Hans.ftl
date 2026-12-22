# Text warpzone-kit draws or labels: the warp menu, seat tiles, the pause screen,
# the account picker and the sync prompts. Every file has the same keys, and a
# test checks that. Corrections are welcome: these are ordinary files.

## 传送菜单

wz-menu-resume = 继续游戏
wz-menu-change-mode = 更改模式
wz-menu-switch-game = 切换游戏
wz-menu-players = 玩家
wz-menu-quit = 返回菜单
wz-menu-hold = 长按退出

## 切换游戏

wz-switch-title = 切换游戏
wz-switch-install = 将先安装
wz-switch-none = 没有其他大家都能玩的游戏。

## Seamless switching (status line of the other game)

wz-seamless-starting = { $game } 正在后台启动 …
wz-seamless-waiting-save = { $game } 正在等待上次存档写完 …
wz-seamless-loading = { $game } 正在加载存档 …
wz-seamless-connecting = { $game } 正在连接玩家 …
wz-seamless-waiting-players = { $game } 正在等待其他玩家 …
wz-seamless-waiting-machines = { $game } 已就绪，还在等待 { $count } 名玩家 …
wz-seamless-ready = { $game } 已就绪
wz-seamless-saving = { $game } 正在保存 …
wz-seamless-saved = { $game } 已保存
wz-seamless-failed = 无法切换到 { $game }：{ $reason }
wz-seamless-seconds = { $seconds } 秒

## 玩家卡片

wz-tile-keyboard = 键盘
wz-tile-touch = 触摸屏
wz-tile-controller = 手柄
wz-tile-remote = 在线
wz-tile-seat = { $seat } 号位
wz-tile-seat-shared = { $seat } 号位（共享）
wz-tile-spectating = 观战中
wz-tile-disconnected = 已断开连接
wz-tile-ai = 电脑，{ $level } 级
wz-tile-idle = 空位

## 暂停界面

wz-pause-title = 已暂停
wz-pause-menu = { $player } 暂停了游戏
wz-pause-controller = 手柄已断开：{ $player }
wz-pause-peer = 连接已断开：{ $players }
wz-pause-joining = 有玩家正在加入……

## 账号选择

wz-account-guest = 访客
wz-account-link = 输入关联码
wz-account-new = 新建账号

## 同步询问

wz-sync-newer-title = 有更新的进度
wz-sync-newer = 要使用更新的进度吗？
wz-sync-newer-from = 要使用更新的进度吗？（{ $source }）
wz-sync-conflict = 本设备和另一台设备上的进度都有变动。要用另一台设备的进度替换本设备的吗？
wz-sync-conflict-from = 本设备和另一台设备上的进度都有变动。要用另一台设备的进度（{ $source }）替换本设备的吗？
wz-sync-use = 使用
wz-sync-keep = 保留本设备的
wz-sync-always-newest = 始终使用最新的
wz-sync-upload-title = 上传进度
wz-sync-upload = 要把进度上传到你的 Warpzone 账号吗？
wz-sync-upload-yes = 上传
wz-sync-not-now = 暂不
wz-sync-always = 始终
wz-sync-save-title = 上传存档
wz-sync-save-one = 要把“{ $title }”上传到你的 Warpzone 账号，以便在其他设备上继续吗？
wz-sync-save-many = 要把 { $count } 个存档上传到你的 Warpzone 账号，以便在其他设备上继续吗？

## 时间

wz-ago-now = 刚刚
wz-ago-minutes = { $count } 分钟前
wz-ago-hours = { $count } 小时前
wz-ago-yesterday = 昨天
wz-ago-days = { $count } 天前

## 机器人

wz-bot-beginner = 新手
wz-bot-easy = 简单
wz-bot-normal = 普通
wz-bot-tricky = 棘手
wz-bot-hard = 困难
wz-bot-expert = 专家
wz-bot-master = 大师

## Warp 菜单 (docs/warp-menu.md)

wz-pause-devices = 手柄已变更：{ $players }
wz-ui-tab-players = 玩家
wz-ui-tab-mode = 游戏模式
wz-ui-tab-saves = 存档
wz-ui-tab-switch = 切换游戏
wz-ui-sum-players = { $n } 名玩家
wz-ui-sum-players-ai = { $n } 名玩家 · { $ai } 个 AI
wz-ui-sum-saves = { $n } 个存档
wz-ui-sum-switch = { $n } 款游戏适合
wz-ui-resume = 继续游戏
wz-ui-restart = 重新开始
wz-ui-main-menu = 主菜单
wz-ui-quit = 退出游戏
wz-ui-cancel = 取消
wz-ui-hint-move = 移动
wz-ui-hint-select = 选择
wz-ui-hint-back = 返回
wz-ui-hint-tab = 标签页
wz-ui-hint-row-buttons = 该行的按钮
wz-ui-hint-row-value = 行 / 数值
wz-ui-hint-list = 列表 · 打开
wz-ui-hint-back-done = 返回 · 完成
wz-ui-hint-figure = 角色
wz-ui-confirm-restart = 用相同的玩家和设置开始新的一局？
wz-ui-confirm-main-menu = 返回主菜单？
wz-ui-confirm-quit = 退出游戏？
wz-ui-confirm-load = 载入此存档？
wz-ui-confirm-delete = 删除此存档？
wz-ui-confirm-remove = 移除此角色？该玩家将只能观战，适合的游戏列表也会随之变化。
wz-ui-confirm-autosave = 会先自动保存当前状态。
wz-ui-load = 载入
wz-ui-delete = 删除
wz-ui-remove = 移除
wz-ui-add-player = + 玩家
wz-ui-add-ai = + AI
wz-ui-edit-figures = 设置角色
wz-ui-invite = 邀请联机
wz-ui-free-slots = + { $n } 个空位
wz-ui-main-input = 主控制器
wz-ui-remembered = 已记住
wz-ui-remapped = 自定义按键
wz-ui-unplugged = 已拔出 · 等待中
wz-ui-no-controller = 无手柄
wz-ui-main-badge = 主账号 · 进度
wz-ui-figures-n = { $n } 个角色
wz-ui-guest = 访客
wz-ui-ai = AI
wz-ui-ai-like-all = AI · 与全部相同
wz-ui-nobody = 无人
wz-ui-nobody-steers = 无人操控
wz-ui-stands-still = 原地不动
wz-ui-ai-takes-over = 由 AI 接管
wz-ui-who-plays = 谁来玩？
wz-ui-give-figure = + 分配角色
wz-ui-own-rules = { $n } 条自定义规则
wz-ui-seat = 座位 { $n }
wz-ui-account = Warpzone 账号
wz-ui-guest-note = 访客 · 选项仅在本次会话结束前有效
wz-ui-who-title = { $input }：谁来玩？
wz-ui-who-text = 颜色、角色和玩家选项会立即采用该账号的设置。此分配会记在本设备上，直到有人更改，跨越 Warp 和重启均有效。
wz-ui-who-text-taken = 现在是 { $player }。谁接过手柄，就用自己账号的选项来玩；{ $player } 则改为观战。此分配会记在本设备上，直到有人更改。
wz-ui-who-holds = 正在使用
wz-ui-who-new = + 创建新账号
wz-ui-who-link = 用关联码连接你自己的账号
wz-ui-who-guest = 以访客身份游玩
wz-ui-who-nobody = 无人 · 让手柄空着
wz-ui-who-remap = 重新映射此手柄的按键
wz-ui-steer-title = 谁来操控 { $figure }？
wz-ui-steer-text = 立即生效，游戏中途也可以。接手的人会带着当前状态继续操控此角色；其账号不会改变。
wz-ui-steers-n = 操控 { $n } 个角色
wz-ui-no-figure = 没有角色
wz-ui-details = 详情
wz-ui-take-over = 接管 { $figure }
wz-ui-let-go = 放弃 { $figure }
wz-ui-make-main = 设为主账号
wz-ui-ai-opponent = AI 对手
wz-ui-add-player-title = 新座位给谁？
wz-ui-main-title = 主账号：{ $from } → { $to }
wz-ui-main-copy = 将 { $from } 的进度复制到 { $to }
wz-ui-main-copy-detail = 你仍在当前账号继续游玩。另一个账号自己的进度会先备份。
wz-ui-main-load = 载入 { $to } 的进度
wz-ui-main-load-detail = 游戏会立即跳转过去。会先自动保存当前状态。
wz-ui-main-load-fresh = 还没有进度：将从头开始。会先自动保存当前状态。
wz-ui-applies-now = { $option }：{ $value } – 立即生效
wz-ui-applies-next = { $option }：{ $value } – 从下一回合起生效
wz-ui-map-pending = { $option }：{ $value } …
wz-ui-help-next-round = 从下一回合起生效。
wz-ui-help-at-start = 在回合开始时生效：从下一回合或重新开始时起。
wz-ui-per-player = 也可按玩家单独设置
wz-ui-deviating = { $n } 项不同
wz-ui-sub-default = 默认
wz-ui-sub-changed = 已更改 { $n } 项
wz-ui-sub-mods = 已启用 { $on } / { $of }
wz-ui-on = 开
wz-ui-off = 关
wz-ui-ai-opponents = AI 对手
wz-ui-ai-count = AI 对手数量
wz-ui-ai-all = 所有 AI 的强度
wz-ui-save = 保存
wz-ui-save-name-hint = 名称（可选）
wz-ui-rename = 重命名
wz-ui-save-players = { $players } 名玩家
wz-ui-save-players-ai = { $players } 名玩家 + { $ai } 个 AI
wz-ui-save-round = 第 { $round } 回合
wz-ui-auto-warp = 自动 · 前往 { $game } 的 Warp 时
wz-ui-auto-map = 自动 · 更换地图前
wz-ui-auto-restart = 自动 · 重新开始前
wz-ui-auto-main-menu = 自动 · 返回主菜单前
wz-ui-auto-quit = 自动 · 退出时
wz-ui-auto-load = 自动 · 载入存档前
wz-ui-auto-main-account = 自动 · 更换主账号前
wz-ui-switch-recent = 最近恰好与你一起玩过
wz-ui-switch-others = 其他全部
wz-ui-switch-hidden = 已隐藏 { $n } 款（不适合本回合）
wz-ui-unfit-players = 最多 { $max } 名玩家
wz-ui-unfit-local = 每台设备仅限 { $max } 名玩家
wz-ui-unfit-missing = { $players } 没有此游戏
wz-ui-unfit-online = 无法联机游玩
wz-ui-unfit-here = 无法在此设备上游玩
wz-ui-control = 控制
wz-ui-card-rules = 游戏规则
wz-ui-card-look = 外观
wz-ui-card-seat = 座位
wz-ui-when-idle = 无人操控时
wz-ui-add-seat-for = + 再为 { $player } 加一个座位
wz-ui-remove-seat = 移除座位
wz-ui-like-game = 与游戏相同：{ $value }
wz-ui-like-game-short = 与游戏相同
wz-ui-own-n = 自定义 { $n } 项
wz-ui-overview = ‹ 概览
wz-ui-remap-saved = 新的按键布局已保存
wz-ui-remap-kept = 未确认 · 保留旧布局
wz-ui-remap-duplicate = 已是 { $function } · 请按另一个按键
wz-ui-remap-skipped = 已跳过 { $function }，保持原样
