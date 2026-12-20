# Roadmap

详细设计见 [ARCHITECTURE.md](ARCHITECTURE.md)，协议见 [../spec/RUIP.md](../spec/RUIP.md)。

已完成：

- v0.0.1：宿主原型（tao + wry）、JSON 行协议、Python 计数器。
- v0.0.2：与渲染后端无关的树 diff 参考实现（`src/core.js`）和 CI。

计划（验收标准见架构文档第 19 节）：

- **M0 环境**：自举 Rattle 编译器；三个可行性小实验（io claim 写法、递归树类型、重新证明的耗时）。
- **M1 第一个 Rattle 应用**：RUIP v1 定稿；宿主换成二进制协议；Rattle 计数器替换 Python 版；证明“只读 stdin、只写 stdout”和“任意输入不 panic”。
- **M2 核心定理**：证明输出字节等于纯函数规范的结果；编解码往返与 diff 定理；增量补丁；Input、Checkbox、List；待办应用。
- **M3 副作用**：命令与应答帧、定时器、宿主的能力配置。
- **M4 自绘**：在 Rattle 里做布局、位图字体和光栅化，宿主只显示像素。
- **M5 打磨**：主题、键盘导航、无障碍、性能。

目前没有任何形式化验证成果，也还没有可运行的 Rattle 代码；上面的证明都是计划。
