# 架构

本文描述天演的 crate 分层、单个 tick 的执行顺序、确定性设计，以及性能预算。所有内容均以 `crates/` 下源码为准；括号内为对应实现位置。

## 分层

依赖只允许自上而下（下层不知道上层的存在）：

```
ty-cli ──────┐
             │
ty-wasm ─────┤
             ▼
          ty-civil ────► ty-neural
             │            │
             ▼            ▼
          ty-world ──► ty-core
```

| crate | 职责 | 关键文件 |
| --- | --- | --- |
| ty-core | 确定性 RNG（xoshiro256** + SplitMix64 播种）、值噪声/FBM/山脊噪声、softmax/熵/基尼、全引擎配置、状态指纹 | `rng.rs` `noise.rs` `mathf.rs` `config.rs` |
| ty-neural | 真实神经网络：`Linear`（解析梯度累积 + Adam）、`Mlp`（tanh 主干）、`AcNet`（策略/连续高斯/价值/世界模型四头）、`Replay`（环形回放）；含梯度校验与收敛测试 | `layer.rs` `mlp.rs` `net.rs` `tests.rs` |
| ty-world | 域扭曲 FBM 地形、山脊噪声造山、岛屿度衰减、河流自高峰下切侵蚀、14 生境分类、五行资源 | `terrain.rs` |
| ty-civil | 纯涌现文明内核：民、聚落、邦国、领土、贸易、战争、文化、发明、史记、纪元、度量、存档 | `sim.rs` `agent.rs` `settle.rs` `civ.rs` `terr.rs` `econ.rs` `war.rs` `culture.rs` `chronicle.rs` `metrics.rs` |
| ty-wasm | 裸 C ABI：无 wasm-bindgen，静态线性内存缓冲区 + 指针导出 + JSON scratch 查询/参数通道 | `lib.rs` |
| ty-cli | 无头研究运行器：`--steps/--seed/--jsonl/--chronicle/--quiet` | `main.rs` |

两条宿主（ty-wasm、ty-cli）共享同一份 ty-civil `Sim`，保证浏览器与命令行行为一致。

## tick 流水线

`Sim::step()`（`crates/ty-civil/src/sim.rs`）按以下固定顺序执行（周期项附默认周期）：

```
tick += 1
 1. 民数网格重建                    cell_count（每 tick）
 2. 近聚落网格缓存重建              每 8 tick
 3. 贸易结算 trade_pass             每 trade_every = 8 tick
 4. 聚落结算 settle_tick            每 tick（L1 决策每 32 tick）
 5. 民之一日 agent_tick             每 tick（观测 → L0 大脑 → 动作 → 奖励）
 6. 人口清点 recount_pop + 生育     每 tick
 7. 领土推进 territory_tick          每 tick（预算制一格格声索 + 触须推进）
 8. 邦国事务 civ_tick               每 tick（L2 决策每 32 tick；发明；
                                      分裂建国每 64 tick；亡国同化；
                                      文化扩散每 32 tick）
 9. 兵事 war_tick                   每 tick（野战每 4 tick）
10. 联邦训练 train_pass             每 train_every = 12 tick（L1/L2 每 60 tick）
11. 文化灌注 culture_sync           每 sync_every = 28 tick
12. 度量采样 sample_metrics         每 4 tick（含纪元判定）
```

顺序本身就是设计的一部分：先结算环境（贸易、聚落），民再感知与行动，其行为改变领土与邦国，随后触发战争与学习，最后由文化把学到的参数灌回个体、由度量固化历史。研究者调参时应意识到任何相位变化都会改变整个因果链。

各阶段的要点：

- **贸易 trade_pass**（`econ.rs`）：跨邦且未交战、距离小于双方贸易半径（基础 24 格 × 技术 × 政策乘数）的聚落两两结算；五行库存盈缺对流、财富累积、市集加成、战意消解，并按概率传播技术位（真实文化扩散）。活跃贸易边记录在 `trade_edges`，前端以其绘制「通衢」神经突触网。
- **聚落 settle_tick**（`sim.rs`）：领地土壤产出食 stock、按人口消耗口粮、饥荒累积损害成员健康、防御衰减、繁荣度评估、300 tick 无人而荒废（「遂墟，无人居之」）、聚落文化向邦国文化收敛。
- **民 agent_tick**（`sim.rs`）：五需求衰减（食受 metabolism 驱动）→ 健康与死亡（死亡写入终局转移，奖励 −2，done=1）→ 14 维观测构建 → 个体 L0 网络采样（8 离散动作 + 2 维连续移动 dx/dy ∈ [−1,1]）→ 执行动作产生即时奖励 → 连续移动（速度 move_speed = 1.3 格/tick 加抖动）→ 归属聚落更新（8 格内）→ 幸福度差分奖励 r = r_act + (well − well_prev) × 2 → 转移写入所属邦国回放。
- **领土 territory_tick**（`terr.rs`）：每聚落按预算（budget_base + 人口加成 × 政策扩张乘数）逐格声索最优邻格；评分含资源与噪声（noise = 0.55），由此产生不规则边界；无地可扩时以 tendril_p = 0.05 概率伸出「先驱触须」，向远距资源点逐格铺设领土丝线。
- **邦国 civ_tick**（`sim.rs`）：L2 决策（拓/守/商/祀 → 扩张、战意衰减、贸易、文化传播乘数）；发明以 innov_base × 学风 × 贸易度 × 人口的复合概率涌现，受 20 项发明树前置约束；天灾饥荒与大疫；每 64 tick 检查文化分裂（聚落文化与邦国文化距离 > 0.22 且繁荣达标则分裂建国，新邦继承母邦脑并加神经扰动）；失邑失民则亡国，遗民整体改籍另一存活邦国（征服同化，避免无邦之民）。
- **兵事 war_tick**（`war.rs`）：战意矩阵（32×32，含亡国位）按 war_decay 衰减，边境摩擦累积；过 0.9 且掷中概率即宣战（史记「战于某生境」）；每 4 tick 在前沿格野战，战力 = 附近之民 ×（勇武 + 兵技）+ 聚落防御，胜方夺取领土与伤亡；战意低落则会盟罢兵。
- **联邦训练 train_pass**（`sim.rs`）：L0——每 12 tick，各邦从其回放（均匀采样 batch = 48）训练本邦民智 2 epoch（Adam 真实反传），损失样本入 512 环；L1/L2——每 60 tick，各聚落网与邦国元网各训 2 epoch × 16 batch。
- **文化灌注 culture_sync**（`sim.rs`）：每 28 tick，把每个个体的网络参数向其文明脑插值（lerp，alpha = 0.22）——「联邦下渗」。个体出生时从文明脑克隆加扰动（perturb = 0.012），一生在漂移与灌注之间拉锯，这既是文化的保守性也是变异的来源。

## 确定性设计

研究引擎的第一戒律是**同 seed 必同史**。为此：

1. **单一显式 RNG 流**。全部随机性经由显式传递的 `ty_core::rng::Rng`（xoshiro256** 算法、SplitMix64 展开 seed、`fork()` 派生独立子流），不使用全局随机源，不依赖系统时间。主模拟 RNG 以 `seed ^ 0xB5AD1DEA` 播种，命名 RNG 以 `seed ^ 0x5EED0001` 播种（`sim.rs`）。
2. **噪声即哈希**。地形与渲染颗粒使用整数格点哈希（`noise.rs` `hash2`），无浮点环境差异。
3. **无隐式状态**。tick 相位（贸易、训练、灌注、度量）全部挂在 `tick` 计数上，与墙钟时间无关。
4. **状态指纹**。`Sim::fingerprint()` 对 [tick, 人口, 聚落数, 发明总数, 声称强度总和, 聚落财富总和] 做 FNV 变体哈希，供回归测试与复现校验：同 seed 同步数必然同指纹。
5. **发布配置**。根 `Cargo.toml` 的 `[profile.release]`（LTO fat、单 codegen 单元、strip、panic abort）与「全部随机数来自显式 RNG」的注释相呼应：同一份编译产物内无隐式随机性来源。跨机器复现请比较同一编译产物下的 `fingerprint`；不同编译选项或极端平台上的 f32 舍入差异理论上存在，本项目不做跨产物逐位一致承诺。

## 性能预算

- 实测（本仓库开发机，release，seed 42，2000 tick，约 1000 民）：约 **270 tick/s**；`cargo run --release -p ty-cli -- --steps 2000` 会打印实测值。
- 浏览器侧目标 60 fps：每帧推进 1–4 tick（`ty_step` 上限单次 4096，前端按交互节流），静态缓冲区零拷贝读取，避免逐格 JS 对象分配。
- 内存预算（ty-wasm 静态缓冲区，`lib.rs` 常量，按上限计）：地形 RGBA 640 KiB（512×320×4）+ 领土 u16 320 KiB + 声称 u8 160 KiB + 民位置 32 KiB + 民辅助 32 KiB + 聚落记录 32 KiB + 损失环 32 KiB + 指标 128 B，共约 1.22 MiB；加输出 scratch 2 MiB 与输入 scratch 4 MiB，静态段合计约 7.2 MiB，另加 Sim 堆数据（`ty_mem_size` 报告其中 scratch + 地形 + 领土 + 民位置 + 民辅助 + 聚落部分）。
- 训练成本上限：每 12 tick 每活邦 2 epoch × 48 样本的前向/反向；L1/L2 每 60 tick 一次小批。联邦训练与民的逐 tick 前向推断是两大热点；调大 batch/epochs 或 train_every 直接改变吞吐。

## 与前端的契约

ty-wasm 暴露裸 C ABI 与静态缓冲区指针（见 docs/API.md）。前端规则只有一条铁律：**内存可能增长，视图必须重建**——任何可能分配的调用（查询、存档、事件导出）之后，都要重新从 `memory.buffer` 构造 TypedArray。前端不做任何模拟逻辑，全部状态零拷贝来自 WASM 线性内存。
