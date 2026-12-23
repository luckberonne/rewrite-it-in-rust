<p align="center">
  <img src="assets/banner.svg" alt="Have you considered REWRITE IT IN RUST？把任何代码库迁移到 Rust 的技能、插件与命令行工具" width="100%">
</p>

<p align="center">
  <a href="https://github.com/luckberonne/rewrite-it-in-rust/actions/workflows/ci.yml"><img src="https://github.com/luckberonne/rewrite-it-in-rust/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://luckberonne.github.io/rewrite-it-in-rust/"><img src="https://img.shields.io/badge/%E7%BD%91%E7%AB%99-%E5%9C%A8%E7%BA%BF-f74c00" alt="网站"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT"></a>
  <img src="https://img.shields.io/badge/Claude_Code-plugin-f74c00" alt="Claude Code 插件">
  <img src="https://img.shields.io/badge/Agent_Skills-13-f74c00" alt="13 个 Agent Skills">
  <img src="https://img.shields.io/badge/unsafe-forbidden-success" alt="禁止 unsafe">
</p>

<p align="center"><a href="README.md">English</a> · <a href="README.es.md">Español</a> · <b>简体中文</b></p>

> **你考虑过用 Rust 重写吗？**
> —— 每个技术评论区里总有人这么问

现在你的编程 Agent 也会这么问了，不过**这一次它带着迁移计划、等价性测试和退出策略**。

**rewrite-it-in-rust** 是一套把*任何*代码库迁移到 Rust 的工具包：C、C++、Python、
JavaScript/TypeScript、Go、Java/Kotlin、C#、Ruby、PHP、Elixir、Shell 脚本，甚至 COBOL。
核心原则是**渐进式迁移**：一次一个模块，每一步都有证据证明行为没有改变。它包括：

- 🧠 **13 个 Agent Skills**（支持 Claude Code、Codex、Cursor、Gemini CLI、Copilot、OpenCode、Windsurf，
  以及任何能读取 `SKILL.md` 的 Agent）
- 🔌 **Claude Code 插件**：斜杠命令（`/riir:scan`、`/riir:plan`、`/riir:port` 等）和三个子 Agent
  （移植者、等价性检查员、unsafe 审计员）
- 🦀 **`cargo riir`** 命令行工具：扫描代码库、规划迁移波次、为 1,200 多个库找到对应的 Rust crate、
  对比新旧程序的输出、给你的 `unsafe` 打分

外表是梗，内核是一本迁移手册。

**它的用途：判断一个代码库*是否*值得迁移到 Rust，以及*怎么*迁移。** `cargo riir scan` 能识别 36 种语言及其
依赖清单，把 1,200 多个库名映射到 crate，找出应该先迁移的叶子模块，并给出做或不做的结论；`/riir:should-i`
和 `/riir:convince-my-boss` 把它变成一个决定和一份商业论证。之后，一致性工具（`riir.toml` 契约、生成的输入、
变异测试）用你提供的输入验证每一步，并且只说它验证过的东西。

<p align="center">
  <img src="assets/demo.gif" alt="演示：cargo riir 扫描 jq，抓住一个又快又错的 Rust 移植版本，并发现 ansuz/RIIR 里没有可以重写的代码" width="100%">
</p>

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

**Claude Code（插件：技能 + 命令 + Agent）**

```text
/plugin marketplace add luckberonne/rewrite-it-in-rust
/plugin install riir@riir
```

**任意 Agent（[skills.sh](https://skills.sh)）**

```bash
npx skills add luckberonne/rewrite-it-in-rust
```

**命令行工具**（可选，技能没有它也能用）

```bash
npm install -g cargo-riir           # 预编译二进制，不需要 Rust 工具链
cargo binstall cargo-riir           # 同一个二进制，通过 cargo-binstall 安装
cargo install --locked --git https://github.com/luckberonne/rewrite-it-in-rust cargo-riir   # 从源码编译
```

也可以从 [Releases](https://github.com/luckberonne/rewrite-it-in-rust/releases/latest) 下载 Linux、macOS、Windows 的预编译版本。在 Linux 上，npm 和 GitHub Action 安装的是静态版本（`-musl`），可在任何发行版上运行，包括 Alpine；在 `-gnu` 版本无法运行的系统上，cargo-binstall 也会选用它。`-gnu` 版本扫描稍快，但需要 glibc 2.34 或更高（Ubuntu 22.04+、Debian 12+）。v0.5.3 及更早的版本只有 `-gnu`。

**MCP 服务器**（适合更喜欢调用工具而不是 shell 命令的 Agent）

```bash
claude mcp add --scope user riir -- cargo-riir mcp   # `cargo riir setup` 会打印 Codex、Cursor、Gemini CLI 和 OpenCode 的配置
```

Agent 会得到 `scan`、`plan`、`crates`、`status` 和 `audit` 这几个工具：`scan`、`crates`、`status`、
`audit` 返回 JSON，`plan` 返回 Markdown。未启用 `--allow-diff` 时，服务器只读取文件，不打开网络端口。
`diff` 始终执行 `./riir.toml`，因此默认关闭；即使启用 `--allow-diff`，Agent 也不能传入命令、输入
或其他契约，只能调整比较参数。

## 60 秒上手

```console
$ cargo riir scan ./my-project        # 语言、依赖、结论、优先迁移的模块
$ cargo riir plan -o RIIR_PLAN.md     # 迁移波次、边界、crate 对照表、检查清单
$ cargo riir crates requests express github.com/spf13/cobra libcurl
$ cargo riir diff --old 'python3 old.py {}' --new './target/release/new {}' --inputs tests/parity/
$ cargo riir audit --fail-under 75    # "螃蟹纯度"评分
```

结论从 `🦀🦀🦀 BLAZINGLY JUSTIFIED` 到 `🛑 PLEASE DON'T (yet)`。一个测试充分、结构清晰的 Go 服务，
**不会**因为"不是 Rust"就拿到绿灯。

[`examples/wordfreq`](examples/wordfreq) 里有一个 Python 脚本和两个 Rust 移植版本。正确的版本在
45 个输入上全部一致；草率的版本假设输入只有 ASCII，用英文手动测试时一切正常，遇到第一个带重音的
单词就错了：`cargo riir diff` 报告 35 处差异，并提示 *"Blazingly fast and blazingly wrong"*。

另有两个示例：[`examples/c-to-rust-jsmn`](examples/c-to-rust-jsmn) 把 C 语言的 JSON 分词器 jsmn 移植到它自己的
头文件之后；[`examples/js-to-rust-semver`](examples/js-to-rust-semver) 把 npm 的 `semver` 与同名 crate 对比：
后者每十个是非题就答错一个，而手写的移植版本一个也没错。

把检查写进代码旁边的 `riir.toml`：命令、语料、带参数 / stdin / 环境变量的用例、用来屏蔽时间戳和临时路径的
正则、浮点容差，以及有意保留的差异（每条都要写明原因）。这样 CI、PR 和每台机器运行的都是同一个
`cargo riir diff`。`--markdown` 生成 PR 摘要，`--record` 记录每次运行，`cargo riir status` 显示一致性随时间
的变化以及在哪个提交被破坏。`--fuzz 200` 会再加入 200 个由语料变异而来的输入（Unicode、非法 UTF-8、CRLF、
边界数字、打乱的行……）：只记住了语料输出的移植能通过语料，却会在这里失败。每类失败会挑一个例子，
缩减到真正起作用的几个字节，保存在 `.riir/findings/`；打印出的种子可以重现全部结果。

在 CI 中，`--junit riir-junit.xml` 会生成任何 JUnit 查看器都能显示的报告；这个 action 会安装预编译的二进制
（并校验 checksum）。[`examples/github-actions/riir.yml`](examples/github-actions/riir.yml) 是一个现成的
workflow：scan、带生成输入的一致性检查、status、audit，并把报告作为 artifact 上传。

```yaml
- uses: luckberonne/rewrite-it-in-rust@v0.6.0   # 把 cargo-riir 放进 PATH
- run: cargo riir diff --fuzz 200 --seed 1 --junit riir-junit.xml --markdown >> "$GITHUB_STEP_SUMMARY"
```

测试真的能发现 bug 吗？[cargo-mutants](https://mutants.rs) 会在移植代码里植入小错误，看是否有测试失败：
示例的一致性测试 15 个全部捕获。但要注意：只用一份英文样本测试时，草率版本*同样*拿到 7/7，却在 47 个用例中
错了 37 个。变异测试改的是代码，不是输入。两者缺一不可。

## 分享你的结论

```console
$ cargo riir scan ./jq --card crab.svg --badge crab-badge.svg
```

<p align="center"><img src="assets/card-example.svg" alt="jq 的评分卡：94/100，blazingly justified" width="600"></p>

两张图片都在本地生成，不依赖任何图片服务。`audit` 也支持这两个参数。

## ⚖️ RIIR 法庭

从 2016 年起，[ansuz/RIIR](https://github.com/ansuz/RIIR) 一直在收集"RIIR 运动受害者"的举报：
大约 190 个 issue，多数标题为 *Rewrite X in Rust*。我们把被告们带上了法庭：浅克隆默认分支，
运行一次 `cargo riir scan`，不得上诉。

| 被告 | 举报 | 提交 | 代码 | 判决 |
|---|---|---|---|---|
| GNU coreutils | [#156](https://github.com/ansuz/RIIR/issues/156) | `e7ac33c` | 7.4 万行 · C 98% | 🦀🦀🦀 BLAZINGLY JUSTIFIED (89) |
| xz | [#123](https://github.com/ansuz/RIIR/issues/123) | `59fe283` | 3.1 万行 · C 97% | 🦀🦀🦀 BLAZINGLY JUSTIFIED (89) |
| atop | [#155](https://github.com/ansuz/RIIR/issues/155) | `2d4efb8` | 3.9 万行 · C 99%，没有测试 | 🦀🦀 STRIKE FORCE APPROVED (65) |
| Linux | [#51](https://github.com/ansuz/RIIR/issues/51) | `204d9a620` | 2830 万行 · C 99%，其中 Rust 11.6 万行 | 🦀🦀 STRIKE FORCE APPROVED (65) |
| CPython | [#178](https://github.com/ansuz/RIIR/issues/178) | `35585a0` | 106 万行 · C 70%，Python 29% | 🦀🦀 STRIKE FORCE APPROVED (61) |
| Git | [#174](https://github.com/ansuz/RIIR/issues/174) | `dec13ab` | 37.5 万行 · C 81% | 🦀 HOT PATHS ONLY (59) |
| Neovim | [#173](https://github.com/ansuz/RIIR/issues/173) | `d30edbe` | 36.7 万行 · C 76%，Lua 23% | 🦀 HOT PATHS ONLY (58) |
| Bitcoin Core | [#23](https://github.com/ansuz/RIIR/issues/23) | `8261ea5` | 22.1 万行 · C++ 80%，C 16% | 🦀 HOT PATHS ONLY (54) |
| Blender | [#29](https://github.com/ansuz/RIIR/issues/29) | `c424b0da` | 326 万行 · C++ 85%，Python 11% | 🦀 HOT PATHS ONLY (52) |
| pytest | [#176](https://github.com/ansuz/RIIR/issues/176) | `35ace93` | 3.3 万行 · Python 100% | 🦀 HOT PATHS ONLY (50) |
| Homebrew | [#157](https://github.com/ansuz/RIIR/issues/157) | `56fb96c` | 13.7 万行 · Ruby 96% | 🦀 HOT PATHS ONLY (40) |
| Bun | [#187](https://github.com/ansuz/RIIR/issues/187) | `eb769f9e4` | 283 万行 · Rust 75% | 🛑 PLEASE DON'T (yet) (39) |
| Kubernetes | [#168](https://github.com/ansuz/RIIR/issues/168) | `be76cbd3` | 68 万行 · Go 97% | 🛑 PLEASE DON'T (yet) (30) |
| TypeScript | [#150](https://github.com/ansuz/RIIR/issues/150) | `fa381208a` | 28.2 万行 · Go 83%，TypeScript 16% | 🛑 PLEASE DON'T (yet) (20) |
| mold | [#192](https://github.com/ansuz/RIIR/issues/192) | `9b7bdb2` | 7.2 万行 · 主要是 Rust | ✅ ALREADY RUST |
| pnpm | [#191](https://github.com/ansuz/RIIR/issues/191) | `d9e57c5` | 85.3 万行 · 主要是 Rust | ✅ ALREADY RUST |
| Codex CLI | [#166](https://github.com/ansuz/RIIR/issues/166) | `7012841` | 129 万行 · 主要是 Rust | ✅ ALREADY RUST |
| librsvg | [#146](https://github.com/ansuz/RIIR/issues/146) | `96cfcc3` | 4 万行 · 主要是 Rust | ✅ ALREADY RUST |
| fish | [#94](https://github.com/ansuz/RIIR/issues/94) | `c2fefc1` | 8.6 万行 · 主要是 Rust | ✅ ALREADY RUST |
| ansuz/RIIR 本身 | [#165](https://github.com/ansuz/RIIR/issues/165) | `202710a` | 一个 README 和一张 PNG | 🤷 NOTHING TO OXIDIZE |

Bun 有四分之三是 Rust，却仍被判 PLEASE DON'T：扫描把它仓库里的一份 SQLite 副本和一个打包生成的脚本当成了它自己的代码，使 Rust 占比低于判为 ALREADY RUST 所需的 80%。删掉这两个文件就会是 ALREADY RUST。错在本庭，不在 Bun。

扫描日期：2026-12-22（cargo-riir 0.6.0）。判决基于语言、测试、规模、依赖和导入关系的启发式规则，只是讨论的起点，
不是最终裁决。

## 包含什么

技能：`rewrite-it-in-rust`（总调度）、`should-i-rewrite-it-in-rust`、`rust-ffi-boundary`、
`rust-parity-testing`、`idiomatic-rust-cleanup`、`rust-crate-equivalents`、`c-to-rust`、`cpp-to-rust`、
`python-to-rust`、`js-ts-to-rust`、`go-to-rust`、`java-kotlin-to-rust`、`other-languages-to-rust`。
详细说明见[英文 README](README.md#whats-inside)。

命令：`/riir:scan`、`/riir:plan`、`/riir:port`、`/riir:verify`、`/riir:audit`、`/riir:crates`、
`/riir:should-i`、`/riir:convince-my-boss`，以及 `/riir:evangelize`（"Rust 布道突击队"先入戏点评你的
仓库……然后告诉你真话）。

## 规则

1. **绝不一次性重写。** 每个部分被验证之前，旧系统一直运行。
2. **从叶子模块开始。** 先移植没有其他模块依赖的部分，每一步都小而可回滚。
3. **先保证行为一致，再追求地道写法。** 连 bug 一起移植（用 `// PARITY:` 标注），之后单独修复。
4. **用证据说话。** 每个 PR 都附带等价性测试数据。"能编译"不等于测试通过。
5. **边界要窄。** 每块内存只有一个所有者，panic 不跨越 FFI，头文件自动生成。
6. **知道何时停下。** "只重写热点路径"和"不要重写"都是合理的结论。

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

## 许可证

[MIT](LICENSE)
