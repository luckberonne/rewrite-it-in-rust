# El tribunal del RIIR

> Traducción anterior de esta sección, movida desde el README. Las cifras pueden estar desactualizadas. La versión al día, en inglés, está en [install.md](install.md), [in-depth.md](in-depth.md) y [tribunal.md](tribunal.md).

## ⚖️ El tribunal del RIIR

Desde 2016, [ansuz/RIIR](https://github.com/ansuz/RIIR) junta denuncias de víctimas de la "agenda
RIIR": unos 190 issues, la mayoría titulados *Rewrite X in Rust*. Llevamos a los acusados a
juicio: un clon superficial de cada rama principal, un `cargo riir scan`, sin apelación.

| Acusado | Denuncia | Commit | Código | Veredicto |
|---|---|---|---|---|
| GNU coreutils | [#156](https://github.com/ansuz/RIIR/issues/156) | `e7ac33c` | 74k líneas · C 98% | 🦀🦀🦀 BLAZINGLY JUSTIFIED (89) |
| xz | [#123](https://github.com/ansuz/RIIR/issues/123) | `59fe283` | 31k · C 97% | 🦀🦀🦀 BLAZINGLY JUSTIFIED (89) |
| atop | [#155](https://github.com/ansuz/RIIR/issues/155) | `2d4efb8` | 39k · C 99%, sin tests | 🦀🦀 STRIKE FORCE APPROVED (65) |
| Linux | [#51](https://github.com/ansuz/RIIR/issues/51) | `204d9a620` | 28,3M · C 99%, 116k líneas de Rust | 🦀🦀 STRIKE FORCE APPROVED (65) |
| CPython | [#178](https://github.com/ansuz/RIIR/issues/178) | `35585a0` | 1,06M · C 70%, Python 29% | 🦀🦀 STRIKE FORCE APPROVED (61) |
| Git | [#174](https://github.com/ansuz/RIIR/issues/174) | `dec13ab` | 375k · C 81% | 🦀 HOT PATHS ONLY (59) |
| Neovim | [#173](https://github.com/ansuz/RIIR/issues/173) | `d30edbe` | 367k · C 76%, Lua 23% | 🦀 HOT PATHS ONLY (58) |
| Bitcoin Core | [#23](https://github.com/ansuz/RIIR/issues/23) | `8261ea5` | 221k · C++ 80%, C 16% | 🦀 HOT PATHS ONLY (54) |
| Blender | [#29](https://github.com/ansuz/RIIR/issues/29) | `c424b0da` | 3,26M · C++ 85%, Python 11% | 🦀 HOT PATHS ONLY (52) |
| pytest | [#176](https://github.com/ansuz/RIIR/issues/176) | `35ace93` | 33k · Python 100% | 🦀 HOT PATHS ONLY (50) |
| Homebrew | [#157](https://github.com/ansuz/RIIR/issues/157) | `56fb96c` | 137k · Ruby 96% | 🦀 HOT PATHS ONLY (40) |
| Kubernetes | [#168](https://github.com/ansuz/RIIR/issues/168) | `be76cbd3` | 680k · Go 97% | 🛑 PLEASE DON'T (yet) (30) |
| TypeScript | [#150](https://github.com/ansuz/RIIR/issues/150) | `fa381208a` | 282k · Go 83%, TypeScript 16% | 🛑 PLEASE DON'T (yet) (30) |
| Bun | [#187](https://github.com/ansuz/RIIR/issues/187) | `eb769f9e4` | 2,61M · casi todo Rust | ✅ ALREADY RUST |
| mold | [#192](https://github.com/ansuz/RIIR/issues/192) | `9b7bdb2` | 72k · casi todo Rust | ✅ ALREADY RUST |
| pnpm | [#191](https://github.com/ansuz/RIIR/issues/191) | `d9e57c5` | 853k · casi todo Rust | ✅ ALREADY RUST |
| Codex CLI | [#166](https://github.com/ansuz/RIIR/issues/166) | `7012841` | 1,29M · casi todo Rust | ✅ ALREADY RUST |
| librsvg | [#146](https://github.com/ansuz/RIIR/issues/146) | `96cfcc3` | 40k · casi todo Rust | ✅ ALREADY RUST |
| fish | [#94](https://github.com/ansuz/RIIR/issues/94) | `c2fefc1` | 86k · casi todo Rust | ✅ ALREADY RUST |
| el propio ansuz/RIIR | [#165](https://github.com/ansuz/RIIR/issues/165) | `202710a` | un README y un PNG | 🤷 NOTHING TO OXIDIZE |

Escaneado el 2026-12-22 con cargo-riir 0.6.1: deja fuera
amalgamas y scripts empaquetados. Los veredictos son una heurística (lenguajes, tests, tamaño, dependencias y
grafo de imports): sirven para abrir la conversación, no son una sentencia. Para reproducir
cualquiera: `git clone --depth 1 https://github.com/git/git && cargo riir scan git`.

