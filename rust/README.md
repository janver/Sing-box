# Rust 版本说明

这是对 `nodejs/index.js` 的 Rust 单文件复刻版，主代码在 `rust/main.rs`，面向 Linux 环境运行。

## 文件结构

- `main.rs`：主程序，单文件实现
- `Cargo.toml`：Rust 项目依赖配置
- `.env.example`：环境变量示例

## 环境要求

- Linux
- Rust 工具链（`cargo`、`rustc`）
- 运行时建议具备：`openssl`、`curl`

程序运行时还会自动下载这些外部二进制：

- `sb`
- `bot`
- `agent` 或 `v1`

## 编译

在仓库根目录执行：

```bash
cd rust
cargo build --release
```

编译产物默认在：

```bash
rust/target/release/sing-box-rust
```

## 配置环境变量

先复制示例文件：

```bash
cd rust
cp .env.example .env
```

然后按需修改 `.env`。

最常用的变量有：

- `PORT`：HTTP 服务端口
- `FILE_PATH`：运行目录，保存下载文件和订阅文件
- `SUB_PATH`：订阅路径，默认 `sub`
- `ARGO_PORT`：Argo 对接的本地端口
- `UUID`：节点 UUID
- `NEZHA_SERVER`、`NEZHA_PORT`、`NEZHA_KEY`：哪吒配置
- `ARGO_DOMAIN`、`ARGO_AUTH`：Argo 固定隧道配置
- `REALITY_PORT`、`HY2_PORT`、`TUIC_PORT`、`S5_PORT`：各协议端口

## 运行

在 `rust/` 目录执行：

```bash
cargo run --release
```

或者直接运行编译后的二进制：

```bash
./target/release/sing-box-rust
```

## 运行结果

程序启动后会：

- 创建运行目录
- 下载依赖二进制并赋权
- 生成 `config.json`、`sub.txt`、`list.txt`
- 启动哪吒、`sing-box`、`cloudflared`
- 启动 HTTP 服务

默认可访问：

- 根路径：`/`
- 订阅路径：`/{SUB_PATH}`，默认是 `/sub`

例如：

```text
http://your-host:3000/sub
```

返回内容是 base64 编码后的订阅。

## 注意事项

- 当前实现主要针对 Linux，不处理 Windows 兼容
- 如果 `ARGO_DOMAIN` 或 `ARGO_AUTH` 任一为空，会自动走临时隧道
- 如果没有安装 `openssl`，程序会回退到内置证书
- 运行约 90 秒后会清理部分临时文件

## 建议排查顺序

如果启动失败，优先检查：

1. `rust/.env` 是否填写正确
2. 端口是否可用
3. 下载地址是否可访问
4. 外部二进制是否成功启动
5. `FILE_PATH` 目录下是否生成了 `boot.log`、`config.json`、`sub.txt`
