# 天演 TianYan Engine

纯涌现多文明研究引擎（Rust Workspace + WASM + 原生 JS 前端）

天演不是游戏，而是一台**研究引擎**：它没有脚本、没有导演 AI、没有预设剧本。世界从噪声中生成，部族从洪荒中起步，此后的一切——觅食、立邑、贸易、宣战、分裂、亡国、发明、大同——全部由真实训练的神经网络在环境中涌现。研究者的角色是观察者与实验者：换一个 seed，改一个旋钮，看文明走向何方。

项目信奉两条纪律：

1. **纯涌现**：任何「文明行为」都不是手写的规则。民的每个动作、聚落的每次决策、邦国的每次转向，都由各自的策略网络采样得出。
2. **要真，不要装**：神经网络是手写的反向传播 + Adam + Actor-Critic，梯度经有限差分校验，收敛由测试证明。没有「假装在学习」的数值把戏。

## 视界

| 总览（地势） | 近景（版图与邑名） | 灵枢（神经透镜） |
| --- | --- | --- |
| ![天演总览](docs/img/screenshot-overview.png) | ![近景](docs/img/screenshot-closeup.png) | ![灵枢神经视图](docs/img/screenshot-neural.png) |

领土以一格格不规则扩张呈现（边界锯齿与「先驱触须」细线相连如神经突触）；「灵枢」透镜下贸易通路即突触、聚落即神经元，金色脉冲沿线传导。

## 特性一览

| 模块 | 内容 |
| --- | --- |
| 世界 | 域扭曲 FBM 分形地形、14 生境古典命名（玄海/苍原/黛林/皑岭……）、河流侵蚀、五行资源（金木水火土） |
| 民 | 每个个体持有独立 L0 神经网络副本：14 维观测、8 离散动作（觅食/汲水/筑居/迁徙/交易/礼祀/探赜/戍守）+ 2 维连续移动、五需求（食安归尊道）驱动奖励 |
| 聚落 | L1「落之识」价值网络每 32 tick 决策（农/工/兵/祀），五行库存、六种建筑（祠仓坞台市渠）、饥荒与荒废 |
| 邦国 | L2「邦国之魂」元网络每 32 tick 决策（拓/守/商/祀），领土一格格不规则扩张、先驱触须神经丝线、贸易通衢、野战、分裂建国、亡国同化 |
| 联邦学习 | L0 民智每 12 tick 从全体成员经验中真实训练；经验自下而上回流，参数自上而下灌注（文化同步） |
| 文化 | 6 维文化向量（勇仁工祀商学）演化、发明树 20 项（火→陶→犁→城→货币→象数……）、技术沿贸易网络扩散 |
| 史记 | 文言编年事件 13 类（创世/建邑/发明/战争/会盟/分裂/饥荒/大疫/亡国/大同/民数/通衢/立仓），由模拟自身生成 |
| 纪元 | 8 阶大历史：洪荒、垦拓、聚落、邦国、争鸣、典章、大同、陵谷（崩溃） |
| 研究性 | 确定性 seed 复现（状态指纹）、无头 CLI 指标 JSONL 导出、全部参数旋钮运行时可调、存读档 JSON |
| 前端 | 原生 JS + Canvas 复古像素风、中国古典色系、五透镜（地势/形势/沃土/货殖/灵枢）、司天监 Copilot（tool-use 智能体） |
| 部署 | Cloudflare Pages 纯静态托管（WASM 无服务器） |

## 线上即开即玩

**<https://tianyan-4ju.pages.dev>** —— WASM 引擎全在浏览器本地运行，无任何服务端。

## 快速开始

依赖：Rust（stable，含 wasm32-unknown-unknown target）、任一静态文件服务器（Python 或 Node）。

### 1. 跑通测试

```bash
cargo test --workspace --release
```

其中 ty-neural 的五个测试是「学习为真」的证明：有限差分梯度校验、XOR 收敛、正弦回归、多臂老虎机 RL、同 seed 权重确定性。详见 docs/NEURAL.md。

### 2. 无头研究运行

```bash
cargo run --release -p ty-cli -- --steps 2000 --jsonl > metrics.jsonl
cargo run --release -p ty-cli -- --steps 5000 --seed 7 --chronicle > chronicle.txt
```

CLI 会输出每 4 tick 的指标行（人口/邦国/聚落/发明/战争/熵/基尼/幸福度/纪元）与完整史记，退出时打印状态指纹。用法详见 docs/API.md。

### 3. 本地起 Web 前端

```bash
rustup target add wasm32-unknown-unknown
cargo build --release -p ty-wasm --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/ty_wasm.wasm web/wasm/

cd web
python3 -m http.server 8000     # 或：npx serve .
```

浏览器打开 http://localhost:8000 。构建与部署细节（含 Cloudflare Pages 与 GitHub Actions）见 docs/DEPLOY.md。

## 架构总览

```
┌─────────────────────────── 浏览器 ───────────────────────────┐
│  web/   原生 JS + Canvas（复古像素 · 古典色系）              │
│         司天监 Copilot：tool-use 智能体（可插拔 OpenAI 兼容   │
│         Provider + 内建离线分析师）                           │
└──────────────────┬───────────────────────────────────────────┘
                   │ 裸 C ABI（无 wasm-bindgen，零拷贝静态缓冲区）
┌──────────────────┴───────────────────────────────────────────┐
│  ty-wasm   导出 ty_init / ty_step / ty_query / ty_ptr_* ...  │
│            静态线性内存：地形/领土/民/聚落/指标/损失 全开放    │
├──────────────────────────────────────────────────────────────┤
│  ty-civil  纯涌现文明内核                                     │
│            民 Agent · 聚落 · 邦国 · 领土 · 贸易 · 战争        │
│            史记 · 纪元 · 度量 · 存读档                        │
│            三层联邦：L0 民智 / L1 落之识 / L2 邦国之魂       │
├─────────────────────────┬────────────────────────────────────┤
│  ty-neural             │  ty-world                           │
│  真实反向传播 · Adam    │  域扭曲 FBM 地形 · 14 生境           │
│  Actor-Critic · 高斯   │  五行资源 · 河流                     │
│  策略 · 世界模型       │                                     │
├─────────────────────────┴────────────────────────────────────┤
│  ty-core   xoshiro256** RNG · 值噪声/FBM/山脊噪声 · 全配置    │
└──────────────────────────────────────────────────────────────┘
        ty-cli（无头研究运行器，与前端共用同一 ty-civil 内核）
```

一个 seed 从 ty-core 的 RNG 流入 ty-world 的地形，再流入 ty-civil 的文明史——两条运行路径（浏览器与 CLI）共享同一份确定性内核，因此网页里看到的演化可以在命令行精确复现。

## 文档

| 文档 | 内容 |
| --- | --- |
| docs/ARCHITECTURE.md | crate 分层、tick 流水线、确定性设计、性能预算 |
| docs/NEURAL.md | 三层联邦结构、损失函数、「为什么是真的」验证、超参数表 |
| docs/API.md | WASM ABI 完整表、缓冲区二进制布局、JS 内存视图规则、司天监工具表、CLI 用法 |
| docs/DEPLOY.md | 本地预览、Cloudflare Pages 部署、GitHub Actions |
| docs/REFERENCES.md | 借鉴项目与文献（附真实链接） |
| CONTRIBUTING.md | 如何加动作/发明/生境，测试要求 |

## 仓库布局

```
crates/
  ty-core/    RNG、噪声、配置、数值工具
  ty-neural/  Linear/Mlp/AcNet、Adam、经验回放、真实性测试
  ty-world/   地形生成与生境
  ty-civil/   文明内核（agent/settle/civ/terr/econ/war/culture/chronicle/metrics/sim）
  ty-wasm/    裸 C ABI 与静态缓冲区
  ty-cli/     无头研究运行器
web/          前端（原生 JS + Canvas，wasm/ 存放编译产物）
docs/         本文档目录
```

## 致谢与参考

天演站在若干先行项目的肩膀上，其中最直接的致敬对象是 **The Human Box**（MIT，Rust + WASM 浏览器文明沙盒）——本项目的复古像素美术准则（单一像素尺寸、左上光源、泥土色系）与整体形态均受其启发；不同之处在于天演以**真实反向传播神经网络**取代其 Q-table 学习，并将研究可复现性（确定性、指标导出、全参数开放）置于产品体验之前。

另从 Stanford generative-agents、DeepMind Concordia、CivRealm、OASIS 与 WorldBox 的设计 discourse 中获益良多。完整列表与链接见 docs/REFERENCES.md。

## 许可证

MIT License，全文见 [LICENSE](LICENSE)。
