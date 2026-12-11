# 参考与致谢

天演从下列项目与文献中直接获益。我们逐项标注了「取其什么」，以及在何处分道。链接均经核实（2026 年 12 月）。

## 项目

**The Human Box** — https://github.com/1homsi/thehumanbox
MIT 许可。Rust + WebAssembly 的浏览器文明沙盒：部族从石器时代自行发明语言、文化与战争。它是本项目美术与形态上的直接致敬对象——我们沿用了其复古像素美术准则（单一像素尺寸、左上光源、泥土色系）与「整个文明模拟在浏览器里跑」的架构姿态。分道之处：The Human Box 的学习为 Q-table 级别，天演以真实反向传播的 Actor-Critic 神经网络（解析梯度 + 有限差分校验）取代之，并把确定性、指标导出与全参数开放推到研究引擎的要求。

**Generative Agents（Stanford）** — https://github.com/joonspk-research/generative_agents（原 joonspk-lab/generative_agents，GitHub 账号迁移后的现址）
论文：Park et al., *Generative Agents: Interactive Simulacra of Human Behavior*, 2023 — https://arxiv.org/abs/2304.03442
LLM 驱动的 25 智能体小镇（记忆流、反思、规划）。我们取其对「社会性涌现」的问题意识；分道之处：天演不用 LLM 作为个体心智，而以可全量训练的小网络实现大规模（数千民）与全量可复现。

**Concordia（Google DeepMind）** — https://github.com/google-deepmind/concordia
生成式社会仿真库（LLM 智能体 + 物理社交接地环境）。作为「社会仿真应当可组合、可复用」的工程参照；天演与其不在同一层——我们提供的是无需外部模型服务的端到端确定性环境。

**CivRealm** — https://github.com/bigai-ai/civrealm
论文：Qi et al., *CivRealm: A Learning and Reasoning Odyssey in Civilization for Decision-Making Agents*, 2024 — https://arxiv.org/abs/2401.10568
基于 Freeciv/Freeciv-web 的强化学习与语言智能体文明环境。我们取其「文明作为学习环境」的定位；分道之处：CivRealm 复用既有游戏的规则与 AI，天演连文明本身也要从神经网络中长出来。

**OASIS（CAMEL-AI）** — https://github.com/camel-ai/oasis
论文：*OASIS: Open Agent Social Interaction Simulations with One Million Agents*, 2024 — https://arxiv.org/abs/2411.11581
百万级 LLM 智能体的社交媒体仿真。作为大规模社会仿真规模感的参照；天演以四个数量级更小的每个体成本换取全量训练与确定性。

**WorldBox（God Simulator）** — https://www.superworldbox.com/
SuperWorldBox 的封闭源「神明沙盒」确立了「俯瞰一个自转世界」的品类直觉；其开源模组社区（如 https://github.com/WorldBoxOpenMods/ModLoader）与各路开源网页复刻展示了该形态的爱好者谱系。天演受其品类感召，但目标是研究复现而非娱乐产品。

## 方法文献

| 主题 | 文献 |
| --- | --- |
| 策略梯度 | Williams, *Simple Statistical Gradient-Following Algorithms for Connectionist Reinforcement Learning*, Machine Learning 8, 1992 — https://link.springer.com/article/10.1007/BF00992696 |
| Actor-Critic 与 RL 基础 | Sutton & Barto, *Reinforcement Learning: An Introduction* (2nd ed.), 2018 — http://incompleteideas.net/book/the-book-2nd.html |
| Adam 优化器 | Kingma & Ba, *Adam: A Method for Stochastic Optimization*, 2014 — https://arxiv.org/abs/1412.6980 |
| 世界模型 | Ha & Schmidhuber, *World Models*, 2018 — https://arxiv.org/abs/1803.10122 |
| 随机数生成器 | Blackman & Vigna, *Scrambled Linear Pseudorandom Number Generators*, 2019（xoshiro256** 与 SplitMix64） — https://arxiv.org/abs/1805.01407 |
| 值噪声与 fBm | Musgrave, Perlin, Worley, *Texturing & Modeling: A Procedural Approach*；Perlin, *An Image Synthesizer*, SIGGRAPH 1985；域扭曲 — https://iquilezles.org/articles/warp/ |
| 涌现行为谱系 | Reynolds, *Boids: Distributed Behavioral Model*, SIGGRAPH 1987 — http://www.red3d.com/cwr/boids/ |

## 借鉴原则声明

对上述项目，天演只借鉴思想与形态，不复制代码；所有实现均为本仓库原创（详见 MIT 许可证与 CONTRIBUTING 的代码规范）。若你的项目被我们引用而有任何遗漏或意愿，请开 issue 告知。
