# RattleUI 架构方案（v0.1 草案）

> 目标：用 Anthropic 的 Rattle（2026-12-17 开源的研究预览版）写 GUI 应用，并让“应用逻辑 → 界面树 → 协议字节”这一段能被 Rattle 证明。
> 状态：方案阶段。文中 Rattle 代码片段**还没有编译过**，只表达结构。

## 1. 决定架构的几个硬约束

这些都来自 Rattle 仓库的 README、`docs/GUIDE.md` 和 `library/`：

| 约束 | 对 GUI 的影响 |
|---|---|
| 只支持 **x86-64 Linux**，静态链接 musl，没有 glibc | 不能直接链 GTK / WebKit / AppKit。Apple Silicon 的 Mac 上不能原生运行 |
| **FFI 只当公理**：调用 C 时契约被当成公理，没有定理覆盖最终可执行文件；被外部代码回调的程序要 `proved = False` | 想保留“证明到机器码”，界面工具包就不能进程内链接，得放到**另一个进程** |
| std **不能启动子进程** | 由宿主（host）拉起 Rattle 应用，跟现在的 `main.rs` 一样 |
| 做 IO 的函数必须 `#[unconfined]`，这样的 `main` 承诺不了任何东西，只能加 `limited_to` 限制 | 分两层：纯函数核心（`#[total]`，带契约）加一层很薄的 IO 循环（限制只能读写 stdin/stdout） |
| 没有过程宏、没有 build script、没有包管理，也没有 `include_bytes!` | 没有 serde，要手写编解码；视图 DSL 只能用 `macro_rules!` 或 builder；字体等资源在运行时读文件 |
| std 里**没有 JSON**，库的大部分函数还没有功能契约 | 协议改成**定长头加二进制帧**，证明起来比 JSON 解析器容易得多；被证明的代码只用自己定义的类型和简单循环 |
| 系统调用有 `socket(AF_UNIX)`、`sendmsg/recvmsg`、`memfd_create`、`ftruncate`、`pwrite`、`epoll`、`timerfd`，**没有 `mmap`** | 以后可以用纯 Rattle 写一个 Wayland 客户端（shm 缓冲区用 memfd 加 pwrite 写像素，不 mmap），完全不走 FFI |

结论：**进程边界就是信任边界**。Rattle 侧零 FFI、全部可证；平台相关的渲染放在宿主进程里，靠校验和测试兜底。

## 2. 总体结构

```
┌──────────────── Rattle 应用进程（x86-64 Linux，静态二进制）────────────────┐
│  app      Model / Msg / update / view       #[total] + 应用自己的不变量       │
│  rui      Tree、Widget、diff/apply、layout   #[total]，定理：apply(o,diff(o,n))=n │
│  proto    帧编解码（RUIP v1）                #[total]，定理：decode(encode x)=x   │
│  rt       事件循环：读 fd0 → update → view → diff → 写 fd1   #[unconfined] + limited_to │
└──────────────────────────────▲─────────────┬──────────────────────────────┘
                     事件帧 (stdin)│             │补丁帧 (stdout)
┌──────────────────────────────┴─────────────▼──────────────────────────────┐
│ Host（不可信的输入要全部校验）                                              │
│  H1 WebView host：Rust + tao/wry，Linux/macOS/Windows，开发默认用这个       │
│  H2 Headless host：录制/回放、快照测试，跑 CI                               │
│  H3 Native host（远期）：纯 Rattle 的 Wayland 客户端 + 软件光栅，零 FFI      │
└────────────────────────────────────────────────────────────────────────────┘
```

stdin/stdout 只是字节管道，所以宿主和应用可以**跨机器**运行：
`rattle-ui ssh devbox /path/to/app` 在 Mac 上开窗口，应用跑在 x86 Linux 开发机上。Apple Silicon 不能原生跑 Rattle，这是主要的开发方式。

## 3. Rattle 侧分层

### 3.1 `proto`：RUIP v1 协议

- 帧格式：`u32 len | u8 kind | payload`，小端序。字符串是 `u32 len + UTF-8`。`len` 有上限（例如 1 MiB），节点数 ≤ 4096，深度 ≤ 32（沿用现在 `core.js`/`main.rs` 的限制）。
- 应用发给宿主：`Hello{version, caps}`、`Patch{revision, ops[]}`、`Full{revision, tree}`、`Command{...}`（标题、剪贴板等，以后加）。
- 宿主发给应用：`Ready{version, caps, viewport}`、`Event{revision, target_id, kind, data}`（click/input/key/resize/focus）、`Close`。
- 版本握手：双方交换 `version` 和 `caps`，按交集降级。
- 宿主保留 `--trace` 选项，把帧解成 JSON 打日志，方便人看。

可证的性质：
- `decode(encode(f)) = Some f`，并且 `encode` 的长度有上界。
- `decode` 对**任意**字节输入 `#[never_panics]`：格式不对就返回错误，不会崩溃。

### 3.2 `rui`：界面树、diff、布局

- `Node { id: u32, widget: Widget, children: Vec<Node> }`。`Widget` 是 enum，先做 `Column/Row{spacing}`、`Text`、`Button`、`Input`、`Checkbox`、`List`。
- **事件不用闭包**，按 id 路由：view 里写成 `button(id, "+", Msg::Inc)`，`rt` 维护一张 `id → Msg` 表。这样 `update` 能保持 `#[total]`，也好证明。
- diff/apply 从 `src/core.js` 移植过来。首个大定理：`valid o ∧ valid n → apply(o, diff(o, n)) = n`。`tests/core.test.js` 里 1000 轮随机测试检查的就是这个性质，这次要从测试变成证明。
- `valid` 的性质（id 唯一、深度和数量有界、叶子没有子节点）由 `view` 的 `ensures` 保证，宿主那边的校验只做纵深防御。
- 布局放在 M3：先做 flex 子集，在 Rattle 里算出绝对矩形，宿主只负责画。这一步是 H3 原生宿主的前提。

### 3.3 `app`：Elm 架构（TEA）

```rattle
// 示意，未编译
pub trait App {
    type Model; type Msg;
    fn init() -> Self::Model;
    fn update(m: Self::Model, msg: Self::Msg) -> Self::Model;   // #[total] + 不变量
    fn view(m: &Self::Model) -> rui::View<Self::Msg>;          // #[total], ensures valid
}
```

应用作者只写纯函数，并能证明自己的业务不变量。例如计数器：`0 ≤ count ≤ MAX`。

### 3.4 `rt`：事件循环

`main` 是 `#[unconfined]`，加 `limited_to`，只允许读 fd 0、写 fd 1（和 2）。这样**能证明这个 GUI 应用不碰文件、网络和其他进程**，算是证明出来的沙箱。阻塞读用 `stdin()` 加自己的帧缓冲，不用按行读。

## 4. Host 侧

| Host | 技术 | 用途 | 现状 |
|---|---|---|---|
| H1 WebView | Rust、tao 0.30、wry 0.47，渲染层 `ui.html` + `core.js` | 开发和日常使用，跨平台，中文输入法（IME）、无障碍都靠浏览器 | 原型已有，但目前每次整树替换，没接上 diff |
| H2 Headless | Rust（或 Python）跑同一套协议 | 回放事件序列、对比树快照、CI 门禁 | 现在只有 `tests/test_counter.py` |
| H3 Native | 纯 Rattle：Wayland socket + memfd/pwrite + 软件光栅 + 位图字体 | 一个静态二进制，界面也是证明过的；只能在 Linux 上跑 | 远期 spike |

H1 需要补上：
1. 协议换成 RUIP v1（帧解析、长度上限、超时；对方发坏数据就断开）。
2. `ui.html` 改成按补丁增量更新，接上 `core.js`；DOM 节点用 `id` 建索引。
3. `row` 组件补齐：现在 `core.js` 里有 `row`，`main.rs` 和 `ui.html` 里没有。
4. 支持跨机器启动：`rattle-ui ssh <host> <app>` 就是普通命令行，现有的子进程启动方式原样可用。

## 5. 仓库结构（建议）

```
rattle-ui/
  MODULE.bazel, BUILD.bazel     # Rattle 侧：仿照 rattle/tests/outside，local_path_override 指向 Rattle 源码
  rattle/
    proto/  rui/  rt/           # 各是一个 rattle_library，带 src/ specs/ proofs/
    examples/counter/ todo/     # rattle_binary
  host/                         # 现在根目录的 Cargo 工程挪到这里（H1、H2）
    src/main.rs  ui/ui.html  ui/core.js
  spec/RUIP.md                  # 协议规范，两侧都以它为准
  tests/                        # 协议回放用例，两侧共用
  docs/ARCHITECTURE.md ROADMAP.md
```

构建：Rattle 侧用 Bazel（Rattle 只支持 Bazel），宿主用 Cargo，两边互不依赖，只靠 `spec/RUIP.md` 和共用的回放用例对齐。

## 6. 里程碑

| 里程碑 | 内容 | 验收 |
|---|---|---|
| **M0 环境**（进行中） | 在 x86 Linux 开发机上自举 Rattle（4–6 小时）；Mac 上的宿主能编译 | `bazel run //tests/programs/cat` 通过；Mac 上 `cargo check` 通过 |
| **M1 第一个 Rattle 应用** | 用 Rattle 计数器替换 `counter.py`：先 `--unproved` 跑通，再开证明；同时把协议改成 RUIP v1 | Mac 上的窗口经 ssh 驱动开发机上的 Rattle 计数器；回放测试通过 |
| **M2 SDK 与核心定理** | `proto` 往返定理、`diff/apply` 定理、TEA 运行时；增加 Input、Checkbox、List；示例做一个 todo | 不靠 `proved = False` 也能 `bazel build` 通过；宿主切成增量补丁 |
| **M3 布局** | 在 Rattle 里实现 flex 子集；宿主只画矩形和文字 | 布局性质得到证明（子元素不越出父元素、不重叠） |
| **M4 原生宿主 spike** | 纯 Rattle 的 Wayland 客户端，位图字体（例如 Unifont，OFL 许可，覆盖中文） | 在 Linux 桌面上不依赖任何 C 库显示计数器 |
| **M5 打磨** | 主题、键盘焦点、IME（H1 直接用浏览器的；H3 要做 text-input-v3，难度高）、无障碍 | — |

## 7. 风险

- **Rattle 是研究预览**：官方不维护、不接受贡献、没做安全审计，已知存在漏洞。适合实验和展示，不能当生产依赖。版本要锁定在某个 commit。
- **构建成本高**：自举需要 4–6 小时、32 GiB 内存；完整测试需要 100 GB 磁盘。GitHub 托管的 CI 跑不了 Rattle 侧，需要自托管 runner，或者把编好的 `rattle` 工具链打成镜像缓存。
- **证明工作量**：编译器对部分安全代码还生成不了证明，大函数可能超过 AnTT 的步数上限。所以证明只覆盖 proto、diff 和应用不变量，其余部分先用 `--unproved` 开发。
- **栈和堆溢出**：契约排除不了，应用照样可能 abort。宿主要处理应用进程意外退出。
- **跨语言一致性**：宿主（Rust/JS）没有证明，靠协议回放用例和模糊测试（fuzz）对齐。
