# RIIR 法庭

> 这一节原先的中文版，从 README 移到这里，数字可能已过时。最新的英文版见 [install.md](install.md)、[in-depth.md](in-depth.md) 和 [tribunal.md](tribunal.md)。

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
| Kubernetes | [#168](https://github.com/ansuz/RIIR/issues/168) | `be76cbd3` | 68 万行 · Go 97% | 🛑 PLEASE DON'T (yet) (30) |
| TypeScript | [#150](https://github.com/ansuz/RIIR/issues/150) | `fa381208a` | 28.2 万行 · Go 83%，TypeScript 16% | 🛑 PLEASE DON'T (yet) (30) |
| Bun | [#187](https://github.com/ansuz/RIIR/issues/187) | `eb769f9e4` | 261 万行 · 主要是 Rust | ✅ ALREADY RUST |
| mold | [#192](https://github.com/ansuz/RIIR/issues/192) | `9b7bdb2` | 7.2 万行 · 主要是 Rust | ✅ ALREADY RUST |
| pnpm | [#191](https://github.com/ansuz/RIIR/issues/191) | `d9e57c5` | 85.3 万行 · 主要是 Rust | ✅ ALREADY RUST |
| Codex CLI | [#166](https://github.com/ansuz/RIIR/issues/166) | `7012841` | 129 万行 · 主要是 Rust | ✅ ALREADY RUST |
| librsvg | [#146](https://github.com/ansuz/RIIR/issues/146) | `96cfcc3` | 4 万行 · 主要是 Rust | ✅ ALREADY RUST |
| fish | [#94](https://github.com/ansuz/RIIR/issues/94) | `c2fefc1` | 8.6 万行 · 主要是 Rust | ✅ ALREADY RUST |
| ansuz/RIIR 本身 | [#165](https://github.com/ansuz/RIIR/issues/165) | `202710a` | 一个 README 和一张 PNG | 🤷 NOTHING TO OXIDIZE |

扫描日期：2026-12-22（使用 cargo-riir 0.6.1：它不计入合并源文件和打包脚本）。判决基于语言、测试、规模、依赖和导入关系的启发式规则，只是讨论的起点，
不是最终裁决。

