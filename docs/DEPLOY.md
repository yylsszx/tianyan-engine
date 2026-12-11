# 部署

天演的前端是纯静态站点：原生 JS + Canvas + 一个 WASM 文件，没有服务器、没有数据库、没有构建管线（前端无需 npm install）。因此它可部署在任何静态托管上；默认目标是 Cloudflare Pages。

## 构建 WASM

```bash
# 一次性：添加 wasm 目标
rustup target add wasm32-unknown-unknown

# 构建 cdylib（release 配置：LTO fat、单 codegen 单元、strip）
cargo build --release -p ty-wasm --target wasm32-unknown-unknown

# 产物拷入前端站点（web/ 即站点根目录）
cp target/wasm32-unknown-unknown/release/ty_wasm.wasm web/wasm/
```

产物大小实测：约 500 KiB（release + LTO fat + strip；无 wasm-bindgen、无 std 之外的运行时依赖）。ty-wasm 同时编译为 `rlib` 供本机测试使用，`cargo test -p ty-wasm` 不需要 wasm 目标。

## 本地预览

任选其一（web/ 为站点根）：

```bash
cd web
python3 -m http.server 8000
# 或
npx serve .
```

浏览器打开 http://localhost:8000 。注意：由于使用 `WebAssembly.instantiateStreaming` 加载的场合需要正确的 `application/wasm` MIME 头，务必通过 HTTP 服务预览而非 `file://` 直开。

## Cloudflare Pages 部署

### 方式一：wrangler CLI 手动部署

```bash
npm install -g wrangler   # 或 npx wrangler
wrangler login
wrangler pages deploy web --project-name tianyan
```

首次部署会创建项目并给出预览域名；此后每次部署同一命令即生成新的 preview URL，生产域名绑定 `tianyan.pages.dev`。无需任何构建配置：站点就是 `web/` 目录本身（含已拷入的 `web/wasm/ty_wasm.wasm`）。

### 方式二：Git 连接（Dashboard）

在 Cloudflare Pages 控制台连接 GitHub 仓库时：

- Production branch：`main`
- Framework preset：None
- Build command：留空（或填入下述 wasm 构建命令行）
- Build output directory：`web`

若希望 Cloudflare 侧自行编译 wasm（免除提交产物），把 Build command 设为：

```bash
rustup target add wasm32-unknown-unknown && cargo build --release -p ty-wasm --target wasm32-unknown-unknown && cp target/wasm32-unknown-unknown/release/ty_wasm.wasm web/wasm/
```

并确保 Rust 构建镜像在 Pages 环境可用。更稳妥的做法是方式三：提交前在 CI 编译产物。

### 方式三：GitHub Actions 自动部署

推荐把产物构建放在 Actions 里，`.github/workflows/deploy.yml` 参考（`.github/workflows/` 已在仓库中预留）：

```yaml
name: deploy
on:
  push:
    branches: [main]
jobs:
  build-and-deploy:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
        with:
          targets: wasm32-unknown-unknown
      - run: cargo test --workspace --release --quiet
      - run: cargo build --release -p ty-wasm --target wasm32-unknown-unknown
      - run: cp target/wasm32-unknown-unknown/release/ty_wasm.wasm web/wasm/
      - uses: cloudflare/wrangler-action@v3
        with:
          apiToken: ${{ secrets.CLOUDFLARE_API_TOKEN }}
          accountId: ${{ secrets.CLOUDFLARE_ACCOUNT_ID }}
          command: pages deploy web --project-name tianyan --branch main
```

需要在仓库 Settings → Secrets 配置：

- `CLOUDFLARE_API_TOKEN`：Cloudflare 控制台创建的具有 Cloudflare Pages 编辑权限的 API Token；
- `CLOUDFLARE_ACCOUNT_ID`：账户 ID（Dashboard 右侧可见）。

流水线语义：push 到 `main` → 全量测试（含梯度校验与确定性测试）→ 编译 wasm → 拷入 web/ → 部署。测试未过则不部署，保证线上站点与主干一致。

## 部署检查清单

1. `cargo test --workspace --release` 全绿。
2. `web/wasm/` 内 WASM 为最新构建（或由 CI 保证）。
3. 本地 `python3 -m http.server` 预览：世界生成、透镜切换、事件流、存读档可用。
4. `ty_fingerprint` 在同一 seed 下网页与 CLI 输出一致（跨宿主一致性冒烟）。
5. 若改动了 ABI（ty-wasm 导出或缓冲区布局），同步更新 docs/API.md 的表，并 bump 头部 version 字段约定。


## 实际部署（2026-12-11）

- 线上地址：<https://tianyan-4ju.pages.dev>（项目名 `tianyan-4ju`：`tianyan` 全局重名，Cloudflare 自动加后缀）
- 账号内项目名：`tianyan`，生产分支 `main`
- 推送 `main` 即自动触发 `.github/workflows/deploy.yml`：cargo test（学习真实性门禁）→ wasm 构建 → wrangler pages deploy
