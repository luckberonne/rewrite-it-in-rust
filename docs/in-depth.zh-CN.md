# cargo riir 详解

> 这一节原先的中文版，从 README 移到这里，数字可能已过时。最新的英文版见 [install.md](install.md)、[in-depth.md](in-depth.md) 和 [tribunal.md](tribunal.md)。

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

哪些代码算作程序本身：不包括依赖（`vendor/`、`node_modules/`……）、生成的文件，以及文档、示例和基准测试
（`docs/`、`examples/`……，除非别处没有任何代码）。也不包括存放第三方库副本的 `deps/` 目录：当其中某个子目录
带有与项目不同的许可证文件时，才会这样认定，但这并不能证明没有人改过那些代码。同样不包括用来试用各个包的
`playground/` 或 `playgrounds/` 目录：只有当其中自身的 `package.json` 都标记为 `private`，并且仓库在该目录之外
有未这样标记的包时才会排除，因此会发布的 playground，或旁边没有任何发布包的应用，仍然计入。嵌套在目录内另一个
包里面的包不需要这个标记。输出会说明 `deps/`、文档、示例和 playground 中哪些没有计入，`--all-dirs` 则全部计入。

[`examples/wordfreq`](../examples/wordfreq) 里有一个 Python 脚本和两个 Rust 移植版本。正确的版本在
47 个输入上全部一致；草率的版本假设输入只有 ASCII，用英文手动测试时一切正常，遇到第一个带重音的
单词就错了：`cargo riir diff` 报告 37 处差异，并提示 *"Blazingly fast and blazingly wrong"*。

另有两个示例：[`examples/c-to-rust-jsmn`](../examples/c-to-rust-jsmn) 把 C 语言的 JSON 分词器 jsmn 移植到它自己的
头文件之后；[`examples/js-to-rust-semver`](../examples/js-to-rust-semver) 把 npm 的 `semver` 与同名 crate 对比：
后者每十个是非题就答错一个，而手写的移植版本一个也没错。

`cargo riir init legacy/wordfreq.py` 会写出第一份有待修改的 `riir.toml`：原程序的命令、位于
`./target/release/` 的 `new`、放在 `tests/parity/` 的输入，以及 `[gate] original`（缺少它，gate 的 `audit`
就无从检查）。它还会把 `target/` 和 `.riir/`（以及 `__pycache__/`）加入 `.gitignore`。Python、JavaScript、Ruby、
Perl、PHP、Lua 和 shell 的命令可从文件推断；其他语言请给出 `--old './build/tool {}'`。它从不覆盖已有的契约，
也不编写用例。

把检查写进代码旁边的 `riir.toml`：命令、语料、带参数 / stdin / 环境变量的用例、用来屏蔽时间戳和临时路径的
正则、浮点容差，以及有意保留的差异（每条都要写明原因）。这样 CI、PR 和每台机器运行的都是同一个
`cargo riir diff`。`--markdown` 生成 PR 摘要，`--record` 记录每次运行，`cargo riir status` 显示一致性随时间
的变化以及在哪个提交被破坏。`--fuzz 200` 会再加入 200 个由语料变异而来的输入（Unicode、非法 UTF-8、CRLF、
边界数字、打乱的行……）：只记住了语料输出的移植能通过语料，却会在这里失败。每类失败会挑一个例子，
缩减到真正起作用的几个字节，保存在 `.riir/findings/`；打印出的种子可以重现全部结果。如果某个程序在所有用例上都
无法运行（找不到、没有执行权限或缺少解释器），输出会指出是哪个程序以及该检查什么，并且不保存任何输入。

在 CI 中，`--junit riir-junit.xml` 会生成任何 JUnit 查看器都能显示的报告；这个 action 会安装预编译的二进制
（并校验 checksum）。[`examples/github-actions/riir.yml`](../examples/github-actions/riir.yml) 是一个现成的
workflow：scan、带生成输入的一致性检查、status、audit，并把报告作为 artifact 上传。

```yaml
- uses: luckberonne/rewrite-it-in-rust@v0.13.0   # 把 cargo-riir 放进 PATH
- run: cargo riir diff --fuzz 200 --seed 1 --junit riir-junit.xml --markdown >> "$GITHUB_STEP_SUMMARY"
```

测试真的能发现 bug 吗？[cargo-mutants](https://mutants.rs) 会在移植代码里植入小错误，看是否有测试失败：
示例的一致性测试 15 个全部捕获。但要注意：只用一份英文样本测试时，草率版本*同样*拿到 7/7，却在 47 个用例中
错了 37 个。变异测试改的是代码，不是输入。两者缺一不可。

## 分享你的结论

```console
$ cargo riir scan ./jq --card crab.svg --badge crab-badge.svg
```

<p align="center"><img src="../assets/card-example.svg" alt="jq 的评分卡：95/100，blazingly justified" width="600"></p>

两张图片都在本地生成，不依赖任何图片服务。`audit` 也支持这两个参数。

