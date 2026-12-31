<p align="center">
  <img src="assets/banner.svg" alt="Have you considered REWRITE IT IN RUST？把任何代码库迁移到 Rust 的技能、插件与命令行工具" width="100%">
</p>

<p align="center">
  <a href="https://github.com/luckberonne/rewrite-it-in-rust/actions/workflows/ci.yml"><img src="https://github.com/luckberonne/rewrite-it-in-rust/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://luckberonne.github.io/rewrite-it-in-rust/"><img src="https://img.shields.io/badge/%E7%BD%91%E7%AB%99-%E5%9C%A8%E7%BA%BF-f74c00" alt="网站"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT"></a>
  <img src="https://img.shields.io/badge/Claude_Code-plugin-f74c00" alt="Claude Code 插件">
  <img src="https://img.shields.io/badge/Agent_Skills-14-f74c00" alt="14 个 Agent Skills">
  <img src="https://img.shields.io/badge/unsafe-forbidden-success" alt="禁止 unsafe">
</p>

<p align="center"><a href="README.md">English</a> · <a href="README.es.md">Español</a> · <b>简体中文</b></p>

**一套 Agent 技能、一个 Claude Code 插件和一个命令行工具：一次迁移一个模块到 Rust，并检查行为没有变。** 它也会告诉你什么时候不该迁移。

<p align="center">
  <img src="assets/demo.gif" alt="演示：cargo riir 扫描 jq，抓住一个又快又错的 Rust 移植版本，并发现 ansuz/RIIR 里没有可以重写的代码" width="100%">
</p>

> **你考虑过用 Rust 重写吗？**
> —— 每个技术评论区里总有人这么问

现在你的编程 Agent 也会这么问了，不过**这一次它带着迁移计划、等价性测试和退出策略**。

外表是梗，内核是一本迁移手册。

## 它做什么，不做什么

- **它帮你决定。** `cargo riir scan` 能识别 36 种语言，找出应该先迁移的叶子模块，并给出做或不做的结论。一个测试充分、结构清晰的 Go 服务，**不会**因为"不是 Rust"就拿到绿灯。
- **它帮你规划。** `cargo riir plan` 按波次写出迁移计划，包含边界、要用的 crate（已映射 1,200 多个库名）和检查清单。
- **它检查每一步。** `cargo riir diff` 在相同输入（外加生成的输入）上运行新旧程序并比较结果。`cargo riir init <程序>` 会写出第一份契约。
- **它不翻译代码。** 那是你的 Agent、[c2rust](https://github.com/immunant/c2rust) 或你自己的事。14 个技能按语言说明怎么做。
- **绿色只代表"在运行过的输入上一致"。** 这些输入上退出码和 stdout 相同是证据，不是证明，报告也会列出没有比较的内容。请读[什么时候不该用它](#什么时候不该用它)。
- **离线。** 没有网络，没有遥测；只读文件、输出文本。`cargo riir http` 只和它自己在本机启动的服务器通信。


## 梗 vs. 方法

| 梗 | 这个仓库实际做的事 |
|---|---|
| "用 Rust 重写吧" 🦀 | 只重写*值得重写的部分*，从叶子模块开始，保持原有接口不变 |
| "这个周末全部重写" | 分波次迁移，每一波都能上线、都能回滚 |
| "Blazingly fast 🚀" | `cargo riir diff` 在相同输入上运行新旧程序：先保证输出一致，再谈速度 |
| "无畏并发" | *有畏*的等价性测试：黄金文件、属性测试、差分模糊测试 |
| "默认内存安全" | `cargo riir audit` 统计你偷偷加进去的 `unsafe` |
| "Rust 永远是答案" | `/riir:should-i` 在该说"不"的时候会说**不** |

## 安装

```text
/plugin marketplace add luckberonne/rewrite-it-in-rust      # Claude Code：技能 + 命令 + Agent
/plugin install riir@riir
```

```bash
npx skills add luckberonne/rewrite-it-in-rust               # 任何能读取 SKILL.md 的 Agent（仅技能）
npm install -g cargo-riir                                   # 命令行工具：预编译二进制，不需要 Rust 工具链
cargo binstall cargo-riir                                   # 同一个二进制；或 `cargo install --locked --git https://github.com/luckberonne/rewrite-it-in-rust cargo-riir`
cargo riir --help                                           # 没有安装 Rust 就没有 `cargo`：请用 `cargo-riir --help`
```

没有命令行工具技能也能用，有它会更快。插件包含 14 个技能、11 个 `/riir:*` 命令、4 个 Agent，以及只在迁移期间生效的 hooks（从 `/riir:scan` 开始）；`npx skills add` 只安装技能。预编译二进制、checksum 与签名校验、MCP 服务器和手动安装见 [docs/install.zh-CN.md](https://github.com/luckberonne/rewrite-it-in-rust/blob/main/docs/install.zh-CN.md)（最新的英文版是 [docs/install.md](https://github.com/luckberonne/rewrite-it-in-rust/blob/main/docs/install.md)）。

## 第一条命令

想不安装就看到结论，把 GitHub 仓库粘贴到[网页版](https://luckberonne.github.io/rewrite-it-in-rust/zh-CN/#try)：同样的扫描，在你的浏览器中运行。它也能打开代码的 ZIP 文件，例如 GitHub 上 “Download ZIP” 下载的文件。

对准一个代码库。这是 C 语言项目 [jq](https://github.com/jqlang/jq)（用 `…` 做了删减）：

```console
$ cargo riir scan jq
  Language         Files       Code      Tests
  C                   45     15,866        719
  Shell               14        110      1,184
  …
  Build:  Autotools, Pipenv
  Deps:   0 runtime, 0 with known Rust equivalents (0%) · 6 dev-only, 2 seen in imports
  Route:  C → bindgen, cbindgen, cc, corrosion (CMake), c2rust (first draft only)

  Crab score: 95/100 🦀🦀🦀 BLAZINGLY JUSTIFIED
  Strong case for Rust. Go incremental anyway: seam first, leaf modules, parity at every step.
   + 99% of the code is C/C++/Objective-C: memory-safety bugs are the textbook reason to rewrite it in Rust
   + Tests are 12% of all lines: you already have a parity oracle
   + Medium (15,996 lines): a few incremental iterations

  First targets (leaf-first):
    1. src/iso8601 wave 0 · 239 lines · used by 1
       leaf: depends on nothing internal
    2. src/inject_errors wave 0 · 97 lines · used by 0
       leaf: depends on nothing internal
  …
  ! 1 dependency cycle(s) to break first, e.g. src/jq ↔ src/jv ↔ src/jv_alloc ↔ src/jv_dtoa ↔ src/jv_dtoa_tsd ↔ src/util
  Next: cargo riir plan -o RIIR_PLAN.md  · the /riir:plan command does this inside Claude Code
```
结论从 `🦀🦀🦀 BLAZINGLY JUSTIFIED` 到 `🛑 PLEASE DON'T (yet)`。接着：

```console
$ cargo riir plan jq -o RIIR_PLAN.md       # 波次、边界、crate 对照表、检查清单
$ cargo riir crates requests express libcurl
$ cargo riir scan jq --card crab.svg       # 可分享的评分卡，在本地生成
```

<p align="center"><img src="assets/card-example.svg" alt="jq 的评分卡：95/100，blazingly justified" width="600"></p>

## 验证移植

[`examples/wordfreq`](examples/wordfreq) 里有一个 Python 脚本和两个 Rust 移植版本（先在那里运行 `cargo build --release`）。`cargo riir diff` 读取 `riir.toml` 里的契约，在每个输入上运行两个程序。先是正确的版本，然后是草率的版本（有删减）：

```console
$ cargo riir diff
  ✓ 47 match   ✗ 0 differ
  compared: exit code and stdout, byte for byte
  ⏱  old 0.82s · new 0.12s → 🚀 7.1x faster
  → every input is under 64 KiB (largest: 49 KiB): a port that reads only part of a big file passes. Add one big input.
  → `--fuzz` was not used: add `--fuzz 200` to try inputs nobody wrote.
  Parity holds on every input. Ship the PR, keep the corpus. 🦀

$ cargo riir diff --new './target/release/wordfreq-naive {}'
  ✓ 10 match   ✗ 37 differ, in 4 ways
  ✗ tests/parity/sigma-marks.txt
     24 cases like this · d79e2069 · stdout: a number
       old:       1 a
       new:       2 a
  ✗ tests/parity/gen-19-ja.txt
     11 cases like this · 5fb9c59a · stdout: a symbol became text
       old:      16 錆
       new: total: 0 words, 0 unique
  …
  Blazingly fast and blazingly wrong. Fix the diffs before you post the benchmark.
```
草率的版本假设输入只有 ASCII，用英文手动测试一切正常，遇到第一个带重音的单词就错了。用在你自己的程序上：`cargo riir init <文件>`，添加输入，`cargo riir diff --self-check`，提交，`cargo riir unit pin <单元>`，移植，`cargo riir gate --unit <单元>`。`cargo riir audit` 给移植代码的 `unsafe`、`unwrap` 和 `clone` 打分（从 `🦀 CERTIFIED CRAB` 到 `☢️ C WITH EXTRA STEPS`；本仓库得 95/100，`unsafe` 为零）。

其余内容（`plan --history`、`--profile`、`riir.toml` 契约、模糊测试、`options`、`status`、`guard`、录制的原始输出、CI 和 GitHub Action）见 [docs/in-depth.md](https://github.com/luckberonne/rewrite-it-in-rust/blob/main/docs/in-depth.md)；此前的中文说明在 [docs/in-depth.zh-CN.md](https://github.com/luckberonne/rewrite-it-in-rust/blob/main/docs/in-depth.zh-CN.md)。更多示例：[C](examples/c-to-rust-jsmn)、[JavaScript](examples/js-to-rust-semver) 和一个[现成的 CI workflow](examples/github-actions/riir.yml)。

## 用它移植的程序

四个知名程序，每个都整体移植，并用 `cargo riir` 在手写用例和生成的输入上与原程序比较。每个 fork 都保留了原程序及其历史和许可证。

| 程序 | 原语言 | 移植结果 |
|---|---|---|
| [diff-so-fancy](https://github.com/luckberonne/diff-so-fancy-rust) | Perl | 命令行程序 |
| [marked](https://github.com/luckberonne/marked-rust) | TypeScript | 库和命令行程序 |
| [codespell](https://github.com/luckberonne/codespell-rust) | Python | 命令行程序 |
| [sqlparse](https://github.com/luckberonne/sqlparse-rust) | Python | 库和 `sqlformat` 命令 |

它们是非官方的实验性移植，各自的 README 列出了缺少或不同的部分。它们也暴露了本工具的问题：[0.8.1](CHANGELOG.md) 的许多改动都来自这里。四个之中有两个，通过的 gate 掩盖了长输入上的慢路径，是另外对两个程序计时才发现的。

## ⚖️ RIIR 法庭

从 2016 年起，[ansuz/RIIR](https://github.com/ansuz/RIIR) 一直在收集"RIIR 运动受害者"的举报。我们把 20 位被告带上了法庭：各运行一次 `cargo riir scan`，不得上诉。coreutils 和 xz 得 🦀🦀🦀（89），Git 和 Neovim 是 🦀 HOT PATHS ONLY，Kubernetes 是 🛑 PLEASE DON'T，Bun、fish 和 pnpm 早已招供（✅ ALREADY RUST）。表格见 [docs/tribunal.zh-CN.md](https://github.com/luckberonne/rewrite-it-in-rust/blob/main/docs/tribunal.zh-CN.md)（含结论的英文版：[docs/tribunal.md](https://github.com/luckberonne/rewrite-it-in-rust/blob/main/docs/tribunal.md)）。

## 包含什么

技能：`rewrite-it-in-rust`（总调度）、`should-i-rewrite-it-in-rust`、`rust-ffi-boundary`、
`rust-parity-testing`、`idiomatic-rust-cleanup`、`rust-crate-equivalents`、`c-to-rust`、`cpp-to-rust`、
`python-to-rust`、`js-ts-to-rust`、`go-to-rust`、`java-kotlin-to-rust`、`other-languages-to-rust`、`semi-automatic-migration`。
详细说明见[英文 README](README.md#whats-inside)。

命令：`/riir:scan`、`/riir:plan`、`/riir:port`、`/riir:migrate`、`/riir:polish`、`/riir:verify`、`/riir:audit`、`/riir:crates`、
`/riir:should-i`、`/riir:convince-my-boss`，以及 `/riir:evangelize`（"Rust 布道突击队"先入戏点评你的
仓库……然后告诉你真话）。

### 半自动迁移

`/riir:migrate`（或任何 Agent 里的 `semi-automatic-migration` 技能）每一轮迁移一个单元，然后暂停；`/riir:migrate 3` 连做三个，`wave` 做完计划中的一波。Agent 负责翻译，由 `cargo riir gate --unit` 裁决。任何时刻都可以续上（`cargo riir next --resume`）。接受差异、放宽契约、在没有明确替代品时选 crate、改公共接口、在边界之外使用 `unsafe`、推送或删除原代码之前，它一定会先问你；它从不推送，也从不删除。成本：每个单元至少三个 Agent 上下文，每次尝试还要构建和模糊测试，是一次性移植的数倍；先跑一个单元看看。

忠实的移植追求的是行为一致，而不是易读。`/riir:polish`（或同一技能中的 "Polish" 一节）是单元通过之后的整理轮次：小步修改，每一步只有在 `cargo riir gate` 通过后才提交，并且不改变行为。

`cargo riir hooks` 只打印、不写入 Claude Code 配置（加 `--for codex`、`gemini-cli` 或 `opencode` 则为相应 Agent 的配置）：拒绝修改 `riir.toml`、已固定的用例、`riir-known.toml`、`riir.migrate.toml`、`riir.ported.toml` 和原代码，拒绝 `git stash`、`reset --hard`、`clean`、`push` 和 `--no-verify`；在 Agent 停下前运行 `gate --unit`，压缩上下文后打印 `next --resume`。插件自带这些 hooks（`hooks/hooks.json`），在有单元被固定或正在移植时生效；其他时候，在有迁移的项目里只拒绝属于人的步骤（`unit reopen`、`unit answer`、`unit forget --restart`、`diff --accept`）以及对只由本工具写入的 `riir.migrate.toml` 和 `riir.ported.toml` 的修改（`cargo riir hooks` 一并打印的 `permissions.deny` 规则始终生效：只放进被迁移的项目）。它们是围栏，不是裁判：`--bare` 和其他 Agent 不会运行它们，脚本也能写入 hook 看不到的文件。无论 hooks 是否运行，`gate` 都会与固定的提交比较。OpenCode 的只拒绝修改；Cursor、Copilot 和 aider 没有本工具提供的 hooks：用技能加 gate。[examples/lints](examples/lints) 提供可直接复制的 clippy 配置。详见英文文档 [docs/in-depth.md](docs/in-depth.md)。

## 规则

1. **绝不一次性重写。** 每个部分被验证之前，旧系统一直运行。
2. **从叶子模块开始。** 先移植没有其他模块依赖的部分，每一步都小而可回滚。
3. **先保证行为一致，再追求地道写法。** 连 bug 一起移植（用 `// PARITY:` 标注），之后单独修复。
4. **用证据说话。** 每个 PR 都附带等价性测试数据。"能编译"不等于测试通过。
5. **边界要窄。** 每块内存只有一个所有者，panic 不跨越 FFI，头文件自动生成。
6. **知道何时停下。** "只重写热点路径"和"不要重写"都是合理的结论。

## 语言

| 来源语言 | 常用桥接方式 | 技能 |
|---|---|---|
| C | 在 C 头文件后面放 Rust `staticlib`、cbindgen/bindgen、corrosion，c2rust 只做初稿 | `c-to-rust` |
| C++ | cxx、corrosion，Qt 用 cxx-qt | `cpp-to-rust` |
| Python | PyO3 + maturin 原生扩展 | `python-to-rust` |
| JavaScript / TypeScript | napi-rs 插件、wasm-bindgen | `js-ts-to-rust` |
| Go | 通过 gRPC/HTTP 的绞杀者模式（tonic、axum）、cgo | `go-to-rust` |
| Java / Kotlin | UniFFI、Panama FFM + jextract、JNI | `java-kotlin-to-rust` |
| C#、Ruby、PHP、Elixir、Swift、Dart、Lua、R、Fortran、Zig、Shell、COBOL…… | csbindgen、magnus、ext-php-rs、rustler、UniFFI、flutter_rust_bridge、mlua、extendr、C ABI、进程边界 | `other-languages-to-rust` |

## 什么时候不该用它

- **你想要一个翻译器。** 这里没有任何东西会翻译代码。C 项目可以先用 [c2rust](https://github.com/immunant/c2rust)
  生成机械的初稿，再交给 `c-to-rust` 和 `idiomatic-rust-cleanup` 技能。
- **你需要对所有输入的证明。** `cargo riir diff` 只比较它实际运行过的输入（语料、契约里的用例和生成的输入）上的
  退出码、stdout 以及（需要时）stderr。这是证据，不是证明。形式化等价和回放生产流量不在范围内。
- **你关心的行为不在输出里。** HTTP 调用、数据库写入和图形界面都不会被比较，写到契约未指定位置的文件也不会。让副作用出现在输出里
  （导出数据表、记录请求），或者用别的方式测试。
- **慢是因为算法或 I/O。** 先做性能分析。平方复杂度循环移植到 Rust 还是平方复杂度，只是更快一点；等数据库的
  服务在 Rust 里也要等同样久。
- **没人会维护这份 Rust。** 团队里没人能改的移植是负债。`should-i-rewrite-it-in-rust` 技能先问人，再问代码。
- **你想让分数替你做决定。** 螃蟹分数是基于语言、测试、规模、依赖和导入图的启发式判断。它开启讨论，
  不会替你读代码。

## 常见问题

**这是个玩笑吗？** README 是。技能不是：它们基于公开的迁移经验，并且会告诉你什么时候*不该*迁移。

**它会自动重写我的整个项目吗？** 不会，你也不应该想要那样。

**`cargo riir` 会上传我的代码吗？** 不会。没有网络访问，没有遥测。

**和 Rust 项目或 Rust 基金会有关系吗？** 没有。这是一个独立的社区项目。"Rust" 是 Rust 基金会的商标。
螃蟹是我们自己画的。

## 参与贡献

欢迎提 PR，尤其是：[`data/crate-map.toml`](data/crate-map.toml) 里的 crate 映射（之后重新生成技能里的表格，见 [CONTRIBUTING.md](CONTRIBUTING.md)）、你在真实迁移中踩到的行为陷阱（越具体越好）、新的语言路线和真实的迁移前后示例。

## 许可证

[MIT](LICENSE)
