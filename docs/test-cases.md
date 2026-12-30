# PastePaw-Rust 功能测试用例

> 覆盖范围：截至提交 `65824a8`（`feat(history): add pin/move menu actions, web-safe colors, and pill focus halo`）已开发的功能。  
> 目标平台：**Windows 11 26H2+** 与 **Ubuntu 26.04 + GNOME Wayland+**（`pastepaw-rust@local` 扩展，`ProtocolVersion == 1`，`metadata.json` 最小整数 `"version": 1` / `"version-name": "0.1.0"`）。  
> 版本策略：当前处于 `0.1.0` 全新开发阶段，尚无已发布版本，不考虑任何向后兼容性。  
> 数据目录：`~/.pastepaw-rust/history/`（包含 `default.jsonl`、`folders.json`、`folders/<folder_id>.jsonl`、`images/<md5>.png`）。

---

## 1. 测试说明与前置准备

### 1.1 状态图例

- **双平台**：Windows 11 26H2+ 与 Ubuntu 26.04+ GNOME Wayland 均需执行。
- **Win**：仅 Windows 11 26H2+。
- **Linux**：仅 Ubuntu 26.04+ GNOME Wayland。
- **自动**：仓库中已包含对应 `#[test]` 单元测试，可通过 `cargo test` 校验。

### 1.2 前置环境

- 准备至少 2 个外部应用用于复制/粘贴验证（如浏览器、代码编辑器、终端，以及截图工具或图片查看器）。
- 建议测试前备份并清空 `~/.pastepaw-rust/history/`，以隔离历史数据。
- 命令行启动（`cargo run` 或直接运行 Release 可执行文件）以便观察 `stderr` 日志及退出码。
- Linux 额外要求：已安装并启用 `pastepaw-rust@local` 扩展（`gnome-extensions info pastepaw-rust@local` 正常，必要时用 `journalctl -f /usr/bin/gnome-shell` 查看日志）。

### 1.3 当前版本暂未实现（不在验收范围内）

以下功能尚未开发完成，测试时出现占位或无响应属预期行为：

- **Clip** 内容编辑。
- 自动后台保存（当前仅支持托盘 **Save History** 手动落盘；图片 PNG 在捕获时立即写入磁盘）。
- 实际 AI 请求、OpenAI 兼容接口配置与持久化（右键 `AI Analyze` 仅打开占位覆盖层 `AiPanel`，`Settings` 为占位窗口，`ai_settings_modal.rs` 尚未接入入口）。
- 控制栏右侧 `more_horiz` 更多按钮点击交互。
- 富文本（HTML/RTF）、敏感剪贴板过滤策略、忽略应用列表、保留策略配置 UI、多主题切换、国际化（i18n）、自动更新。

---

## 2. 测试用例清单

### 2.1 启动、单实例与前置依赖检查

| 用例编号 | 平台 | 优先级 | 测试场景 | 前置条件 | 操作步骤 | 预期结果 |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| TC-STR-01 | 双平台 | P0 | 首次正常启动（空历史目录） | 无运行实例，无 `~/.pastepaw-rust/history/` | 启动程序 | 进程常驻且无错误日志；系统托盘出现图标；**不**自动弹出历史面板或设置窗口。 |
| TC-STR-02 | 双平台 | P0 | 显式退出生命周期（`QuitMode::Explicit`） | 程序已运行 | 1. 打开历史面板并关闭<br>2. 打开设置窗口并关闭<br>3. 点击托盘菜单 **Quit** | 前两步关闭窗口后进程仍在后台运行且托盘图标保留；仅点击 **Quit** 后进程退出（退出码 `0`）并释放全局热键（Linux 下 `release()` 为 no-op）。 |
| TC-STR-03 | 双平台 | P0 | 单实例重复启动提示 | 实例 A 已运行 | 再次启动实例 B（可混测 debug 与 release 构建） | 实例 B 不创建新托盘或热键，弹出标题为 `PastePaw`、内容为 `PastePaw is already running` 的独立提示窗（Win 提示 `Win+V`，Linux 提示 `Super+V`）；点击 `OK` 或按 `Enter` / `Esc` 关闭窗口后实例 B 以退出码 `0` 退出。 |
| TC-STR-04 | Linux | P1 | 单实例锁初始化失败（`XDG_RUNTIME_DIR` 异常） | 无运行实例 | 以 `XDG_RUNTIME_DIR=""` 启动程序 | 弹出错误提示窗 `Unable to start PastePaw`（详情含 `XDG_RUNTIME_DIR` 错误信息），确认关闭后进程以退出码 `1` 退出，不进入托盘。 |
| TC-STR-05 | Linux | P0 | GNOME Shell 扩展缺失/未启用 | 无运行实例，禁用 `pastepaw-rust@local` | 启动程序 | 启动失败，弹出 `GNOME Shell helper required` 错误窗并提示启用 `pastepaw-rust@local`，确认后退出码为 `1`；不回退至 GPUI 剪贴板。 |
| TC-STR-06 | Linux | P1 | GNOME Shell 扩展协议版本不匹配 | 扩展 `ProtocolVersion != 1` 或缺少该属性 | 启动程序 | 弹出 `GNOME Shell helper required` 错误窗（提示 outdated 或 protocol mismatch），确认后退出码为 `1`。 |
| TC-STR-07 | 双平台 | P1 | 历史目录打开失败 | 将 `~/.pastepaw-rust/history/default.jsonl` 替换为一个同名目录（或无读权限文件） | 启动程序 | 弹出 `Unable to load clipboard history` 错误窗并附带具体 IO 错误信息，确认关闭后以退出码 `1` 退出。 |
| TC-STR-08 | Linux | P2 | 独立提示窗标题栏拖拽与关闭 | 触发任意启动提示窗（如 TC-STR-03） | 拖拽提示窗顶部 CSD 标题栏并点击右上角关闭按钮 | 可正常拖动；顶部显示应用图标与标题；不会被底部停靠扩展强行拉至屏幕底部；关闭后正常退出。 |

### 2.2 系统托盘与外观适配

| 用例编号 | 平台 | 优先级 | 测试场景 | 前置条件 | 操作步骤 | 预期结果 |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| TC-TRY-01 | 双平台 | P0 | 单击/右键弹出托盘菜单 | 程序已运行 | 左键单击或右键单击托盘图标 | 菜单依次显示：`PastePaw v0.1.0`（禁用不可点）、`History Panel`、`Save History`、`Settings`、分隔线、`Quit`（不含 `Repair Hotkey`）。 |
| TC-TRY-02 | 双平台 | P0 | 双击托盘图标打开设置 | 程序已运行 | 左键双击托盘图标 | 打开 `PastePaw Settings` 窗口；再次双击仅聚焦已有窗口，不重复打开。 |
| TC-TRY-03 | 双平台 | P1 | 托盘 `History Panel` 切换开关 | 程序已运行 | 点击 `History Panel` 一次，再点击一次 | 第一次在底部打开历史面板并聚焦；第二次关闭面板并尝试恢复此前窗口焦点。 |
| TC-TRY-04 | 双平台 | P1 | 托盘图标随系统浅/深色主题切换 | 程序已运行 | 在系统设置中切换深色 ↔ 浅色主题（Win 任务栏主题 / Linux portal color-scheme） | 跟随主题时，浅色主题显示浅色（白色爪印）`tray_white.png`；深色主题显示深色爪印 `tray.png`；实时刷新无需重启。 |
| TC-TRY-05 | Win | P1 | Explorer 重启后托盘自动恢复 | 程序已运行 | 结束并重启 `explorer.exe` | 收到 `TaskbarCreated` 后托盘图标自动重新出现，菜单各项功能正常。 |

### 2.3 全局热键与面板窗口形态

| 用例编号 | 平台 | 优先级 | 测试场景 | 前置条件 | 操作步骤 | 预期结果 |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| TC-HK-01 | 双平台 | P0 | 启动自动注册全局热键并切换面板 | 程序已运行，焦点在编辑器中 | 按 `Win+V`（Win）/ `Super+V`（Linux），再按一次 | 第一次在活动/鼠标所在显示器底部弹出历史面板并获得键盘焦点；第二次关闭面板并将焦点恢复至编辑器。 |
| TC-HK-02 | 双平台 | P1 | 长按热键忽略自动重复 | 程序已运行 | 长按 `Win+V` / `Super+V` 约 2 秒 | 仅触发一次打开/关闭切换，不会连续闪烁（`MOD_NOREPEAT` / `IGNORE_AUTOREPEAT`）。 |
| TC-HK-03 | 双平台 | P1 | 面板失焦自动关闭 | 历史面板已打开 | 点击面板外任意其他窗口 | 历史面板自动关闭，进程继续驻留托盘。 |
| TC-HK-04 | 双平台 | P1 | 面板位置、尺寸与多屏跟随 | 双屏/多屏环境 | 将鼠标或活动窗口移至副屏，按热键打开面板 | 面板紧贴目标显示器工作区底部，高度 `282px`，全宽铺满工作区，背景不透明，顶部有 `1px` 细边框。 |
| TC-HK-05 | Linux | P1 | 面板不污染 Dock / Overview / Alt+Tab | 历史面板已打开 | 检查 GNOME Dock、`Alt+Tab` 切换器及 Overview 活动视图 | 历史面板不出现在 Dock、Alt+Tab 列表及 Overview 缩略图中。 |
| TC-HK-06 | Win | P1 | `Win+V` 被系统占用时自动接管流程 | 首次运行或 `EnableClipboardHistory = 1` 且 `DisabledHotkeys` 不含 `V` | 启动程序或点击 **设置 → 快捷键** 的修复图标 | 注册表写入 `DisabledHotkeys += "V"` 及 `EnableClipboardHistory = 0`；弹窗询问是否重启 `explorer.exe`；选择“是”后等待重启并成功接管 `Win+V`，设置页状态更新为 `● 已绑定`。 |
| TC-HK-07 | Win | P2 | `Win+V` 被第三方程序占用警告 | 另一程序占用 `Win+V` 且注册表已禁用系统 `Win+V` | 启动程序，随后打开设置页点击修复图标 | 启动时弹出英文警告提示关闭冲突程序并前往 `Settings -> Hotkey` 点击修复（自动期间仅提示一次）；从设置页触发修复时不弹多余警告框，仅通过按键下方状态显示 `● 未绑定/被占用`。 |
| TC-HK-08 | Linux | P1 | `Super+V` 抢占与设置页修复/状态检测 | 某个 GNOME 系统快捷键或自定义快捷键绑定了 `<Super>v` | 启动程序或点击 **设置 → 快捷键** 的修复图标 | 调用 `RegisterHotkey("<Super>v", true)` 移除 5 个标准 schema 及 `custom-keybindings` 中的 `<Super>v` 冲突并接管热键；打开设置页调用 `GetHotkeyStatus` 并实时监听 `HotkeyStatusChanged` 更新状态（`已绑定` / `检测中` / `修复中` / `未绑定/被占用` / `绑定失败`）。 |

### 2.4 系统剪贴板捕获与 Self-Paste 抑制

| 用例编号 | 平台 | 优先级 | 测试场景 | 前置条件 | 操作步骤 | 预期结果 |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| TC-CAP-01 | 双平台 | P0 | 启动忽略已有剪贴板内容 | 启动前先复制文本 `BEFORE_START` | 启动程序并打开历史面板 | `Default` 列表中**不包含** `BEFORE_START`。 |
| TC-CAP-02 | 双平台 | P0 | 实时捕获纯文本并保留原始格式 | 程序已运行，打开历史面板 | 在编辑器中复制含前导缩进与换行的文本 `"  fn main() {\n}\n"` | 面板实时刷新出现新卡片；原始内容缩进与换行原样保留；卡片头部显示归一化后的来源应用名（去除 `.exe` / `.desktop` 后缀）。 |
| TC-CAP-03 | 双平台 | P0 | 过滤空字符串与纯空白文本 | 程序已运行 | 依次复制 `"   "`、`"\t\r\n  "` | 不新增任何卡片。 |
| TC-CAP-04 | 双平台 | P0 | 捕获 PNG 图片并立即落盘 | 程序已运行 | 使用截图工具或浏览器复制一张图片（< 20 MiB） | 面板出现图片卡片，页脚显示 `Image (<KB>KB)`；**无需点击 `Save History`**，`~/.pastepaw-rust/history/images/<md5>.png` 已存在于磁盘；但此时 `default.jsonl` 尚未因该次捕获而重写。 |
| TC-CAP-05 | Win | P1 | 捕获 `CF_DIB` / `CF_DIBV5` 图片 | 程序已运行 | 从仅写入 DIB/DIBV5 的应用（如部分画图/截图工具）复制位图 | 自动解码并编码为合法 PNG 写入 `images/<md5>.png` 并正常预览（32bpp 全零 alpha 应正常显示为不透明）。 |
| TC-CAP-06 | 双平台 | P1 | 捕获文件 URI 并遵循优先级 | 程序已运行 | 1. 在文件管理器复制 1~2 个文件（含中文/空格文件名）<br>2. 复制同时包含图片与文本的数据 | 1. 捕获为 `file://` / `file:///` URI（Windows 路径 percent-encoded），多文件按换行分隔。<br>2. 优先级严格为 `Image > file:// URI > plain text`（Linux 文本 MIME 优先 `text/plain;charset=utf-8`）。 |
| TC-CAP-07 | 双平台 | P1 | 超过大小上限被忽略 | 程序已运行 | 分别复制 > `2 MiB` 的纯文本、> `20 MiB` 的 PNG 图片 | 均被忽略不入库，`stderr` 打印超限提示日志。 |
| TC-CAP-08 | 双平台 | P0 | `Default` 内按 MD5 去重与更新时间戳 | `Default` 中已有 `A`、`B`（`B` 最新） | 再次在外部应用复制 `A`（可换用不同来源应用） | 不产生重复卡片；原 `A` 的 `id` 与置顶状态保持不变，但 `created_at` 更新至最新并排到未置顶区最前，`source_app` 更新为新来源应用。 |
| TC-CAP-09 | 双平台 | P1 | `Default` 1,000 条上限与置顶免淘汰 | 通过脚本或测试数据向 `Default` 插入 1 条置顶 + 1,001 条未置顶剪贴板 | 观察 `Default` 条数及内容 | 置顶条目保留；最旧未置顶条目被淘汰；总计 `1,001` 条（1 置顶 + 1,000 未置顶）。 |
| TC-CAP-10 | 双平台 | P0 | **Self-Paste** 抑制（粘贴/复制按钮） | `Default` 中已有较旧条目 `A`、最新条目 `B` | 点击 `A` 的复制按钮、右键 `Copy` 或左键粘贴 `A` | 系统剪贴板内容变为 `A`；历史列表中**不新增**条目，且 `A` 的位置**不上移**（时间戳不刷新）。 |
| TC-CAP-11 | 双平台 | P1 | 搜索/文件夹 `TextInput` 复制剪切抑制 | 打开历史面板搜索栏或文件夹输入框 | 在输入框中选中文本执行 `Ctrl+C` / `Ctrl+X` | 剪贴板写入成功，但历史列表中不产生新条目。 |
| TC-CAP-12 | Linux | P0 | 全链路剪贴板走 `ShellHelper` | Ubuntu GNOME Wayland 运行中 | 在 `TextInput` 内执行 `Ctrl+C` / `Ctrl+X` / `Ctrl+V`，以及复制/粘贴图片与文本 | 读写均经由 `org.pastepaw.ShellHelper.Clipboard`（`owner_client == "pastepaw-rust"`），无 GPUI clipboard 回退；若扩展运行中重启/断连，日志报错且应用不崩溃。 |

### 2.5 历史面板 UI 展示、排序与导航

| 用例编号 | 平台 | 优先级 | 测试场景 | 前置条件 | 操作步骤 | 预期结果 |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| TC-UI-01 | 双平台 | P0 | 文本/图片卡片预览与页脚 | 含长文本（>300 字符）和图片卡片 | 打开历史面板查看 | 文本卡片使用等宽字体最多预览前 `300` 字符，页脚显示 `Text (<实际总字符数> chars)`；图片卡片 `Contain` 缩放预览，页脚显示 `Image (<KB>KB)`；若外部 PNG 被手动删除则显示 `Image` 占位文本。 |
| TC-UI-02 | 双平台 | P1 | 卡片头部配色、对比度与图标映射 | 捕获来自 Chrome、WinC、VSCode、Terminal、无来源应用的剪贴板 | 查看卡片头部 | `source_app` 大小写/首尾空格不同但归一化一致时颜色相同；`chrome` 与 `winc` 颜色不同；浅底自动用深字、深底自动用白字；空来源显示 `CLIPBOARD`；各类来源映射正确 Material Symbols 图标（未知回退 `Generic`）。 |
| TC-UI-03 | 双平台 | P0 | 置顶排序规则 | 依次创建 `old`、`mid`、`new`，先置顶 `new` 再置顶 `old` | 查看列表顺序，再取消置顶 `old` | 置顶后顺序为：`old`（最近置顶）、`new`、`mid`；取消置顶 `old` 后恢复原 `created_at` 排序：`new`、`mid`、`old`；置顶卡片为浅琥珀底 `#fffbeb`、琥珀边框并带 `keep` 图标。 |
| TC-UI-04 | 双平台 | P0 | 键盘左右导航与边界不循环 | 列表卡片数量超过单屏宽度（如 10+ 张） | 按 `Right` 至最后一张后再按 `Right`；按 `Left` 至第一张后再按 `Left` | 选中边框随按键移动并自动将选中卡片水平滚动到可视区域；首尾边界不循环回绕。 |
| TC-UI-05 | 双平台 | P1 | 鼠标滚轮水平滚动与触控板滑动 | 列表溢出水平宽度 | 垂直滚动鼠标滚轮；使用触控板水平双指滑动 | 垂直滚轮平滑转化为水平滚动卡片条；触控板水平手势保持原生水平滚动；若右键菜单正打开，滚动会关闭菜单。 |
| TC-UI-06 | 双平台 | P1 | 空状态与错误提示文案 | 分别切换到空 `Default`、空 `Folder`、无匹配搜索结果、损坏不可读的 `Folder` | 查看列表区 | 依次显示：<br>- `No clips yet`<br>- `No clips in this folder`<br>- `No matching clips`<br>- `Failed to load folder` |
| TC-UI-07 | 双平台 | P0 | `Esc` 分层关闭优先级 | 按需叠加打开面板、AI 覆盖层、搜索栏、文件夹输入框、右键菜单 | 连续多次按 `Esc` | 关闭顺序严格为：右键菜单 → 文件夹新建/重命名输入框 → 搜索栏（并清空查询词）→ AI 覆盖层 → 关闭历史面板并恢复焦点。 |

### 2.6 复制与自动粘贴（Paste Method）

| 用例编号 | 平台 | 优先级 | 测试场景 | 前置条件 | 操作步骤 | 预期结果 |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| TC-PST-01 | 双平台 | P0 | 卡片头部复制按钮与 1s 对勾反馈 | 历史面板已打开 | 悬停卡片右上角出现复制图标，点击之 | 剪贴板写入该条内容，**面板保持打开**；图标变为对勾约 `1s` 后恢复复制图标；1s 内改点另一张卡片复制时，旧计时器不会提前清除新卡片的对勾状态。 |
| TC-PST-02 | 双平台 | P0 | 左键点击卡片自动粘贴（普通应用） | 焦点在文本编辑器/浏览器输入框 | 热键打开面板，左键点击文本或图片卡片 | 写入剪贴板、面板关闭、焦点恢复到原应用，并自动注入 `Shift+Insert` 完成粘贴。 |
| TC-PST-03 | 双平台 | P0 | 键盘 `Enter` 自动粘贴选中卡片 | 焦点在编辑器 | 热键打开面板，用 `Left`/`Right` 选定卡片后按 `Enter` | 与左键点击一致：写入剪贴板、关闭面板、恢复焦点并自动粘贴。 |
| TC-PST-04 | Linux | P0 | 终端类窗口自动切换 `Ctrl+Shift+V` | 焦点在 GNOME Terminal / Kitty / Alacritty 等终端 | 热键打开面板，点击文本卡片 | `ShellHelper.Input.SendPaste("auto", 40)` 自动使用 `Ctrl+Shift+V` 完成粘贴，而非打印乱码转义序列。 |
| TC-PST-05 | 双平台 | P1 | 右键菜单或 AI 覆盖层打开时屏蔽误粘贴 | 右键菜单或 AI 覆盖层已打开 | 1. 菜单打开时左键点击卡片<br>2. 按 `Left` / `Right` / `Enter` | 1. 先关闭右键菜单，**不**触发粘贴。<br>2. 方向键与回车不移动卡片选择、不触发粘贴。 |

### 2.7 剪贴板右键菜单与操作

| 用例编号 | 平台 | 优先级 | 测试场景 | 前置条件 | 操作步骤 | 预期结果 |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| TC-MNU-01 | 双平台 | P0 | 右键菜单基础项与禁用态 | 存在文本与图片卡片；测试有/无自定义 `Folder` 两种情况 | 分别右键文本卡片与图片卡片 | 菜单显示 `Copy`、`Pin`/`Unpin`、`Move to`、`AI Analyze`、`Delete`；无自定义文件夹时 `Move to` 禁用；图片卡片 `AI Analyze` 禁用；悬停其它主项自动收起已展开子菜单。 |
| TC-MNU-02 | 双平台 | P0 | `Move to` 移动到自定义 `Folder` 及去重 | 存在自定义 `Folder` `Notes`，`Default` 中有文本 `X` | 1. 右键 `X` → `Move to` → `Notes`<br>2. 在 `Default` 再次复制 `X`，再次移动到 `Notes` | 1. `X` 从 `Default` 移除并出现在 `Notes`；面板选中自动落到相邻卡片。<br>2. `Notes` 内不产生重复条目，保留原 `id` 并更新 `created_at`。 |
| TC-MNU-03 | 双平台 | P1 | `Move to` 菜单边界翻转与超长滚动 | 创建 15+ 个自定义 `Folder`；在面板最右侧卡片上右键 | 打开 `Move to` 子菜单 | 主菜单钳制在 `8px` 边距内；右侧空间不足时子菜单自动向左翻转；条目超出面板高度时子菜单支持垂直滚动。 |
| TC-MNU-04 | 双平台 | P0 | `Delete` 删除卡片 | 当前分区含文本及图片卡片 | 右键卡片 → `Delete` | 卡片立即从内存列表移除，选中自动移至相邻项（删空则选中为 `None`）；图片 PNG 暂不立即从磁盘删除（待 `Save History` 清理）。 |
| TC-MNU-05 | 双平台 | P1 | `AI Analyze` 预设子菜单打开占位层 | 右键文本卡片 | 展开 `AI Analyze`，分别点击 `Explain` / `Translate` / `More` | 弹出覆盖层 `AiPanel`，标题分别为 `Ask AI: Explain` / `Ask AI: Translate` / `Ask AI`，正文显示 `Enter a question or pick a quick prompt.`；点右上角 `X` 或按 `Esc` 可关闭。 |
| TC-MNU-06 | 双平台 | P2 | 点击遮罩关闭菜单 | 右键菜单已打开 | 在面板内菜单外任意位置左键或右键单击 | 菜单关闭且不误触发下方卡片点击粘贴。 |

### 2.8 分区与自定义 `Folder` 管理

| 用例编号 | 平台 | 优先级 | 测试场景 | 前置条件 | 操作步骤 | 预期结果 |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| TC-FLD-01 | 双平台 | P0 | 创建自定义 `Folder`（正常与空名校验） | 历史面板已打开 | 1. 点击 `+` 按钮，输入 `  Work  ` 并按 `Enter`（或点对勾）<br>2. 再次点 `+`，输入纯空格按 `Enter` | 1. 创建名为 `Work` 的彩色胶囊（颜色按名称哈希确定），自动清空输入框。<br>2. 纯空格不创建任何文件夹。 |
| TC-FLD-02 | 双平台 | P0 | 切换分区与聚焦光晕 | 存在 `Default` 与多个自定义 `Folder` | 点击不同分区胶囊（在打开搜索栏状态下也测一次） | 选中胶囊显示白色渐变聚焦光晕与粗白边框；搜索栏自动关闭并清空查询；滚动条与选中项重置。 |
| TC-FLD-03 | 双平台 | P0 | 重启后 `Folder` 延迟加载 | 已有保存过内容的 `Folder` `Work` | 重启应用并打开面板，观察 `Work` 胶囊，再点击它 | 首次打开时 `Work` 胶囊**不显示**数字计数（尚未加载 `<id>.jsonl`）；点击切换到 `Work` 后触发加载并显示实际条数。 |
| TC-FLD-04 | 双平台 | P0 | 右键自定义 `Folder` 重命名（`Default` 不可右键） | 存在未加载的 `Work` | 1. 右键 `Default` 胶囊<br>2. 右键 `Work` → `Rename`，改名为 `Projects` 并确认 | 1. `Default` 不弹菜单。<br>2. 输入框预填并全选 `Work`；确认后胶囊名称变为 `Projects`，且原 JSONL 文件名不改变、未加载文件夹仍保持未加载状态。 |
| TC-FLD-05 | 双平台 | P0 | 右键删除当前所在 `Folder` | 当前位于 `Projects`，且该文件夹已保存过文件 | 右键 `Projects` → `Delete` | 胶囊立即消失并自动切回 `Default`；磁盘上的 `<folder_id>.jsonl` 在点击托盘 `Save History` **之前仍然存在**。 |
| TC-FLD-06 | 双平台 | P1 | 跨分区不重复去重 & `Folder` 无上限 | `Work` 中已有 `api-key` | 在外部再次复制 `api-key` | `Default` 中新增一条 `api-key`，与 `Work` 互不影响；向 `Folder` 移入超过 1,000 条未置顶内容不会触发自动淘汰。 |

### 2.9 单分区搜索与 `TextInput` 编辑

| 用例编号 | 平台 | 优先级 | 测试场景 | 前置条件 | 操作步骤 | 预期结果 |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| TC-SRC-01 | 双平台 | P0 | 打开搜索与实时单分区过滤 | `Default` 含 `apple`，`Work` 含 `banana` | 位于 `Default` 时按 `Ctrl+F`（或点搜索图标），输入 `banana` 再改为 `  APPLE  ` | `banana` 无匹配（不跨分区检索）；`  APPLE  ` 去除外层空格、大小写不敏感匹配 `apple`；已打开搜索栏时再按 `Ctrl+F` 会全选现有文本。 |
| TC-SRC-02 | 双平台 | P1 | 词组字面匹配与有界模糊回退 | 存在 `fresh apple pie recipe`、`apple and green pie`、`PastePaw clipboard tool` 及长散乱字符文本 | 依次搜索：`apple pie`、`ppaw`、`zzqxj_nomatch` | `apple pie` 仅命中 `fresh apple pie recipe`（连续字面短语）；`ppaw` 回退有界子序列命中 `PastePaw clipboard tool`；长文本散乱字母不误命中。 |
| TC-SRC-03 | 双平台 | P1 | 同时匹配 `source_app` 与结果排序 | 存在来源为 `Chrome`、内容不含 `chrome` 的剪贴板，以及置顶且内容含 `chrome` 的剪贴板 | 搜索 `chrome` | 两者均命中；排序遵循置顶优先，其次分数高（内容匹配优于来源匹配、词首加分），再按 `pinned_at DESC, created_at DESC`。 |
| TC-SRC-04 | 双平台 | P0 | `TextInput` 中文 IME 输入 | 打开搜索栏或新建文件夹输入框，切换中文输入法 | 输入拼音进行候选词选择、方向键移动光标、`Backspace` 删拼音、确认上屏 | 组合态文本带下划线；组合期间 `Enter`/`Esc`/`Backspace`/`Delete`/`Left`/`Right` 均由输入法处理，不误关闭搜索栏或提交空值。 |
| TC-SRC-05 | 双平台 | P1 | `TextInput` 快捷键与多行粘贴清洗 | 打开搜索栏 | 测试 `Ctrl+A`、`Shift+Left/Right`、`Home`/`End`、鼠标拖拽选区、粘贴含 `\r\n` 的多行文本 | 选区与光标行为正常；多行换行符被替换为单个空格，保持单行显示。 |

### 2.10 JSONL 持久化、手动保存与孤儿 PNG 清理

| 用例编号 | 平台 | 优先级 | 测试场景 | 前置条件 | 操作步骤 | 预期结果 |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| TC-PER-01 | 双平台 | P0 | 手动保存前不重写 JSONL，点击 `Save History` 后原子落盘 | 进行新增文本、置顶、移动、建文件夹、重命名、删文件夹等操作 | 1. 操作后、保存前检查 `~/.pastepaw-rust/history/`<br>2. 点击托盘 **Save History** 并观察 `stderr` | 1. `default.jsonl`、`folders.json` 未变更，待删文件夹 `.jsonl` 仍在。<br>2. 点击后生成/原子更新对应 JSONL 和 `folders.json`，删除待删文件夹 `.jsonl`；`stderr` 打印 `saved history (default=..., folders_saved=..., folders_deleted=..., meta=..., images_deleted=...)`。 |
| TC-PER-02 | 双平台 | P0 | 重启恢复已保存状态，丢弃未保存变更 | 1. 做一批操作后执行 **Save History**<br>2. 再新增一条文本 `UNSAVED` 不保存直接 **Quit** 并重启 | 查看历史列表 | 已保存数据与文件夹完整恢复；`UNSAVED` 不存在。 |
| TC-PER-03 | 双平台 | P0 | 跨未加载 `Folder` 的孤儿 PNG 安全清理 | 同一 PNG 同时存在于 `Default` 与 `Images` 文件夹并已保存 | 1. 重启（不点击 `Images` 文件夹，保持未加载）<br>2. 删除 `Default` 中该图片并 **Save History**<br>3. 再删除未加载的 `Images` 文件夹并 **Save History** | 第 2 步 `images_deleted=0`，PNG 文件**保留**（通过字节扫描未加载 `.jsonl` 保护引用）；第 3 步 `folders_deleted=1, images_deleted=1`，PNG 文件被安全删除。 |
| TC-PER-04 | 双平台 | P1 | 损坏 JSONL / 非法 UTF-8 / 旧版置顶字段容错 | 手动在 `default.jsonl` 中插入 `{bad json`、一条缺少 `pinned_at` 但 `pinned: true` 的旧记录及一条合法新记录 | 启动程序并查看 `stderr` 与面板 | 损坏行被跳过并打印告警日志；其余合法记录与旧格式置顶记录正常加载显示。 |
| TC-PER-05 | 双平台 | P2 | `folders.json` 损坏容错 | 将 `folders.json` 内容改为 `{invalid` | 启动程序 | 记录错误日志至 `stderr`，按空文件夹列表正常启动而不崩溃。 |

### 2.11 设置窗口与打包/卸载验证

| 用例编号 | 平台 | 优先级 | 测试场景 | 前置条件 | 操作步骤 | 预期结果 |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| TC-SET-01 | 双平台 | P1 | 设置窗口单例与外观 | 程序已运行 | 通过托盘菜单 `Settings` 打开窗口；再次点击 `Settings` | 居中打开 `520×360` 不可缩放窗口，显示 `PastePaw Settings` 与占位文案；Win 使用原生标题栏与资源 ID `1` 图标；Linux 使用 CSD 标题栏（带应用图标、标题、可拖拽、关闭按钮）；多次点击仅激活已有窗口。 |
| TC-PKG-01 | Win | P1 | 安装包卸载恢复系统 `Win+V` | 使用 `pastepaw-rust.iss` 安装包安装并接管过 `Win+V` | 运行卸载程序 | 卸载后注册表 `DisabledHotkeys` 中 `V`/`v` 被移除（若结果为空则删除该值），`EnableClipboardHistory` 恢复为 `1`。 |
| TC-PKG-02 | Linux | P1 | `.deb` 包资源与桌面入口检查 | 使用 `package-ubuntu.sh` 安装生成的 `.deb` 包 | 检查 `/usr/bin/pastepaw-rust`、`/usr/share/applications/pastepaw-rust*.desktop`、`/usr/share/icons/hicolor/*/apps/pastepaw-rust.png` 及 `/usr/share/gnome-shell/extensions/pastepaw-rust@local/` | 文件齐全且权限正确；`pastepaw-rust.desktop` 正常展示，`pastepaw-rust-settings.desktop` 设置为 `NoDisplay=true`。 |

---

## 3. 已有自动化单元测试（`cargo test`）

当前仓库包含 **35 个** `#[test]` 单元测试，可直接执行 `cargo test` 验证核心逻辑：

| 模块文件 | 用例数 | 测试函数 |
| :--- | :---: | :--- |
| `src/core.rs` | 7 | `default_dedups_and_evicts_only_unpinned_past_cap`<br>`folders_lazy_load_and_manual_save_defers_deletion`<br>`move_into_folder_dedups_by_content_hash`<br>`image_writes_immediately_and_orphan_cleanup_respects_unloaded_folders`<br>`search_trims_matches_literal_phrases_and_bounds_subsequence`<br>`pinned_clips_order_by_most_recently_pinned_first`<br>`corrupted_jsonl_lines_are_skipped_on_load` |
| `src/core/clipboard.rs` | 9 | `select_capture_mime_follows_image_uri_text_priority`<br>`select_text_read_mime_prefers_utf8_plain_text`<br>`write_image_png_rejects_empty_and_oversized_payloads`<br>`filter_text_ignores_blank_and_preserves_indentation`<br>`parse_uri_list_filters_comments_and_joins_uris`<br>`path_to_file_uri_handles_drive_unc_and_unicode`<br>`normalize_source_app_strips_platform_suffixes`<br>`self_write_suppression_is_one_shot`<br>`decode_dib_to_png_converts_bottom_up_24bpp_and_32bpp` |
| `src/ui/history/clip_list.rs` | 2 | `clamped_selection_index_stops_at_boundaries`<br>`selection_after_removal_picks_neighbor_or_none` |
| `src/ui/history/context_menu.rs` | 4 | `menu_clamps_inside_bottom_right_viewport_and_flips_submenu_left`<br>`submenu_opens_right_when_space_allows_and_stays_flush`<br>`move_submenu_uses_wider_width_aligns_to_move_row_and_clamps_height`<br>`menu_clamps_top_left_margin` |
| `src/ui/hotkey.rs` | 1 | `disabled_hotkeys_appends_missing_v_and_preserves_existing` |
| `src/ui/shared/icons.rs` | 1 | `app_icon_matches_known_keywords_and_falls_back_to_generic` |
| `src/ui/shared/theme.rs` | 3 | `web_safe_palette_has_216_unique_entries`<br>`app_header_colors_separate_chrome_and_winc_and_ignore_case`<br>`light_background_check_distinguishes_dark_and_bright_headers` |
| `src/ui/single_instance.rs` | 2 | `already_running_notice_includes_platform_hotkey`<br>`lock_failed_notice_preserves_error_detail` |
| `src/ui/single_instance/linux.rs` | 2 | `lock_rejects_second_holder_and_releases_on_drop`<br>`lock_reports_failure_for_missing_parent_directory` |
| `src/ui/tray.rs` | 2 | `menu_ids_map_to_expected_events`<br>`dark_panel_uses_white_tray_icon` |
| `src/ui/window_shell.rs` | 2 | `linux_bottom_dock_bounds_anchors_to_display_bottom`<br>`windows_bottom_dock_bounds_anchors_to_work_area_bottom` |
