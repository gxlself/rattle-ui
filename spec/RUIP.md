# RUIP v1：RattleUI 线协议（草案）

应用进程和宿主进程之间的唯一接口。应用从 fd 0 读、往 fd 1 写，两个方向都是连续的帧。
本文是两侧实现的唯一依据；`tests/conformance/` 里的用例是它的可执行版本。

状态：草案，尚未有实现。定稿前字段可能调整，调整时改版本号。

## 1. 基本编码

所有整数小端序。没有对齐和填充。

| 记法 | 编码 |
|---|---|
| `u8` `u16` `u32` `u64` | 定长无符号整数 |
| `bool` | `u8`，只能是 0 或 1，其他值是协议错误 |
| `bytes` | `u32` 长度 n，后跟 n 个字节 |
| `text` | 同 `bytes`，内容必须是合法 UTF-8。**宿主负责校验**；应用把它当字节串处理 |
| `list<T>` | `u32` 个数，后跟各项 |

**帧**：

```
u32 len      # kind 加 payload 的字节数，1 ≤ len ≤ 1 048 576
u8  kind
…   payload  # len - 1 字节，必须被恰好消费完
```

载荷没读完或读过头都是协议错误。未知的 `kind` 是协议错误（不跳过），新增帧类型要升版本号。

## 2. 限制

| 项 | 上限 |
|---|---|
| 单帧 `len` | 1 MiB |
| 一棵树的节点数 | 4096 |
| 树深度（根为 0） | 32 |
| 单个 `text` / `bytes` | 65 536 字节（`Reply.body` 除外，受帧长限制） |
| 一个 `Patch` 的操作数 | 4096 |
| 宿主已发出但未被确认的输入帧 | 1024，超过后宿主暂停发送可合并的帧（见 6.3） |

超过任一上限都是协议错误。

这些上限互相不蕴含：4096 个节点各带 64 KiB 文本远超 1 MiB 的帧长，而输入框的内容来自用户。所以应用在编码渲染帧时必须检查总长度；编码结果超过帧长上限时，应用不发这个渲染帧，改发 `Bye(4)` 并以退出码 4 结束。节点数和深度两项则由 `view` 的后置条件静态保证，不需要运行时检查。

## 3. 生命周期

```
宿主启动应用
   宿主 → Ready
   应用 → Hello，然后 Full(ack = 0)          # 握手完成，进入运行态
   循环：
      宿主 → 一个输入帧（seq = 上一个 + 1）
      应用 → 零个或多个 Command / Log，然后恰好一个 Full 或 Patch(ack = seq)
   结束：
      宿主 → Close，或关闭应用的 stdin
      应用 → Bye(0)，退出码 0
```

规则：

1. **一进一出**。握手之后，应用每读到一个 `Event`、`Resize`、`Tick` 或 `Reply`，输出恰好一个渲染帧（`Full` 或 `Patch`），渲染帧之前可以有若干 `Command` / `Log`。界面没变时发空的 `Patch`。例外只有三种，都不产生渲染帧：`Ready` 的回应是 `Hello` 加第一个 `Full`；`Close` 的回应是 `Bye(0)`；出错时的回应是 `Bye(非 0)`（见第 6 节）。`Bye` 是应用的最后一帧。这让“输出是输入的纯函数”可以直接陈述，也让宿主能用 `ack` 精确对账。
2. **应用不主动说话**。没有输入帧，应用就阻塞在读上。需要周期性刷新就订阅定时器。
3. `seq` 从 1 开始，每个输入帧加 1。应用遇到不连续的 `seq` 按协议错误处理。`seq` 不回绕：宿主发出 `seq = 4 294 967 295` 的帧之后只能再关闭 stdin；应用在处理完这个 `seq` 之后收到的任何帧都是协议错误。
4. 宿主在启动应用后 5 秒内没收到 `Hello`，判定启动失败。
5. stdin 读到文件结束等同于收到 `Close`。

## 4. 宿主 → 应用

| kind | 名称 | 载荷 |
|---|---|---|
| 0x01 | `Ready` | `u16 version_min, u16 version_max, u32 caps, u32 width, u32 height, u32 scale_milli, text locale` |
| 0x02 | `Event` | `u32 seq, u32 target, u8 event, …`（见 4.1） |
| 0x03 | `Resize` | `u32 seq, u32 width, u32 height, u32 scale_milli` |
| 0x04 | `Tick` | `u32 seq, u32 timer, u64 millis`（自启动以来的毫秒数，由宿主给出） |
| 0x05 | `Reply` | `u32 seq, u32 request, u8 status, bytes body` |
| 0x06 | `Close` | `u32 seq` |

`width`、`height` 是逻辑像素；`scale_milli` 是缩放比乘以 1000（2 倍屏是 2000）。

### 4.1 事件

| event | 名称 | 追加载荷 | 可以发给 |
|---|---|---|---|
| 1 | `click` | 无 | Button |
| 2 | `input` | `text value`（输入框的**完整**当前值） | Input |
| 3 | `toggle` | `bool checked` | Checkbox |
| 4 | `submit` | 无（在输入框里按回车） | Input |
| 5 | `key` | `u16 key, u8 mods` | 根节点（全局快捷键，见 4.2） |
| 6 | `focus` | `bool gained` | Input、Button、Checkbox |

`target` 是节点 id。宿主只对当前树里存在、且类型匹配的节点发事件。应用收到不认识的 `target` 时**不报错**，按无操作处理并照常输出一个渲染帧（因为两边隔着延迟，节点可能刚被移除）。

### 4.2 按键

`key` 只用于应用级快捷键，不用于文字输入（文字输入走 `input`，这样输入法由宿主完整处理）。`key` 的取值是一张固定的小表（Enter、Escape、Tab、方向键、F1–F12、字母数字），`mods` 的位：1 Shift，2 Ctrl，4 Alt，8 Meta。表在定稿时列全。

### 4.3 `Reply.status`

0 成功；1 被拒绝（宿主没有授予这项能力）；2 失败（`body` 是给人看的错误文字）；3 不支持。

## 5. 应用 → 宿主

| kind | 名称 | 载荷 |
|---|---|---|
| 0x40 | `Hello` | `u16 version, u32 needs, text title` |
| 0x41 | `Full` | `u32 ack, Node root` |
| 0x42 | `Patch` | `u32 ack, list<Op> ops` |
| 0x43 | `Command` | `u32 request, u16 command, bytes args` |
| 0x44 | `Bye` | `u8 code` |
| 0x45 | `Log` | `u8 level, text message`（1 调试，2 信息，3 警告，4 错误） |

`Hello.version` 必须落在宿主给的 `[version_min, version_max]` 内；应用不支持这个范围时发 `Bye(3)` 后退出。`needs` 是应用需要的能力位（见 5.4），宿主没有的位，对应的 `Command` 会得到 `status = 1`。

应用不能写 stderr（那会破坏“只读 0、只写 1”的定理），所以日志走 `Log` 帧。

### 5.1 节点

```
Node:
  u32 id
  u8  flags        # 位 0 禁用，位 1 隐藏；其余位必须为 0
  u8  widget       # 见 5.2
  …   该组件的字段
  u16 child_count
  Node × child_count
```

约束（宿主校验，应用侧由 `view` 的后置条件保证）：

- 整棵树内 `id` 唯一。
- 只有容器（Column、Row、List）可以有子节点。
- 节点数和深度不超过第 2 节的上限。

`id` 是**稳定键**：同一个 id 在相邻两棵树里表示同一个界面元素。宿主据此保留焦点、滚动位置、输入框的编辑状态。

### 5.2 组件（v1）

| widget | 名称 | 字段 |
|---|---|---|
| 1 | `Column` | `u16 spacing, u16 padding, u8 align` |
| 2 | `Row` | `u16 spacing, u16 padding, u8 align` |
| 3 | `Text` | `u8 role, text value` |
| 4 | `Button` | `u8 variant, text label` |
| 5 | `Input` | `u8 kind, text value, text placeholder` |
| 6 | `Checkbox` | `bool checked, text label` |
| 7 | `List` | `u16 spacing`（可滚动的纵向容器） |
| 8 | `Spacer` | `u16 grow`（占据剩余空间的权重，0 表示不伸缩） |
| 9 | `Divider` | 无 |

- `spacing`、`padding` 单位是逻辑像素。
- `align`（交叉轴对齐）：0 拉伸，1 起始，2 居中，3 末尾。
- `Text.role`：0 正文，1 标题，2 小标题，3 说明，4 等宽。
- `Button.variant`：0 默认，1 主要，2 危险，3 文字按钮。
- `Input.kind`：0 文本，1 密码，2 数字，3 多行。

**样式用语义记号，不传颜色和字号。** 具体长什么样由宿主的主题决定，这样深色模式、系统字体、缩放都不需要应用参与，协议也保持很小。

### 5.3 补丁操作

```
Op:
  u8 op
  1 Replace      u32 id, Node node          # 用 node 整个替换以 id 为根的子树
  2 Update       u32 id, u8 flags, u8 widget, …字段   # 只改这个节点自己的属性，类型不能变
  3 SetChildren  u32 id, list<Child>        # 重排、增删 id 的直接子节点
Child:
  u8 tag
  0 Keep         u32 id                     # 保留现有的这个子节点（连同它的子树）
  1 New          Node node                  # 新插入的子树
```

语义：一个补丁是对旧树的**一次性变换**，不是逐条执行的脚本。

- 操作里的目标 `id` 和 `Keep` 的 `id` 都按**旧树**（应用补丁之前的树）解析。
- `Keep` 的 id 必须是该父节点在旧树里的直接子节点，在一个列表里不重复。没被 `Keep` 的旧子节点连同子树被移除。
- 同一个节点最多是一个 `Replace`、一个 `Update`、一个 `SetChildren` 的目标；被 `Replace` 的节点不能同时是其他操作的目标。
- 操作的目标必须在结果树里仍然存在，也就是不能落在被 `Replace` 换掉或被 `SetChildren` 移除的子树内部。
- 根节点不能被 `Replace`（换根用 `Full`）。
- 满足以上条件时，结果与操作的排列顺序无关。5.1 的约束（id 唯一等）**只对结果树检查**，所以“节点从一个父节点移到另一个父节点”可以表达为旧位置不 `Keep`、新位置 `New` 一个同 id 的节点。

这三种操作对应现有 `core.js` 里 diff 的语义（同层按 id 匹配，类型变了就整体替换）。

### 5.4 命令与能力位

| command | 名称 | `args` | 有 `Reply` 吗 | 能力位 |
|---|---|---|---|---|
| 1 | `SetTitle` | `text` | 否 | 无需 |
| 2 | `StartTimer` | `u32 timer, u32 interval_ms, bool repeat` | 否，之后收到 `Tick` | 0x01 |
| 3 | `StopTimer` | `u32 timer` | 否 | 0x01 |
| 4 | `ClipboardWrite` | `text` | 否 | 0x02 |
| 5 | `ClipboardRead` | 无 | 是，`body` 是文本 | 0x04 |
| 6 | `OpenFile` | `text 提示` | 是，`body` 是用户选中的文件内容 | 0x08 |
| 7 | `SaveFile` | `text 建议文件名, bytes 内容` | 是 | 0x10 |
| 8 | `HttpGet` | `text url` | 是，`body` 是响应体 | 0x20 |
| 9 | `Focus` | `u32 id` | 否 | 无需 |

没有 `Reply` 的命令 `request` 填 0；有 `Reply` 的命令 `request` 由应用分配，非 0，未答复的请求之间不重复。`interval_ms` 最小 16。命令表在 v1 定稿前还会增减，原则是：每条命令对应一个明确的能力位，宿主可以按应用单独配置。

## 6. 错误处理

### 6.1 协议错误

任何一方发现对方的帧不合规范：

- **宿主发现**：结束应用进程，在窗口里显示错误和最后若干帧的记录。不尝试恢复。
- **应用发现**：发 `Bye(2)`，退出码 2。

### 6.2 应用退出码

| 码 | 含义 |
|---|---|
| 0 | 正常结束（收到 `Close` 或输入结束） |
| 1 | 读写失败 |
| 2 | 协议错误 |
| 3 | 版本不支持 |
| 4 | 要输出的帧超过长度上限（见第 2 节） |
| 被信号杀死 | SIGILL 表示 panic，SIGTRAP 表示栈溢出，宿主照此显示 |

### 6.3 积压

应用处理慢时，宿主**可以**合并还没发出去的帧：连续的 `Resize` 只留最后一个；同一 `target` 上连续的 `input` 只留最后一个。已经发出去的帧不能撤回。`click`、`toggle`、`submit`、`Tick`、`Reply` 不合并、不丢弃。

## 7. 版本

`version` 是一个整数，本文是 1。任何不兼容的改动（新增帧、组件、事件、字段）都加 1。宿主可以同时支持多个版本，通过 `Ready` 里的范围告诉应用。
