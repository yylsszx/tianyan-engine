# 贡献指南

欢迎向天演贡献。这是一个研究引擎：确定性、真实性、可复现性优先于功能丰富。改动代码前请先读 README 与 docs/ARCHITECTURE.md。

## 开发环境

```bash
git clone <repo> && cd tianyan-engine
cargo test --workspace --release        # 必须全绿
rustup target add wasm32-unknown-unknown  # 前端联调时需要
```

无 npm 依赖（前端为原生 JS）；无环境变量；Rust stable 即可。

## 三条不变量

任何 PR 不得破坏：

1. **确定性**：同 seed 同步数必同 `fingerprint`。禁用全局随机源（`rand::thread_rng` 等）、系统时间、浮点遍历顺序受 HashMap 之类无序容器影响的写法。全部随机性走显式 `ty_core::rng::Rng`。
2. **真实性**：不得引入「假装学习」的捷径（写死策略、直接改概率输出而非通过梯度）。一切行为变化应经由 `ty-neural` 的训练或环境动力学。
3. **纯涌现**：不得为特定文明写脚本化行为、剧情触发器或「导演 AI」。

## 如何加一个民的动作

1. `crates/ty-civil/src/lib.rs`：`N_ACT` +1 并在 `ACT_NAMES` 追加动作名（保持长度一致，顺序即 id）。
2. `crates/ty-civil/src/sim.rs`：`exec_act()` 的 `match act` 追加分支，实现环境效果并返回即时奖励；若动作需要新观测量，先在 `build_obs()` / `OBS_DIM` 处扩维（注意：改 OBS_DIM 会改变网络输入形状，属于 ABI 破坏性变更，见下文）。
3. `crates/ty-wasm/src/lib.rs`：`AGENT_AUX` 的 `[1]` 槽位以 `last_act.min(7)` 截断——若动作数超过 8，需改为 255 级并同步 docs/API.md。
4. 前端动作图例如有列表，同步 `web/js` 中的动作名。

## 如何加一项发明

1. `crates/ty-civil/src/culture.rs`：`N_INV` +1；`INV_NAMES` 追加名称；`INV` 追加 `(id, &[前置 id..])` 依赖项。
2. 同文件 `tech_fx()`：为新发明追加对 `TechFx` 各乘数（food/mil/trade/health/spread/innov/popcap…）的增益。
3. 若发明应解锁聚落建筑或战争效果，检查 `settle.rs`（BUILDING_NAMES/BUILDING_AT）与 `war.rs` 是否需要联动。
4. 发明出现即写史记（`sim.rs` `invention()` 的 chronicle 已通用，无需改动）。

## 如何加一个生境

1. `crates/ty-world/src/terrain.rs`：`N_BIOME` +1；`BIOMES` 追加 `BiomeInfo::new(id, "古雅名", r, g, b)`（建议沿用中国古典色系并检查在泥土色系中的和谐度）。
2. 同文件生境分类逻辑（温度/湿度/高度阈值）中插入分支；若影响 `spawn_score` 或 `passable`，同步检查 `sim.rs` 起始部族选址与民移动。
3. WASM 侧无需改动：透镜渲染色取自 `BIOMES` 表，`ty_query` 的 `world` op 图例自动包含新项；JS 前端图例若硬编码则同步。

## 测试要求

- **门禁**：`cargo test --workspace --release` 全绿是合并前提。现有 9 个测试：ty-neural 5 个（梯度有限差分校验、XOR、正弦、老虎机 RL、权重确定性）；ty-civil 3 个（同 seed 同指纹复现、800 tick 涌现存活断言、领土连通性）；ty-wasm 1 个（ABI 冒烟：init/step/事件批/查询/透镜/存读档回环）。
- **新逻辑必须带测试**：加动作/发明/生境至少各补一个断言（动作奖励方向、发明前置约束、生境分类边界）。
- **确定性回归**：改动模拟核心后，运行
  ```bash
  cargo run --release -p ty-cli -- --steps 2000 --seed 42 2>&1 | rg "状态指纹"
  ```
  与改动前对比指纹。若指纹改变，说明你改变了演化轨迹——这本身可能是你的意图（改了机制），但必须在 PR 描述中明示，让评审者判断是否可接受。
- **性能**：以 `--steps 2000` 实测 tick/s，回归幅度超过 10% 需说明原因。

## ABI 变更流程

任何对 ty-wasm 导出函数、静态缓冲区布局、头部/记录字段的改动：

1. 同一 PR 内更新 `docs/API.md` 的对应表。
2. 头部 `version` 字段（当前 1）在破坏性布局变更时 +1，前端按版本分支解析。
3. 保持「指针经导出函数给出、视图可随时重建」的原则，不引入稳定地址假设。

## PR 规范

- 一个 PR 一件事；标题用祈使句（「加戍守动作」「修河流双源」）。
- 描述包含：动机、机制（动了哪条 tick 流水线阶段）、确定性影响（指纹是否变化）、测试。
- 文档优先：影响理解的行为变更请先改 docs/ 再改代码。
- 许可：贡献即同意以 MIT 发布（见 LICENSE）。
