# 更新记录（CHANGELOG）

本项目遵循「版本号 + 日期 + 分类」的简单记录格式。

## [1.1.1] - 2026-12-22

### 界面

- 窗口标题栏显示版本号：`花花自动亮度宝贝 v1.1.1`（读取 `Cargo.toml` 的 `version`，面板内标题与托盘不变）。

## [1.1.0] - 2026-12-22

### 界面与品牌

- 软件更名为「花花自动亮度宝贝」（窗口标题、面板标题、托盘 tooltip / 气泡、弹窗、README 同步；可执行文件名仍为 `AutoBrightness.exe`，仓库仍为 `AutoBrightness`）。
- 加入熊猫主题：
  - 窗口背景使用熊猫照片（坐姿抱竹），叠淡粉半透明遮罩（约 59% 不透明）+ 顶部 5 条 / 底部 8 条渐变遮罩，标题、卡片与页脚文字在照片上仍清晰可读；
  - 卡片改为约 83% 不透明的白色，背景熊猫在卡片下隐约可见；
  - 左下角连接处放置熊猫头像圆贴纸（白边 + 浅粉描边，r = 18.5 逻辑像素）；
  - 顶部左侧两枚粉色爪印，右侧爱心 + 小竹子装饰；
  - 状态卡「平时」表情与「平时亮度」行改用 🐼 emoji。
- 副标题、底部游戏名单、页脚改用照片背景专用的深一档文字色，页脚右移避免被贴纸遮挡。
- 内嵌素材：`assets/panda.rgba`（128×128 圆形头像）、`assets/bg_panda.rgba`（420×676 窗口背景），exe 体积约 0.47 MB → 1.6 MB。

## [1.0.0] - 2026-12-22

首个开源版本（Apache-2.0），Rust 原生单 exe（约 470 KB，无运行时依赖）：

### 功能

- 打游戏时主显示器自动调到「游戏亮度」，平时调到「平时亮度」，smoothstep 平滑渐变，写入后回读校验（写不进亮度时不再误报成功，界面提示「该显示器可能不支持 DDC/CI」）。
- 游戏判定：Steam 库扫描 + `games.txt` 手动名单 + 可开关的全屏兜底；`exclude.txt` 自定义全屏排除名单（不改代码自助排除误判），托盘右键可打开编辑。
- `SetWinEventHook(EVENT_SYSTEM_FOREGROUND)` 前台切换即时响应（实测切到游戏约 0.2 秒内开始调光），2 秒轮询保留兜底。
- 可爱风 420×676 自绘面板（GDI+）：状态、手动亮度、平时/游戏亮度、过渡时长、启用自动切换、开机自启动、全屏窗口也算游戏、重新扫描。
- 托盘增强：tooltip 显示状态和亮度；三态换色托盘图标（平时粉 / 游戏金 / 暂停灰）；托盘图标滚轮 ±5% 调亮度；右键菜单（打开面板 / 编辑排除名单 / 退出）。
- 开机自启动：登记「登录时触发」的 Windows 计划任务（任务名 `AutoBrightness`，一次 UAC 管理员确认；`--task-install` / `--task-remove` 提权助手），兼容旧 HKCU Run 键并自动清理。
- 记住窗口位置（`config.json` 的 `window_pos`），位置不在任何显示器内时自动居中。
- 高 DPI（Per-Monitor V2）跨屏移动自动重排缩放，不裁切；点 X 隐藏到托盘；单实例互斥体；日志 `auto_brightness.log` 512 KB×2 滚动。
- 仅控制系统主显示器（原 Python 版的多屏切换已移除）。
- 命令行：`--minimized`、`--test`、`--set N`、`--dry`；测试/降级用环境变量 `AUTOBRIGHTNESS_NO_MUTEX`、`AUTOBRIGHTNESS_NO_TRAY`。

### 工程

- 单文件源码 8 个模块：`main.rs` / `win.rs` / `config.rs` / `logger.rs` / `ddc.rs` / `game.rs` / `runtime.rs` / `gui.rs`，Win32 / GDI+ / dxva2 全为原始 FFI，依赖仅 `serde` + `serde_json`。
- 单元测试 11 个（配置校验、舍入、名单解析、排除表、VDF 解析、滑块吸附/命中、结构体尺寸等）。
- GitHub Actions（`.github/workflows/build.yml`）：`cargo test` + `cargo build --release` + 上传 exe 附件；打 tag 时自动挂到 Release。
- 开源协议 Apache-2.0；`.gitignore` 排除构建产物、运行期配置与日志。

> AI生成
