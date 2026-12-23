<p align="center">
  <img src="assets/banner.svg" alt="¿Consideraste reescribirlo en Rust? Skills, plugin y CLI para migrar cualquier código a Rust" width="100%">
</p>

<p align="center">
  <a href="https://github.com/luckberonne/rewrite-it-in-rust/actions/workflows/ci.yml"><img src="https://github.com/luckberonne/rewrite-it-in-rust/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://luckberonne.github.io/rewrite-it-in-rust/"><img src="https://img.shields.io/badge/sitio_web-en_vivo-f74c00" alt="Sitio web"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/licencia-MIT-blue" alt="Licencia MIT"></a>
  <img src="https://img.shields.io/badge/Claude_Code-plugin-f74c00" alt="Plugin de Claude Code">
  <img src="https://img.shields.io/badge/Agent_Skills-13-f74c00" alt="13 Agent Skills">
  <img src="https://img.shields.io/badge/unsafe-prohibido-success" alt="unsafe prohibido">
</p>

<p align="center"><a href="README.md">English</a> · <b>Español</b> · <a href="README.zh-CN.md">简体中文</a></p>

> **¿Consideraste reescribirlo en Rust?**
> — alguien, en cada hilo de comentarios, desde siempre

Ahora tu agente de código también lo puede decir, pero **este viene con un plan, una batería de
tests de paridad y una estrategia de salida**.

**rewrite-it-in-rust** es un kit para migrar *cualquier* código a Rust — C, C++, Python,
JavaScript/TypeScript, Go, Java/Kotlin, C#, Ruby, PHP, Elixir, scripts de shell, hasta COBOL — **de a
poco**, un módulo por vez, con pruebas de que nada se rompió. Trae:

- 🧠 **13 Agent Skills** (funcionan en Claude Code, Codex, Cursor, Gemini CLI, Copilot, OpenCode,
  Windsurf y cualquier agente que lea `SKILL.md`)
- 🔌 **Un plugin de Claude Code** con comandos (`/riir:scan`, `/riir:plan`, `/riir:port`, …) y tres
  subagentes (porter, verificador de paridad, auditor de `unsafe`)
- 🦀 **`cargo riir`**, una CLI chiquita que escanea el código, arma las olas de migración, mapea más de
  1.200 librerías a crates de Rust, compara el comportamiento viejo contra el nuevo y califica tu `unsafe`

Es un meme por fuera y un manual de migración por dentro.

**Para qué sirve: decidir *si* conviene llevar un código a Rust, y *cómo*.** `cargo riir scan` lee 36
lenguajes y sus manifiestos, mapea más de 1.200 librerías a crates, encuentra los módulos hoja por
donde empezar y da un veredicto de sí o no; `/riir:should-i` y `/riir:convince-my-boss` lo convierten
en una decisión y un caso de negocio. Después, las herramientas de paridad (un contrato `riir.toml`,
entradas generadas, mutation testing) verifican cada paso con las entradas que les des, y dicen
exactamente eso, ni más ni menos.

<p align="center">
  <img src="assets/demo.gif" alt="Demo: cargo riir escanea jq, atrapa un port ingenuo rápido pero incorrecto y no encuentra nada que oxidar en ansuz/RIIR" width="100%">
</p>

## El meme vs. el método

| El meme | Lo que hace este repo |
|---|---|
| "Reescribilo en Rust" 🦀 | Reescribir *las partes correctas*, empezando por las hojas, detrás de la misma interfaz |
| "Lo reescribimos todo este finde" | Olas. Cada una se despliega y se puede revertir |
| "Blazingly fast 🚀" | `cargo riir diff` corre viejo y nuevo con las mismas entradas: primero salida idéntica, después velocidad |
| "Concurrencia sin miedo" | Tests de paridad *con* miedo: golden files, property tests, fuzzing diferencial |
| "Memory safe por defecto" | `cargo riir audit` cuenta el `unsafe` que se coló |
| "Rust siempre es la respuesta" | `/riir:should-i` dice **que no** cuando es que no |
| "Convencé a tu jefe" | `/riir:convince-my-boss` escribe un caso de negocio sobrio, con fuentes y sin memes |

## Instalación

**Claude Code (plugin: skills + comandos + agentes)**

```text
/plugin marketplace add luckberonne/rewrite-it-in-rust
/plugin install riir@riir
```

**Cualquier agente ([skills.sh](https://skills.sh))**

```bash
npx skills add luckberonne/rewrite-it-in-rust
```

**Pedíselo a tu agente**

```text
Instalá las Agent Skills de https://github.com/luckberonne/rewrite-it-in-rust (instrucciones en AGENTS.md)
```

**A mano**

```bash
git clone https://github.com/luckberonne/rewrite-it-in-rust
cp -r rewrite-it-in-rust/skills/* ~/.claude/skills/      # o la carpeta de skills de tu agente
```

**La CLI** (opcional: las skills funcionan sin ella, pero con ella van más rápido)

```bash
npm install -g cargo-riir           # binario precompilado, sin toolchain de Rust
cargo binstall cargo-riir           # el mismo binario, con cargo-binstall
cargo install --locked --git https://github.com/luckberonne/rewrite-it-in-rust cargo-riir   # desde el código
cargo riir --help                   # o cargo-riir --help
```

O bajá un binario precompilado para Linux (x86_64, ARM64), macOS (Apple Silicon) o Windows desde
[Releases](https://github.com/luckberonne/rewrite-it-in-rust/releases/latest) y poné `cargo-riir` en tu `PATH`.
En Linux, npm y la action de GitHub instalan la versión estática (`-musl`), que funciona en cualquier
distribución, también en Alpine; cargo-binstall la usa donde la `-gnu` no funciona. Los archivos `-gnu` escanean un poco más rápido y requieren glibc
2.34 o superior (Ubuntu 22.04+, Debian 12+). Hasta la v0.5.3 solo existen esos.

**Como servidor MCP** (para agentes que prefieren herramientas a comandos de shell)

```bash
claude mcp add --scope user riir -- cargo-riir mcp   # `cargo riir setup` muestra la línea para Codex, Cursor, Gemini CLI y OpenCode
```

El agente recibe `scan`, `plan`, `crates`, `status` y `audit` como herramientas: JSON para `scan`,
`crates`, `status` y `audit`, y Markdown para `plan`. Sin `--allow-diff`, el servidor solo lee
archivos y no abre ningún socket. `diff` siempre ejecuta `./riir.toml`, así que queda apagado salvo
que arranques el servidor con `cargo-riir mcp --allow-diff`; aun así el agente no puede pasar
comandos, inputs ni otro contrato, solo flags de comparación.

## Recorrido de 60 segundos

```console
$ cargo riir scan ./mi-proyecto        # lenguajes, dependencias, veredicto, primeros objetivos
$ cargo riir plan -o RIIR_PLAN.md      # olas, fronteras, crates, checklist
$ cargo riir crates requests express github.com/spf13/cobra libcurl
$ cargo riir diff --old 'python3 viejo.py {}' --new './target/release/nuevo {}' --inputs tests/parity/
$ cargo riir audit --fail-under 75     # puntaje de "pureza de cangrejo"
```

Los veredictos van de `🦀🦀🦀 BLAZINGLY JUSTIFIED` a `🛑 PLEASE DON'T (yet)`. Un servicio en Go prolijo y
con tests **no** recibe luz verde solo por no estar en Rust.

En [`examples/wordfreq`](examples/wordfreq) hay un script de Python y dos ports a Rust. El correcto
coincide en las 45 entradas. El ingenuo asumió ASCII, pasó la prueba manual en inglés y falló con la
primera palabra con tilde:

```console
  ✓ 10 match   ✗ 35 differ, in 2 ways

  ✗ tests/parity/sigma-marks.txt
     24 cases like this · d79e2069 · stdout: a number
     stdout differs at line 1
       old:       1 a
       new:       2 a

  ✗ tests/parity/gen-19-ja.txt
     11 cases like this · 5fb9c59a · stdout: a symbol became text
     stdout differs at line 1
       old:      16 錆
       new: total: 0 words, 0 unique

  Blazingly fast and blazingly wrong. Fix the diffs before you post the benchmark.
```

Para eso existe este repo.

Hay dos ejemplos más: [`examples/c-to-rust-jsmn`](examples/c-to-rust-jsmn), el tokenizador de JSON jsmn
(C) portado detrás de su propio header, y [`examples/js-to-rust-semver`](examples/js-to-rust-semver), el
`semver` de npm contra el crate del mismo nombre, que falla en una de cada diez preguntas de sí o no, y
un port a mano que no falla en ninguna.

El chequeo se escribe una vez, junto al código, en `riir.toml`: comandos, corpus, casos con
argumentos, stdin o variables de entorno, regex para enmascarar horas y rutas temporales, tolerancia
para decimales, y las diferencias que se aceptan a propósito, cada una con su motivo. Así CI, el PR y
cada máquina corren lo mismo con `cargo riir diff`. `--markdown` arma el resumen para el PR,
`--record` guarda cada corrida y `cargo riir status` muestra la paridad en el tiempo y el commit
donde se rompió. `--fuzz 200` suma 200 entradas mutadas a partir del corpus (unicode, UTF-8 inválido,
CRLF, números límite, líneas mezcladas…): un port que solo memorizó las salidas del corpus pasa el
corpus y falla acá. De cada tipo de falla guarda en `.riir/findings/` un ejemplo reducido a los pocos
bytes que importan, y la semilla impresa reproduce todo.

En CI, `--junit riir-junit.xml` escribe un reporte que muestra cualquier visor de JUnit, y el action
instala el binario precompilado (con el checksum verificado).
[`examples/github-actions/riir.yml`](examples/github-actions/riir.yml) es un workflow listo: scan,
paridad con entradas generadas, status, audit y los reportes como artefacto.

```yaml
- uses: luckberonne/rewrite-it-in-rust@v0.6.0   # deja cargo-riir en el PATH
- run: cargo riir diff --fuzz 200 --seed 1 --junit riir-junit.xml --markdown >> "$GITHUB_STEP_SUMMARY"
```

¿Las pruebas atrapan bugs? [cargo-mutants](https://mutants.rs) siembra errores chicos en el port y
mira si alguna prueba falla: la de paridad del ejemplo atrapa 15 de 15. Pero ojo: con una sola muestra
en inglés, el port ingenuo *también* saca 7 de 7 y falla en 37 de 47 casos. Los mutantes cambian el
código, no las entradas. Hacen falta las dos cosas.

## Compartí tu veredicto

```console
$ cargo riir scan ./jq --card crab.svg --badge crab-badge.svg
```

<p align="center"><img src="assets/card-example.svg" alt="Tarjeta de jq: 94 de 100, blazingly justified" width="600"></p>

Las dos imágenes se generan en tu máquina, sin servicios externos. `audit` acepta las mismas opciones.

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
| Bun | [#187](https://github.com/ansuz/RIIR/issues/187) | `eb769f9e4` | 2,83M · Rust 75% | 🛑 PLEASE DON'T (yet) (39) |
| Kubernetes | [#168](https://github.com/ansuz/RIIR/issues/168) | `be76cbd3` | 680k · Go 97% | 🛑 PLEASE DON'T (yet) (30) |
| TypeScript | [#150](https://github.com/ansuz/RIIR/issues/150) | `fa381208a` | 282k · Go 83%, TypeScript 16% | 🛑 PLEASE DON'T (yet) (20) |
| mold | [#192](https://github.com/ansuz/RIIR/issues/192) | `9b7bdb2` | 72k · casi todo Rust | ✅ ALREADY RUST |
| pnpm | [#191](https://github.com/ansuz/RIIR/issues/191) | `d9e57c5` | 853k · casi todo Rust | ✅ ALREADY RUST |
| Codex CLI | [#166](https://github.com/ansuz/RIIR/issues/166) | `7012841` | 1,29M · casi todo Rust | ✅ ALREADY RUST |
| librsvg | [#146](https://github.com/ansuz/RIIR/issues/146) | `96cfcc3` | 40k · casi todo Rust | ✅ ALREADY RUST |
| fish | [#94](https://github.com/ansuz/RIIR/issues/94) | `c2fefc1` | 86k · casi todo Rust | ✅ ALREADY RUST |
| el propio ansuz/RIIR | [#165](https://github.com/ansuz/RIIR/issues/165) | `202710a` | un README y un PNG | 🤷 NOTHING TO OXIDIZE |

Bun es Rust en tres cuartas partes y aun así recibió PLEASE DON'T: el escaneo cuenta como código propio una copia de SQLite y un script empaquetado que están en su árbol, y eso lo deja por debajo del 80% que se lee como ALREADY RUST. Sin esos dos archivos, lo sería. El error es del tribunal, no de Bun.

Escaneado el 2026-12-22 con cargo-riir 0.6.0. Los veredictos son una heurística (lenguajes, tests, tamaño, dependencias y
grafo de imports): sirven para abrir la conversación, no son una sentencia. Para reproducir
cualquiera: `git clone --depth 1 https://github.com/git/git && cargo riir scan git`.

## Qué trae

Skills: `rewrite-it-in-rust` (orquestador), `should-i-rewrite-it-in-rust`, `rust-ffi-boundary`,
`rust-parity-testing`, `idiomatic-rust-cleanup`, `rust-crate-equivalents`, `c-to-rust`, `cpp-to-rust`,
`python-to-rust`, `js-ts-to-rust`, `go-to-rust`, `java-kotlin-to-rust`, `other-languages-to-rust`.
El detalle de cada una está en el [README en inglés](README.md#whats-inside).

Comandos: `/riir:scan`, `/riir:plan`, `/riir:port`, `/riir:verify`, `/riir:audit`, `/riir:crates`,
`/riir:should-i`, `/riir:convince-my-boss` y `/riir:evangelize` (la Rust Evangelism Strike Force
revisa tu repo en personaje… y después te dice la verdad).

## Las reglas

1. **Nunca reescribir todo de golpe.** El sistema viejo sigue andando hasta que cada parte esté probada.
2. **Primero las hojas.** Portar módulos de los que no depende nada, así cada paso es chico y reversible.
3. **Primero el comportamiento, después lo idiomático.** Los bugs también se portan (`// PARITY:`) y se
   arreglan en un cambio aparte.
4. **Evidencia, no sensaciones.** Cada PR lleva números de paridad. "Compila" no es un test.
5. **Fronteras angostas.** Un solo dueño por cada asignación de memoria, ningún panic cruza el FFI,
   headers generados.
6. **Saber cuándo parar.** "Solo las partes calientes" y "no lo hagas" son resultados válidos.

## Cuándo no usar esto

- **Querés un traductor.** Acá nada traduce código. Para C, [c2rust](https://github.com/immunant/c2rust)
  escribe un primer borrador mecánico; las skills `c-to-rust` e `idiomatic-rust-cleanup` siguen desde ahí.
- **Necesitás una prueba para toda entrada posible.** `cargo riir diff` compara códigos de salida,
  stdout y (si lo pedís) stderr en las entradas que corre: el corpus, los casos del contrato y las
  generadas. Eso es evidencia, no una demostración. La equivalencia formal y la reproducción de
  tráfico de producción quedan afuera.
- **Lo que importa no sale por la salida.** Las llamadas HTTP, las escrituras a la base de datos
  y las interfaces gráficas no se comparan, ni los archivos escritos fuera de los lugares que nombra tu
  contrato. Hacé que el efecto aparezca en la salida (volcá la tabla, logueá el request) o probalo de
  otra forma.
- **Es lento por el algoritmo o por la E/S.** Perfilá primero. Un port a Rust de un loop cuadrático es
  un loop cuadrático rápido, y un servicio que espera a su base de datos espera lo mismo en Rust.
- **Nadie va a mantener el Rust.** Un port que nadie del equipo puede tocar es un pasivo. La skill
  `should-i-rewrite-it-in-rust` pregunta por las personas antes que por el código.
- **Querés que el puntaje decida por vos.** El crab score es una heurística sobre lenguajes, tests,
  tamaño, dependencias y el grafo de imports. Abre la conversación; no lee tu código.

## Preguntas frecuentes

**¿Es un chiste?** El README sí. Las skills no: se basan en experiencias de migración publicadas y te
dicen cuándo *no* migrar.

**¿Reescribe todo mi proyecto solo?** No, y no deberías querer eso.

**¿`cargo riir` manda mi código a algún lado?** No. Sin red, sin telemetría.

**¿Está afiliado al proyecto Rust o a la Rust Foundation?** No. Es un proyecto comunitario
independiente. "Rust" es una marca de la Rust Foundation. El cangrejo es un dibujo propio.

## Licencia

[MIT](LICENSE)
