# AutoBrightness（Rust 原生版）· 花花自动亮度宝贝

「花花自动亮度宝贝」（原自动亮度小助手）的 Rust 原生重写：单个原生 exe（约 1.6 MB，无运行时依赖），Win32 API + GDI+ 自绘界面 + 系统托盘，只控制系统主显示器。界面带熊猫元素：窗口背景为熊猫照片（淡粉半透明遮罩 + 顶部/底部渐变，文字依旧清晰）+ 左下角熊猫头像圆贴纸 + 顶部两枚粉色爪印 + 小竹子 + 熊猫 emoji。

更新记录见 [CHANGELOG.md](CHANGELOG.md)，带附件下载的版本见 [GitHub Releases](https://github.com/qichengyu3/AutoBrightness/releases)。

## 版本说明

| 版本 | 日期 | 说明 |
|---|---|---|
| **v1.2.0**（最新） | 2026-12-28 | 新增全局快捷键 `Ctrl+Alt+↑/↓`（±5%），独占全屏游戏内免切窗实时调光；游戏中调光自动同步保存为默认「游戏亮度」；全面重构配置滑块隔离、可中断自动渐变、智能 `WM_DISPLAYCHANGE`/休眠唤醒 DDC 恢复与失败回滚。下载：[v1.2.0 Release](https://github.com/qichengyu3/AutoBrightness/releases/tag/v1.2.0) |
| v1.1.11 | 2026-12-28 | 修复 `WM_DISPLAYCHANGE` 重建句柄后覆盖手动亮度的问题。下载：[v1.1.11 Release](https://github.com/qichengyu3/AutoBrightness/releases/tag/v1.1.11) |
| v1.1.10 | 2026-12-28 | 前台进程路径实时识别新装 Steam 游戏（无需重启或手动点「重新扫描」）；3 秒内连续 `WM_DISPLAYCHANGE` 自动去抖合并。下载：[v1.1.10 Release](https://github.com/qichengyu3/AutoBrightness/releases/tag/v1.1.10) |
| v1.1.9 | 2026-12-25 | 修复手动亮度滑块快速重拉到 0% 后约 1 秒反弹（引入 `manual_gen` 代际号与可中断平滑渐变）；修复滑块松手后移鼠标仍跟随拖动（校验 `MK_LBUTTON` + `WM_NCLBUTTONUP`）；`config.json` 兼容 UTF-8 BOM；补充高并发/防抖/极端坐标压测。下载：[v1.1.9 Release](https://github.com/qichengyu3/AutoBrightness/releases/tag/v1.1.9) |
| v1.1.8 | 2026-12-25 | 二次启动直接唤起已有窗口（`--minimized` 静默退出）；监听 `TaskbarCreated` 在任务栏/Explorer 重启后自动重建托盘图标。下载：[v1.1.8 Release](https://github.com/qichengyu3/AutoBrightness/releases/tag/v1.1.8) |
| v1.1.7 | 2026-12-25 | 精准游戏判定：过滤 Steam 非游戏工具目录（Blender / OBS 等）；确立 `games.txt > exclude.txt > Steam` 优先级；默认关闭全屏兜底，并加固主屏真全屏判定与常见国产软件排除名单；息屏/休眠/热插拔自动重建 DDC 句柄；托盘滚轮即时调光。下载：[v1.1.7 Release](https://github.com/qichengyu3/AutoBrightness/releases/tag/v1.1.7) |
| v1.1.6 | 2026-12-25 | 修复多屏全屏判定、DDC 渐变忙等、防抖等待精度与锁粒度；统一只读目录回退至 `%LOCALAPPDATA%\AutoBrightness`；补齐滑块拖动鼠标捕获与关机恢复亮度；`fade` 滑块上限对齐 5.0s；清理 `games.txt` 冗余行。下载：[v1.1.6 Release](https://github.com/qichengyu3/AutoBrightness/releases/tag/v1.1.6) |
| v1.1.5 | 2026-12-24 | 修复任务栏/exe 图标显示系统默认图标（`rc.exe` 遇中文路径失败，现改为相对路径嵌入）；修复在缩放不同的副屏上启动时窗口偏大（按窗口实际所在显示器 DPI 定尺寸）。下载：[v1.1.5 Release](https://github.com/qichengyu3/AutoBrightness/releases/tag/v1.1.5) |
| v1.1.4 | 2026-12-24 | 修复 v1.1.3 退出游戏防抖实际不生效（状态切换被误判成改数值）；本软件自己的面板/托盘菜单抢前台时沿用上一次判定，不再导致亮度掉回平时。 |
| v1.1.3 | 2026-12-24 | 修复全屏看视频（腾讯视频等）时亮度掉下去又弹回来：全屏判定兼容同进程弹出的不满屏浮层/控制条；退出游戏加 3 秒防抖，短暂抢前台不再触发降亮度。其余同 v1.1.2。 |
| v1.1.2 | 2026-12-22 | 代码复核修复：弹窗标题统一「花花自动亮度宝贝」；窗口最小化时不再保存异常位置；清理重复注释。其余同 v1.1.1。下载：[v1.1.2 Release](https://github.com/qichengyu3/AutoBrightness/releases/tag/v1.1.2) |
| v1.1.1 | 2026-12-22 | 窗口标题栏显示版本号：`花花自动亮度宝贝 v1.1.1`（读取 `Cargo.toml` 的 `version`）。其余同 v1.1.0。下载：[v1.1.1 Release](https://github.com/qichengyu3/AutoBrightness/releases/tag/v1.1.1) |
| v1.1.0 | 2026-12-22 | 熊猫主题界面：软件更名「花花自动亮度宝贝」；窗口背景改用坐姿抱竹熊猫照片（淡粉半透明遮罩 + 上下渐变，文字清晰）；左下角熊猫头像圆贴纸、顶部两枚爪印、右侧小竹子与爱心；「平时」改用 🐼 emoji；卡片半透明白、页脚避让。下载：[v1.1.0 Release](https://github.com/qichengyu3/AutoBrightness/releases/tag/v1.1.0) |
| v1.0.0 | 2026-12-22 | 首个开源版本（Apache-2.0）：Rust 原生单 exe；游戏/平时自动调光 + 渐变 + 回读校验；Steam 扫描 + `games.txt` + `exclude.txt` 自助排除 + 全屏开关；前台切换即时响应；三态托盘图标 + tooltip + 滚轮调亮度；计划任务开机自启；记住窗口位置；高 DPI 适配。下载：[v1.0.0 Release](https://github.com/qichengyu3/AutoBrightness/releases/tag/v1.0.0) |

> 每个版本的详细变更见 [CHANGELOG.md](CHANGELOG.md)；当前源码版本号由 `Cargo.toml` 的 `version` 管理（当前 `1.2.0`，窗口标题栏同步显示）。

## 功能

- 打游戏时把主显示器亮度调到「游戏亮度」，平时调到「平时亮度」，带 smoothstep 平滑渐变
- **精准游戏判定**：按 `games.txt` 手动名单 > `exclude.txt` 排除名单 > Steam 库扫描（自动跳过 Blender、OBS、Wallpaper Engine 等非游戏工具）的优先级判定；「全屏窗口也算游戏」默认关闭，开启后仅判定主屏真全屏（排除普通最大化窗口，兼容同进程浮层）；退出游戏需连续保持非游戏 3 秒才降回平时亮度（防抖）；本软件自己的面板/托盘菜单在前台时不改变判定
- **全局快捷键与游戏中记忆亮度**：支持 `Ctrl+Alt+↑` / `Ctrl+Alt+↓`（±5%）全局盲调亮度，在独占全屏游戏中不切窗即可实时调光；游戏中通过滑块、托盘滚轮或快捷键调光会自动同步保存为默认「游戏亮度」，下次切回任何游戏都保持该亮度
- 可爱风 420×676 自绘面板：状态、当前亮度、平时/游戏亮度、过渡时长（0~5s）、启用自动切换、开机自启动、全屏也算游戏、重新扫描；滑块支持鼠标捕获，拖出窗口不丢手
- **写入校验与唤醒恢复**：显示器写不进亮度（DDC/CI 未开/休眠/转接器不透传）时不再谎报成功，界面提示「该显示器可能不支持 DDC/CI」；支持息屏唤醒、休眠恢复与显示器热插拔后自动重建 DDC 句柄
- **即时响应**：`SetWinEventHook(EVENT_SYSTEM_FOREGROUND)` 监听前台切换，切到游戏立即调光；退出游戏经 3 秒防抖确认后再切回平时；2 秒轮询保留作兜底
- **误判自助排除**：`exclude.txt`（一行一个 exe 名，`#` 注释）可排除 Steam 误扫项及全屏软件，点面板「重新扫描」生效；托盘右键「编辑排除名单」可直接打开（不存在时写模板）。内置排除表已含浏览器/播放器/抖音/哔哩哔哩/云桌面/WPS/办公会议/Wallpaper Engine/常见截图与聊天软件等
- **托盘增强**：tooltip 显示状态和亮度（如「花花自动亮度宝贝 · 平时 5%」）；图标按状态换色（平时默认粉、游戏金色、暂停灰色）；托盘图标上滚轮即时 ±5% 调亮度；右键菜单（打开面板 / 编辑排除名单 / 退出）
- **开机自启动**：优先登记「登录时触发」的 Windows 计划任务（任务名 `AutoBrightness`，需一次 UAC 管理员确认），失败/取消时不动旧状态；兼容旧的 HKCU Run 键（切换成功会清掉旧值）
- **记住窗口位置与关机保护**：拖动结束后自动保存到 `config.json` 的 `window_pos`，下次启动回到原位（若位置已不在任何显示器内则自动居中）；系统关机/注销时自动保存位置并恢复初始亮度
- 点 X 隐藏到托盘；托盘左键打开面板；二次启动自动唤起已有面板（`--minimized` 静默退出），任务栏重启自动重建托盘图标；高 DPI（Per-Monitor V2）跨屏移动自动重排缩放、不裁切
- 配置 `config.json`、日志 `auto_brightness.log`（512KB×2 滚动）、`games.txt`、`exclude.txt` 优先存于 exe 同目录，目录不可写时统一回退至 `%LOCALAPPDATA%\AutoBrightness`

## 命令行

```
AutoBrightness.exe              启动窗口
AutoBrightness.exe --minimized  启动并缩到托盘（开机自启用）
AutoBrightness.exe --test       只读自检（含额外排除名单条数）
AutoBrightness.exe --set 30     设置主显示器亮度 30% 后退出
AutoBrightness.exe --dry        演练：每 2 秒打印判定，不改亮度
```

隐藏参数（供 UAC 提权助手调用）：`--task-install` / `--task-remove`。
测试/降级用环境变量：`AUTOBRIGHTNESS_NO_MUTEX=1` 跳过单实例互斥体，`AUTOBRIGHTNESS_NO_TRAY=1` 强制无托盘降级分支。

## 构建

需要 Rust（stable，x86_64-pc-windows-msvc）与 MSVC 链接器；`rc.exe`（Windows SDK）存在时自动把 `assets/icon.ico`、`icon_game.ico`、`icon_paused.ico` 嵌入 exe 资源（ID 1/2/3），找不到则运行时从 exe 同目录 `icon.ico` 回退。工程目录含中文也能正确嵌入（`rc.exe` 在 manifest 目录下用相对 ASCII 路径运行）。

```
cargo build --release
cargo test
```

产物：`target/release/AutoBrightness.exe`。依赖只有 `serde` / `serde_json`（配置 JSON）；Win32 / GDI+ / dxva2 均为原始 FFI 声明（`src/win.rs`、`src/gui.rs`），无其他运行时依赖。

## 模块

| 文件 | 职责 |
|---|---|
| `src/main.rs` | 入口、CLI（--test / --set / --dry / --task-install / --task-remove）、帮助 |
| `src/win.rs` | Win32 FFI 声明（user32/kernel32/gdi32/shell32/advapi32/dxva2）、宽字符、OEM 解码、控制台输出 |
| `src/config.rs` | 配置读写与校验、窗口位置、开机自启动（计划任务 + 旧 Run 键、UAC 提权助手） |
| `src/logger.rs` | 滚动日志、exe 目录 / `%LOCALAPPDATA%` 回退、`base_dir()` |
| `src/ddc.rs` | 显示器枚举、主显示器 DDC/CI 句柄、百分比换算、smoothstep 渐变 `transition()`、写入回读校验 |
| `src/game.rs` | 前台进程、全屏判定、Steam 库扫描、`games.txt`、`exclude.txt`、`detect_game()` |
| `src/runtime.rs` | `Shared` 共享状态、监控线程、手动亮度工作线程 |
| `src/gui.rs` | GDI+ 自绘画布、界面布局与交互、窗口过程、WinEventHook、托盘图标/提示/滚轮/菜单、GUI 启动流程 |
| `build.rs` | 调用 `rc.exe` 把三个状态图标编进 exe 资源 |
| `assets/icon.ico` | 应用图标 / 平时态托盘图标 |
| `assets/icon_game.ico` / `icon_paused.ico` | 游戏态（金色）/ 暂停态（灰色）托盘图标 |
| `assets/panda.rgba` | 熊猫头像圆贴纸（128×128 BGRA，由照片裁切，内嵌进 exe，绘制在窗口左下角） |
| `assets/bg_panda.rgba` | 窗口背景熊猫照片（420×676 BGRA 裁切，内嵌进 exe，绘制时叠半透明遮罩） |

## 已知说明

- 进程名读不到（如管理员进程）时保留 hwnd 做全屏兜底（全屏则算游戏）。
- 多屏切换已移除；`enumerate_displays` 仍用于 `--test` 展示与全屏/窗口位置判断。
- 首次从旧 Run 键切到计划任务：点面板「开机自启动」关 → 再开 → 弹一次 UAC 点「是」；之后关闭同样需要一次 UAC。
- 无管理员权限时 `--task-install` 会以退出码 1 结束并在日志写「计划任务 创建失败: 错误: 拒绝访问。」（UAC 流程由主程序发起）。

## License

[Apache-2.0](LICENSE)

> AI生成