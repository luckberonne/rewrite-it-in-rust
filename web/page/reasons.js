// The reasons of the verdict (src/verdict.rs) in the other languages of the site. The scan writes them
// in English; one without a translation is shown as it is. web/test.mjs fails if one is missing here.
const PLAIN = [
  [/^(.+) is still another language \(bindings, scripts, UI\): port it only if it earns its place$/, "El $1 todavía está en otro lenguaje (bindings, scripts, interfaz): portalo solo si vale la pena", "$1 仍是其他语言（绑定、脚本、界面）：只在值得时才迁移"],
  [/^(.+) of the code is already Rust$/, "El $1 del código ya es Rust", "$1 的代码已经是 Rust"],
  [/^(.+) of the code is (.+): memory-safety bugs are the textbook reason to rewrite it in Rust$/, "El $1 del código es $2: los errores de memoria son el motivo clásico para pasarse a Rust", "$1 的代码是 $2：内存安全漏洞是用 Rust 重写的典型理由"],
  [/^(.+) is already Rust: the migration has started$/, "El $1 ya es Rust: la migración empezó", "$1 已经是 Rust：迁移已经开始"],
  [/^Mostly (.+): already memory-safe and fast\. Rust pays off in hot paths, latency-critical services and shared libraries, not as a blanket rewrite$/, "Mayormente $1: ya es rápido y seguro con la memoria. Rust rinde en las partes críticas, en servicios sensibles a la latencia y en bibliotecas compartidas, no para reescribir todo", "主要是 $1：已经内存安全且快速。Rust 适合热点路径、对延迟敏感的服务和共享库，而不是全部重写"],
  [/^Mostly (.+): Rust extensions \((.+)\) give big wins on CPU-bound hot paths$/, "Mayormente $1: las extensiones en Rust ($2) ayudan mucho en las partes que más usan el procesador", "主要是 $1：Rust 扩展（$2）在 CPU 密集的热点路径上收益很大"],
  [/^A full rewrite trades (.+)'s iteration speed for performance you may not need: profile first$/, "Reescribir todo cambia la agilidad de $1 por un rendimiento que quizá no necesites: medí primero", "完全重写会牺牲 $1 的迭代速度，换来你可能不需要的性能：先做性能分析"],
  [/^Shell scripts → a typed CLI with real error handling is a classic, low-risk RIIR$/, "Pasar scripts de shell a un programa con tipos y buen manejo de errores es un clásico de bajo riesgo", "把 Shell 脚本改成有类型、能妥善处理错误的命令行程序，是经典的低风险重写"],
  [/^COBOL detected\. The Strike Force salutes your courage: go batch job by batch job and diff every output record$/, "Hay COBOL. El Strike Force saluda tu valentía: andá de a un proceso por vez y compará cada registro de salida", "检测到 COBOL。突击队向你的勇气致敬：逐个批处理作业迁移，并比较每条输出记录"],
  [/^Fortran kernels: bind\(C\) makes an incremental port straightforward \(use tolerance-based parity for floats\)$/, "Núcleos en Fortran: con bind(C) se puede portar de a poco (compará los decimales con tolerancia)", "Fortran 内核：bind(C) 便于增量迁移（浮点数比较请使用容差）"],
  [/^Tests are (.+) of all lines: you already have a parity oracle$/, "Los tests son el $1 de las líneas: ya tenés con qué comparar el port", "测试占全部代码行的 $1：你已经有了对照基准"],
  [/^Some tests \(under 1%\): grow them into characterization tests before porting$/, "Hay pocos tests (menos del 1%): sumá tests del comportamiento actual antes de portar", "测试很少（不到 1%）：迁移前先补充描述现有行为的测试"],
  [/^Some tests \((.+)\): grow them into characterization tests before porting$/, "Hay algunos tests ($1): sumá tests del comportamiento actual antes de portar", "有一些测试（$1）：迁移前先补充描述现有行为的测试"],
  [/^No tests found: write characterization tests BEFORE porting a single line$/, "No hay tests: escribí tests del comportamiento actual ANTES de portar una sola línea", "没有找到测试：在迁移任何一行之前，先写描述现有行为的测试"],
  [/^Small \((.+) lines\): a focused rewrite is realistic$/, "Es chico ($1 líneas): reescribirlo es realista", "规模小（$1 行）：集中重写是现实的"],
  [/^Medium \((.+) lines\): a few incremental iterations$/, "Es mediano ($1 líneas): alcanza con unas pocas etapas", "规模中等（$1 行）：几轮增量迭代即可"],
  [/^Large \((.+) lines\): incremental only, no big-bang rewrite$/, "Es grande ($1 líneas): solo por etapas, nunca todo de golpe", "规模大（$1 行）：只能增量进行，不要一次性重写"],
  [/^Huge \((.+) lines\): strangler pattern over a long time; port the riskiest component and re-evaluate$/, "Es enorme ($1 líneas): reemplazalo de a poco durante mucho tiempo; portá lo más riesgoso y volvé a evaluar", "规模巨大（$1 行）：长期逐步替换；先迁移风险最高的组件，再重新评估"],
  [/^Only (.+)\/(.+) runtime dependencies have known Rust equivalents: budget for wrappers or rewrites \(.+\)$/, "Solo $1 de $2 dependencias tienen un equivalente conocido en Rust: contá con adaptar o reescribir el resto", "$2 个运行时依赖中只有 $1 个有已知的 Rust 对应库：其余的需要封装或重写"],
  [/^(.+)\/(.+) runtime dependencies have known Rust equivalents$/, "$1 de $2 dependencias tienen un equivalente conocido en Rust", "$2 个运行时依赖中有 $1 个有已知的 Rust 对应库"],
  [/^GUI\/frontend code detected \((.+)\): port the core, keep the UI \(or redo it last\)$/, "Tiene interfaz gráfica ($1): portá el núcleo y dejá la interfaz (o hacela al final)", "检测到图形界面/前端代码（$1）：迁移核心，保留界面（或最后再重做）"],
  [/^(.+) of modules sit in dependency cycles: carve seams before porting$/, "El $1 de los módulos depende uno del otro en círculo: separalos antes de portar", "$1 的模块处于循环依赖中：迁移前先拆分"],
];

const COLUMN = { es: 1, "zh-CN": 2 };

/** The reason in that language, and the language that it ended up in. */
export function reason(text, lang) {
  const column = COLUMN[lang];
  const found = column && PLAIN.find(([pattern]) => pattern.test(text));
  if (!found) return { text, lang: "en" };
  // Numbers as that language writes them.
  const local =
    lang === "es" ? (s) => s.replace(/(\d),(?=\d{3})/g, "$1\u0000").replace(/(\d)\.(?=\d)/g, "$1,").replaceAll("\u0000", ".") : (s) => s;
  const parts = found[0].exec(text);
  return { text: found[column].replace(/\$(\d)/g, (_, n) => local(parts[n])), lang };
}
