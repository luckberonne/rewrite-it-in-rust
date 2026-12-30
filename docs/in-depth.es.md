# cargo riir a fondo

> Traducción anterior de esta sección, movida desde el README. Las cifras pueden estar desactualizadas. La versión al día, en inglés, está en [install.md](install.md), [in-depth.md](in-depth.md) y [tribunal.md](tribunal.md).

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

Qué cuenta como el programa: no las dependencias (`vendor/`, `node_modules/`…), los archivos generados, ni la
documentación, los ejemplos y los benchmarks (`docs/`, `examples/`…, salvo que no haya código en otro lado).
Tampoco una carpeta `deps/` con bibliotecas copiadas: se toma por tal cuando una de sus carpetas trae un archivo
de licencia distinto del del proyecto, lo que no prueba que nadie haya editado ese código. Tampoco una carpeta
`playground/` o `playgrounds/` donde se prueban los paquetes: solo cuando sus propios `package.json` están marcados
`private` y el repositorio tiene fuera de ella un paquete que no lo está, así que uno que se publica, o una
aplicación sin nada publicado al lado, cuenta. Un paquete metido dentro de otro de la carpeta no necesita la marca.
La salida dice qué dejó afuera de `deps/`, documentación, ejemplos y playgrounds, y `--all-dirs` cuenta todo.

En [`examples/wordfreq`](../examples/wordfreq) hay un script de Python y dos ports a Rust. El correcto
coincide en las 47 entradas. El ingenuo asumió ASCII, pasó la prueba manual en inglés y falló con la
primera palabra con tilde:

```console
  ✓ 10 match   ✗ 37 differ, in 4 ways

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

  ran 47 case(s) · largest input 49 KiB

  Blazingly fast and blazingly wrong. Fix the diffs before you post the benchmark.
```

Para eso existe este repo.

Hay dos ejemplos más: [`examples/c-to-rust-jsmn`](../examples/c-to-rust-jsmn), el tokenizador de JSON jsmn
(C) portado detrás de su propio header, y [`examples/js-to-rust-semver`](../examples/js-to-rust-semver), el
`semver` de npm contra el crate del mismo nombre, que falla en una de cada diez preguntas de sí o no, y
un port a mano que no falla en ninguna.

`cargo riir init legacy/wordfreq.py` escribe un primer `riir.toml` para corregir: el comando del original,
`new` en `./target/release/`, las entradas en `tests/parity/` y `[gate] original`, sin el cual el `audit`
del gate no puede mirar. Agrega `target/` y `.riir/` (y `__pycache__/`) a `.gitignore`. Deduce el comando
del archivo en Python, JavaScript, Ruby, Perl, PHP, Lua y shell; para el resto va
`--old './build/tool {}'`. Nunca reemplaza un contrato y no escribe casos.

El chequeo se escribe una vez, junto al código, en `riir.toml`: comandos, corpus, casos con
argumentos, stdin o variables de entorno, regex para enmascarar horas y rutas temporales, tolerancia
para decimales, y las diferencias que se aceptan a propósito, cada una con su motivo. Así CI, el PR y
cada máquina corren lo mismo con `cargo riir diff`. `--markdown` arma el resumen para el PR,
`--record` guarda cada corrida y `cargo riir status` muestra la paridad en el tiempo y el commit
donde se rompió. `--fuzz 200` suma 200 entradas mutadas a partir del corpus (unicode, UTF-8 inválido,
CRLF, números límite, líneas mezcladas…): un port que solo memorizó las salidas del corpus pasa el
corpus y falla acá. De cada tipo de falla guarda en `.riir/findings/` un ejemplo reducido a los pocos
bytes que importan, y la semilla impresa reproduce todo. Si un programa no puede arrancar en ningún caso
(no está, no es ejecutable o falta su intérprete), lo nombra y dice qué revisar, y no guarda ninguna entrada.

En CI, `--junit riir-junit.xml` escribe un reporte que muestra cualquier visor de JUnit, y el action
instala el binario precompilado (con el checksum verificado).
[`examples/github-actions/riir.yml`](../examples/github-actions/riir.yml) es un workflow listo: scan,
paridad con entradas generadas, status, audit y los reportes como artefacto.

```yaml
- uses: luckberonne/rewrite-it-in-rust@v0.12.0   # deja cargo-riir en el PATH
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

<p align="center"><img src="../assets/card-example.svg" alt="Tarjeta de jq: 95 de 100, blazingly justified" width="600"></p>

Las dos imágenes se generan en tu máquina, sin servicios externos. `audit` acepta las mismas opciones.

