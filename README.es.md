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

**Skills para agentes, un plugin de Claude Code y una CLI para llevar un código a Rust de a un módulo por vez, y comprobar que nada cambió.** También te dice cuándo no hacerlo.

<p align="center">
  <img src="assets/demo.gif" alt="Demo: cargo riir escanea jq, atrapa un port ingenuo rápido pero incorrecto y no encuentra nada que oxidar en ansuz/RIIR" width="100%">
</p>

> **¿Consideraste reescribirlo en Rust?**
> — alguien, en cada hilo de comentarios, desde siempre

Ahora tu agente de código también lo puede decir, pero **este viene con un plan, una batería de
tests de paridad y una estrategia de salida**.

Es un meme por fuera y un manual de migración por dentro.

## Qué hace y qué no

- **Decide.** `cargo riir scan` lee 36 lenguajes, encuentra los módulos hoja por donde empezar y da un veredicto de sí o no. Un servicio en Go prolijo y con tests **no** recibe luz verde solo por no estar en Rust.
- **Planifica.** `cargo riir plan` escribe la migración en olas, con las fronteras, los crates a usar (más de 1.200 nombres de librerías mapeados) y un checklist.
- **Verifica cada paso.** `cargo riir diff` corre el programa viejo y el nuevo con las mismas entradas, más otras generadas, y los compara. `cargo riir init <programa>` escribe el primer contrato.
- **No traduce código.** Eso lo hacen tu agente, [c2rust](https://github.com/immunant/c2rust) o vos. Las 14 skills explican cómo, lenguaje por lenguaje.
- **Verde significa "con lo que se corrió".** Mismo código de salida y stdout con esas entradas es evidencia, no una prueba, y el reporte lista lo que no comparó. Leé [Cuándo no usar esto](#cuándo-no-usar-esto).
- **Sin conexión.** Sin red ni telemetría: lee archivos e imprime texto. `cargo riir http` habla con el servidor que él mismo arranca, en esta máquina.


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

```text
/plugin marketplace add luckberonne/rewrite-it-in-rust      # Claude Code: skills + comandos + agentes
/plugin install riir@riir
```

```bash
npx skills add luckberonne/rewrite-it-in-rust               # cualquier agente que lea SKILL.md (solo las skills)
npm install -g cargo-riir                                   # la CLI: binario precompilado, sin toolchain de Rust
cargo binstall cargo-riir                                   # el mismo binario; o `cargo install --locked --git https://github.com/luckberonne/rewrite-it-in-rust cargo-riir`
cargo riir --help                                           # sin Rust no hay `cargo`: escribí `cargo-riir --help`
```

Las skills funcionan sin la CLI; con ella van más rápido. El plugin trae 14 skills, 11 comandos `/riir:*`, 4 agentes y hooks que solo actúan durante una migración (empezá con `/riir:scan`); `npx skills add` instala solo las skills. Binarios, verificación de checksums y firmas, servidor MCP e instalación a mano: [docs/install.es.md](https://github.com/luckberonne/rewrite-it-in-rust/blob/main/docs/install.es.md) (la versión al día, en inglés, es [docs/install.md](https://github.com/luckberonne/rewrite-it-in-rust/blob/main/docs/install.md)).

## Primer comando

Para ver un veredicto sin instalar nada, pegá un repositorio de GitHub en [la versión web](https://luckberonne.github.io/rewrite-it-in-rust/es/#try): es el mismo análisis, en tu navegador. También abre un ZIP del código, como el de «Download ZIP» de GitHub.

Apuntalo a un código. Este es [jq](https://github.com/jqlang/jq), un proyecto en C (acortado con `…`):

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
Los veredictos van de `🦀🦀🦀 BLAZINGLY JUSTIFIED` a `🛑 PLEASE DON'T (yet)`. Después:

```console
$ cargo riir plan jq -o RIIR_PLAN.md       # olas, fronteras, mapa de crates, checklist
$ cargo riir crates requests express libcurl
$ cargo riir scan jq --card crab.svg       # una tarjeta para compartir, dibujada en tu máquina
```

<p align="center"><img src="assets/card-example.svg" alt="Tarjeta de jq: 95 de 100, blazingly justified" width="600"></p>

## Probá el port

En [`examples/wordfreq`](examples/wordfreq) hay un script de Python y dos ports a Rust (primero `cargo build --release` ahí). `cargo riir diff` lee el contrato de `riir.toml` y corre los dos programas con cada entrada. El port correcto y después uno ingenuo (acortado):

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
El port ingenuo asumió ASCII. Pasó una prueba manual rápida en inglés y falló con la primera palabra con tilde. Con tu programa: `cargo riir init <archivo>`, sumá entradas, `cargo riir diff --self-check`, commit, `cargo riir unit pin <unidad>`, portalo, `cargo riir gate --unit <unidad>`. `cargo riir audit` califica el `unsafe`, `unwrap` y `clone` del port (de `🦀 CERTIFIED CRAB` a `☢️ C WITH EXTRA STEPS`; este repo saca 95/100 y cero `unsafe`).

Todo lo demás (`plan --history`, `--profile`, el contrato `riir.toml`, fuzzing, `options`, `status`, `guard`, originales grabados, CI y la action de GitHub) está en [docs/in-depth.md](https://github.com/luckberonne/rewrite-it-in-rust/blob/main/docs/in-depth.md); la explicación en español que había hasta ahora, en [docs/in-depth.es.md](https://github.com/luckberonne/rewrite-it-in-rust/blob/main/docs/in-depth.es.md). Más ejemplos: [C](examples/c-to-rust-jsmn), [JavaScript](examples/js-to-rust-semver) y un [workflow de CI listo](examples/github-actions/riir.yml).

## Programas portados con esto

Cuatro programas conocidos, cada uno portado entero y comparado con el original con `cargo riir`, en casos escritos y entradas generadas. El original sigue en cada fork, con su historial y su licencia.

| Programa | Desde | Qué es el port |
|---|---|---|
| [diff-so-fancy](https://github.com/luckberonne/diff-so-fancy-rust) | Perl | el comando |
| [marked](https://github.com/luckberonne/marked-rust) | TypeScript | una biblioteca y el comando |
| [codespell](https://github.com/luckberonne/codespell-rust) | Python | el comando |
| [sqlparse](https://github.com/luckberonne/sqlparse-rust) | Python | una biblioteca y el comando `sqlformat` |

No son oficiales, son experimentales, y cada README dice qué falta o qué cambia. También mostraron dónde fallaba esta herramienta: buena parte de la [0.8.1](CHANGELOG.md) sale de ahí. En dos de los cuatro, un gate en verde había escondido partes lentas con entradas largas, que aparecieron al medir los dos programas aparte.

## ⚖️ El tribunal del RIIR

Desde 2016, [ansuz/RIIR](https://github.com/ansuz/RIIR) junta denuncias de víctimas de la "agenda RIIR". Llevamos a 20 acusados a juicio: un `cargo riir scan` cada uno, sin apelación. coreutils y xz sacan 🦀🦀🦀 (89), Git y Neovim 🦀 HOT PATHS ONLY, Kubernetes 🛑 PLEASE DON'T, y Bun, fish y pnpm ya habían confesado (✅ ALREADY RUST). La tabla: [docs/tribunal.es.md](https://github.com/luckberonne/rewrite-it-in-rust/blob/main/docs/tribunal.es.md) (en inglés, con los hallazgos: [docs/tribunal.md](https://github.com/luckberonne/rewrite-it-in-rust/blob/main/docs/tribunal.md)).

## Qué trae

Skills: `rewrite-it-in-rust` (orquestador), `should-i-rewrite-it-in-rust`, `rust-ffi-boundary`,
`rust-parity-testing`, `idiomatic-rust-cleanup`, `rust-crate-equivalents`, `c-to-rust`, `cpp-to-rust`,
`python-to-rust`, `js-ts-to-rust`, `go-to-rust`, `java-kotlin-to-rust`, `other-languages-to-rust`, `semi-automatic-migration`.
El detalle de cada una está en el [README en inglés](README.md#whats-inside).

Comandos: `/riir:scan`, `/riir:plan`, `/riir:port`, `/riir:migrate`, `/riir:polish`, `/riir:verify`, `/riir:audit`, `/riir:crates`,
`/riir:should-i`, `/riir:convince-my-boss` y `/riir:evangelize` (la Rust Evangelism Strike Force
revisa tu repo en personaje… y después te dice la verdad).

### Migración semiautomática

`/riir:migrate` (o la skill `semi-automatic-migration`, en cualquier agente) migra una unidad por vuelta y pausa; `/riir:migrate 3` hace tres, `wave` la ola del plan. El agente traduce; `cargo riir gate --unit` decide. Se puede retomar en cualquier punto (`cargo riir next --resume`). Siempre te pregunta antes de aceptar una diferencia, aflojar el contrato, elegir un crate sin reemplazo claro, cambiar una interfaz pública, usar `unsafe` fuera del borde, subir cambios o borrar el original; nunca sube ni borra nada. Costo: al menos tres contextos de agente por unidad más un build y fuzz por intento, varias veces lo que cuesta un port de una sola pasada; probá con una unidad.

Un port fiel está escrito para ser igual, no para leerse. `/riir:polish` (o la sección "Polish" de la misma skill) es la vuelta de limpieza después de que una unidad pasó: pasos chicos, cada uno con commit solo si `cargo riir gate` pasa, y sin cambiar el comportamiento.

`cargo riir hooks` imprime (no escribe) la configuración de Claude Code, y con `--for codex`, `gemini-cli` u `opencode` la de esos agentes, que niega editar `riir.toml`, los casos fijados, `riir-known.toml`, `riir.migrate.toml`, `riir.ported.toml` y el original, y `git stash`, `reset --hard`, `clean`, `push` y `--no-verify`; corre `gate --unit` antes de que el agente pare e imprime `next --resume` tras una compactación. El plugin los trae (`hooks/hooks.json`) y actúan mientras una unidad está fijada o en port; si no, donde hay una migración solo niegan los pasos que son de la persona (`unit reopen`, `unit answer`, `unit forget --restart`, `diff --accept`) y las escrituras en `riir.migrate.toml` y `riir.ported.toml`, que solo escribe la herramienta (las reglas `permissions.deny` que imprime también `cargo riir hooks` valen siempre: ponelas solo en el proyecto que migrás). Son una valla, no el juez: `--bare` y cualquier otro agente no los corren, y un script puede escribir un archivo sin que el hook lo vea. `gate` compara con el commit fijado haya corrido el hook o no. El de OpenCode solo niega cambios; Cursor, Copilot y aider no tienen hooks de esta herramienta: usá la skill y el gate. [examples/lints](examples/lints) tiene una configuración de clippy para un port, lista para copiar. Detalle en inglés: [docs/in-depth.md](docs/in-depth.md).

## Las reglas

1. **Nunca reescribir todo de golpe.** El sistema viejo sigue andando hasta que cada parte esté probada.
2. **Primero las hojas.** Portar módulos de los que no depende nada, así cada paso es chico y reversible.
3. **Primero el comportamiento, después lo idiomático.** Los bugs también se portan (`// PARITY:`) y se
   arreglan en un cambio aparte.
4. **Evidencia, no sensaciones.** Cada PR lleva números de paridad. "Compila" no es un test.
5. **Fronteras angostas.** Un solo dueño por cada asignación de memoria, ningún panic cruza el FFI,
   headers generados.
6. **Saber cuándo parar.** "Solo las partes calientes" y "no lo hagas" son resultados válidos.

## Lenguajes

| Desde | Puente habitual | Skill |
|---|---|---|
| C | `staticlib` de Rust detrás del header de C, cbindgen/bindgen, corrosion, c2rust como primer borrador | `c-to-rust` |
| C++ | cxx, corrosion, cxx-qt para Qt | `cpp-to-rust` |
| Python | extensión nativa con PyO3 + maturin | `python-to-rust` |
| JavaScript / TypeScript | addon de napi-rs, wasm-bindgen | `js-ts-to-rust` |
| Go | strangler fig por gRPC/HTTP (tonic, axum), cgo | `go-to-rust` |
| Java / Kotlin | UniFFI, Panama FFM + jextract, JNI | `java-kotlin-to-rust` |
| C#, Ruby, PHP, Elixir, Swift, Dart, Lua, R, Fortran, Zig, shell, COBOL… | csbindgen, magnus, ext-php-rs, rustler, UniFFI, flutter_rust_bridge, mlua, extendr, ABI de C, frontera de procesos | `other-languages-to-rust` |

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

## Cómo contribuir

Los PRs son bienvenidos, sobre todo: mapeos de crates en [`data/crate-map.toml`](data/crate-map.toml) (después regenerá la tabla de la skill, ver [CONTRIBUTING.md](CONTRIBUTING.md)), trampas de comportamiento que te hayas encontrado en una migración real (cuanto más concretas, mejor), y rutas para otros lenguajes y ejemplos reales de antes y después.

## Licencia

[MIT](LICENSE)
