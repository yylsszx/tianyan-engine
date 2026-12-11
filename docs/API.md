# API：WASM ABI、内存布局、司天监与 CLI

ty-wasm 不使用 wasm-bindgen。它导出裸 C ABI 与一组静态线性内存缓冲区：JS 端零拷贝读取全部模拟状态，也可以写入查询/参数 JSON。本文是 JS 侧与 C ABI 的完整契约（实现见 `crates/ty-wasm/src/lib.rs`）。

## 约定

- 所有指针参数/返回值为 `u32`（WASM 线性内存内的字节偏移），长度以字节计。
- 多字节标量为小端（little-endian），与 `to_le_bytes` 一致。
- 返回 `u32` 的状态码：`0` 成功，`1` 需要重生成世界（调用方应随后调用 `ty_regenerate`），`2` 输入解析失败。
- 大块 JSON 数据经 scratch 交换：输出 scratch 2 MiB（`ty_scratch_ptr` + `ty_scratch_len`），输入 scratch 4 MiB（`ty_scratch_in_ptr`），查询/设参/读档的输入均先写入输入 scratch，再以 `(ptr, len)` 传参。

## 静态缓冲区容量常量

| 常量 | 值 | 含义 |
| --- | --- | --- |
| W_MAX × H_MAX | 512 × 320 | 地图尺寸上限（init 时夹紧并取偶） |
| CELLS | 163 840 | 格数上限 |
| AGENT_MAX | 4096 | 导出民数上限 |
| SETTLE_MAX | 512 | 导出聚落数上限 |
| METRICS_N | 32 | 指标浮点数 |
| LOSS_MAX | 1024 | 损失样本环导出上限 |
| THOUGHT_MAX | 256 | 心声导出条数上限（40 B/条） |
| WOLF_MAX | 256 | 狼位导出上限 |
| SCRATCH | 2 MiB | 输出 scratch |
| SCRATCH_IN | 4 MiB | 输入 scratch |

## ABI 总表

| 导出 | 签名 | 说明 |
| --- | --- | --- |
| ty_init | (seed: u64, w: u32, h: u32) → u32 | 以 seed 与地图尺寸新建模拟（默认配置，尺寸夹紧 [16, 上限] 且取偶），刷新全部缓冲区 |
| ty_init_json | (ptr: u32, len: u32) → u32 | 以完整 Config JSON（写入输入 scratch）新建模拟；解析失败返回 2 |
| ty_step | (steps: u32) → u32 | 推进 steps 个 tick（夹紧 [1, 4096]），返回实际推进数 |
| ty_regenerate | () → u32 | 以当前 cfg 重生成世界（seed/尺寸变更后调用） |
| ty_lens | (lens: u32) → u32 | 设置地形透镜并重绘：0 地势 / 1 形势 / 2 沃土 / 3 货殖 / 4 灵枢（暗底，神经突触叠加层由 JS 绘制） |
| ty_fingerprint | () → u64 | 状态指纹（复现校验） |
| ty_mem_size | () → u32 | 静态缓冲区合计字节数（scratch + 地形 + 领土 + 民位置 + 民辅助 + 聚落记录） |
| ty_events_drain | () → u32 | 自上次游标以来的事件批导出为 JSON 数组（写入输出 scratch），返回长度；无新事件返回 0 |
| ty_query | (ptr: u32, len: u32) → u32 | 通用 JSON 查询（输入写入输入 scratch，形如 `{"op":"stats"}`），结果写入输出 scratch，返回长度 |
| ty_get_params | () → u32 | 导出完整当前 Config（pretty JSON，输出 scratch） |
| ty_set_param | (ptr: u32, len: u32) → u32 | 设置参数：输入为扁平对象 `{"<点路径>": 值}`，如 `{"sim.fertility": 0.03}`；返回 0 生效无需重生成 / 1 生效但需重生成（seed、world.*、sim.tribes、agents_per_tribe 等）/ 2 JSON 解析失败 |
| ty_save | () → u32 | 存档 JSON 写入输出 scratch，返回长度 |
| ty_load | (ptr: u32, len: u32) → u32 | 从输入 scratch 读档；成功 0 / 失败 2 |
| ty_nn_weights | (civ_idx: u32) → u32 | 导出该邦 L0 民俗池（感知键 → 38 动作 Q 值 JSON） |
| ty_ptr_thoughts | () → u32 | 心声缓冲区地址（256 × 40 B） |
| ty_ptr_wolves | () → u32 | 狼位置缓冲区地址（256 × f32×2） |
| ty_scratch_ptr / ty_scratch_len | () → u32 | 输出 scratch 地址 / 当前有效长度 |
| ty_scratch_in_ptr | () → u32 | 输入 scratch 地址 |

`ty_query` 的 `op` 一览：

| op | 输入 | 返回要点 |
| --- | --- | --- |
| stats | — | tick/年份/纪元（名）、人口、邦国数、聚落数、发明、战争、熵、基尼、幸福度、峰值人口、损失样本数、邦国简表 |
| civs | — | 全部活邦国简表（含 idx） |
| civ | {id} | 邦国详情：文化 6 维、技术列表与掩码、战争、政策、L0 脑参数量/层表/回放量/训练统计、L2 脑、聚落列表 |
| settle | {id} | 聚落详情：五行库存、建筑掩码、财富、繁荣、防御、战热、政策（农工商祀）、L1 脑参数量、领土格数、有无触须 |
| tile | {x, y} | 格子详情：生境（名/id）、高程/温/湿、河流、五行资源、归属邦国、声称强度 |
| events | {n} | 最近 n 条史记事件 |
| agents | {n} | 均匀抽取 n 个民的详情 |
| agent | {id} | 单个民详情（THB 档）：心声、意图、体液六项（饥/渴/健/眠债/疫/惧）、三需（归尊道）、六维秉性、六门手艺、Q 行数/试次/极值、行囊、血缘、孤独、年齿 |
| agent_at | {x, y} | (x,y) 半径 2.5 内最近之民的完整档案（点选探民） |
| nn | — | 三层联邦总览：各邦脑参数量/层表/损失、聚落网参数合计、超参镜像 |
| world | — | 尺寸、seed、陆地数、河流数、14 生境图例 |

## 指针与缓冲区布局

| 导出 | 元素 | 布局 |
| --- | --- | --- |
| ty_ptr_terrain | u8 | RGBA，W×H×4，按当前透镜渲染色（含左上光源三档明暗与颗粒抖动，河流泛蓝） |
| ty_ptr_territory | u16 | 每格邦国编号+1，0 = 无主 |
| ty_ptr_claim | u8 | 每格声称强度 ×255 |
| ty_ptr_agents | f32 | 活民坐标 xy 交替，`AGENTS 数 × 2` |
| ty_ptr_agents_aux | u8×8 | 每民 8 字节：[0] civ、[1] last_act(0-7)、[2] health×255、[3] 需求[食]×255、[4] 需求[道]×255、[5] 有归属聚落 1/0、[6] carry/3×255、[7] 保留 |
| ty_ptr_settlements | 72B 记录 | 见下表 |
| ty_ptr_metrics | f32×32 | 见下表（前 16 项有效，余为 0） |
| ty_ptr_losses | 32B×1024 | 损失环最近 1024 条，见下表 |
| ty_header | u8×64 | 72B 帧头，见下表 |

**头部（ty_header，72B）**

| 偏移 | 类型 | 含义 |
| --- | --- | --- |
| 0 | u32 | 魔数 0x54594101 |
| 4 | u32 | 版本 = 1 |
| 8 / 12 | u32 / u32 | 地图宽 / 高（当前世界） |
| 16 | u32 | 活民数 |
| 20 | u32 | 活聚落数（导出条数） |
| 24 | u32 | 活邦国数 |
| 28 | u32 | 损失样本数 |
| 32 | u32 | 待读事件数（未 drain） |
| 36 | u32 | 当前透镜 0-4 |
| 40 | u32 | 最近状态码 |
| 44–63 | — | 保留 |

**聚落记录（ty_ptr_settlements，步长 72B，条数取自头部 settleCount）**

| 偏移 | 类型 | 含义 |
| --- | --- | --- |
| 0 | u16 | 聚落 id |
| 2 | u16 | 归属邦国 id |
| 4 / 8 | f32 / f32 | 坐标 x / y |
| 12 | f32 | 人口 |
| 16 | f32 | 财富 |
| 20 | f32 | 食（土库存） |
| 24 | f32 | 防御 |
| 28 | u8 | 建筑数（掩码 popcount） |
| 29 | u8 | 政策（0 农 1 工 2 兵 3 祀） |
| 30 | u8 | flags：bit0 交战、bit1 有先驱触须 |
| 31 | u8 | 保留 |
| 32 | f32 | 繁荣度 |
| 36 | f32 | 累积投放贡献 |
| 40 | f32 | 战热 |
| 44 | f32×6 | 文化 6 维（勇仁工祀商学） |

实现注记：写入侧把文化六元写到偏移 44 起的连续 24 字节（末元落在下一记录首 4 字节，会被下一记录的 id/civ 覆写）。读取方按 72B 步长重建视图时，取 44..64 的五个文化分量即可；如需第六分量，改用 `ty_query` 的 `settle` op 读取。

**指标（ty_ptr_metrics，f32×32，前 16 项有效）**

| 序号 | 含义 | 序号 | 含义 |
| --- | --- | --- | --- |
| 0 | 人口 | 8 | 年份（tick/4 + 1） |
| 1 | 活邦国数 | 9 | 纪元 0-7 |
| 2 | 活聚落数 | 10 | tick |
| 3 | 发明总数 | 11 | 人口峰值 |
| 4 | 战争数（对计/2） | 12 | 已声称领土格数 |
| 5 | 人口归一熵 | 13 | 贸易边数 |
| 6 | 领土基尼 | 14 | 损失样本数 |
| 7 | 平均幸福度 | 15 | 民 Agent 总数（含死亡） |

**损失样本（ty_ptr_losses，每条 32B）**

| 偏移 | 类型 | 含义 |
| --- | --- | --- |
| 0 | u32 | tick |
| 4 | u16 | 邦国 id |
| 6 | u16 | 保留 |
| 8 / 12 / 16 | f32 | pg / v / wm |
| 20 / 24 | f32 | ent / gnorm |
| 28 | f32 | 保留 |

## JS 侧内存视图重建规则

WASM 实例的 `WebAssembly.Memory` 可能因 Rust 侧分配（JSON 序列化、Sim 重建、读档等）而 grow，grow 之后旧的 `TypedArray`（如 `new Uint8Array(memory.buffer)`）会**脱离底层面缓冲而失效**。规则：

1. 指针导出（`ty_ptr_*`）在每次调用后都返回**当时的**地址；ABI 不承诺地址不变。地址与视图都应以「帧」为单位重建。
2. 任何可能分配或重建 Sim 的调用（`ty_init`、`ty_init_json`、`ty_regenerate`、`ty_load`、`ty_step`、`ty_events_drain`、`ty_query`、`ty_get_params`、`ty_set_param`、`ty_save`、`ty_nn_weights`）之后，重建全部视图：先取 `ty_header` 等指针，再 `new Uint8Array(wasm.memory.buffer, ptr, len)`、`Uint16Array`、`Float32Array` 按各自缓冲区构造。
3. 判别失效的低成本方式：比较 `memory.buffer` 引用是否仍等于构造视图时的引用；不等即重建。
4. scratch 输出（`ty_scratch_ptr`/`ty_scratch_len`）同理：每次消费前重新取指针与长度。
5. 向输入 scratch 写入前，确认写入长度不超过 4 MiB（超出部分会被截断为空片）。

## 司天监 Copilot 工具表

司天监（前端 `web/` 内的 tool-use 智能体）面向标准 OpenAI 兼容 chat completions 接口（可插拔 Provider：baseURL/key/model 可配置），以函数调用循环观察与解释世界；未配置 Provider 时回退到内建离线分析师（本地统计与规则分析，无网络依赖）。其工具集是 ty_query ABI 的直接包装：

| 工具 | 对应 ABI | 用途 |
| --- | --- | --- |
| get_stats | query op=stats | 全局态势速览 |
| list_civs / get_civ | op=civs / civ | 邦国列举与详查（文化、技术、战争、脑参数） |
| get_settle | op=settle | 聚落详查 |
| get_tile | op=tile | 地点考（生境、资源、归属） |
| recent_events | op=events | 近世史记 |
| sample_agents / get_agent | op=agents / agent | 抽样或点名查民 |
| nn_overview | op=nn | 三层联邦与损失概览 |
| world_info | op=world | 世界与生境图例 |
| drain_events | ty_events_drain | 拉取新事件批 |
| step / regenerate / set_lens | ty_step / ty_regenerate / ty_lens | 推进、重生成、换透镜 |
| get_params / set_param | ty_get_params / ty_set_param | 读全配置 / 点路径改参（返回需重生成标记） |
| save / load | ty_save / ty_load | 存读档 |

设计约束：司天监只读优先，写操作（set_param、regenerate、load）默认需用户确认；离线分析师与 LLM Provider 共享同一工具面，保证行为可对照。

## ty-cli 无头运行器

```
tianyan [--steps N] [--seed S] [--jsonl] [--chronicle] [--quiet]

--steps     推进 tick 数（默认 2000）
--seed      世界种子（默认 42）
--jsonl     每 4 tick 输出一行 JSON 指标（stdout）
--chronicle 结束时输出全部史记事件（tick \t 文本）
--quiet     抑制人类可读总结（stderr）
```

示例：

```bash
cargo run --release -p ty-cli -- --steps 2000 --jsonl > metrics.jsonl
cargo run --release -p ty-cli -- --steps 5000 --seed 7 --chronicle > chronicle.txt
cargo run --release -p ty-cli -- --steps 10000 --seed 7 --quiet --jsonl | rg '"era":5'
```

JSONL 字段：`tick, year, pop, civs, settles, tech, wars, entropy, gini, well, era`。stderr 总结包含人口/邦国/聚落/发明/纪元、状态指纹、最近 12 条史记与联邦训练损失（pg/v/wm/ent/grad）。CLI 每次运行都会先完整构造世界，因此 `--steps 0` 可用于最快的空跑（仅世界生成与初始总结）。


## v2 头部与民辅助布局（行为层）

**HEADER（64 B）新增字段**：`[44..48] wolfCount` 狼数、`[48..52] thoughtCount` 心声数、`[52..56] tick` 总 tick。版本号字段（`[4..8]`）为 `2`。

**AGENT_AUX（每民 8 B）**：

| 偏移 | 含义 |
| --- | --- |
| +0 | civ（邦国 idx） |
| +1 | last_act（0..37 动作号） |
| +2 | health × 255 |
| +3 | energy × 255 |
| +4 | hydration × 255 |
| +5 | 位标志：bit0 醒 · bit1 女 · bit2 孕 · bit3 有家 · bit4 持物 · bit5 惧 |
| +6 | 年龄段：0 童 / 1 壮 / 2 老 / 3 暮 |
| +7 | sleep_debt × 255 |

**THOUGHTS（每条 40 B）**：`[0..4] id u32`、`[4..8] x f32`、`[8..12] y f32`、`[12..36] UTF-8 心声（≤24 B）`、`[36] 有效字节数`、`[37..40] 填充`。

**WOLVES**：`f32 ×2 × N`（x, y），N 由头部 wolfCount 给出。

**存档版本**：v2（体液/秉性/血缘/孕产全量；个体 Q 心灵不序列化——反射级联保底，重载后自然复学）。
