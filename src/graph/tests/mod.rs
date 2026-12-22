use super::paths::file_name;
use super::*;

#[test]
fn extracts_python_imports() {
    let src = "import os, json as j\nfrom .util import slug, Thing as T\nfrom ..core import (a,\n b)\nfrom pkg.mod import *\n";
    let imps = extract_imports(Lang::Python, "a.py", src);
    assert!(imps.contains(&RawImport::Py {
        module: "os".into(),
        names: vec![],
        level: 0
    }));
    assert!(imps.contains(&RawImport::Py {
        module: "json".into(),
        names: vec![],
        level: 0
    }));
    assert!(imps.contains(&RawImport::Py {
        module: "util".into(),
        names: vec!["slug".into(), "Thing".into()],
        level: 1
    }));
    assert!(imps.contains(&RawImport::Py {
        module: "pkg.mod".into(),
        names: vec![],
        level: 0
    }));
}

#[test]
fn extracts_go_imports() {
    let go = "package main\nimport (\n\t\"fmt\"\n\tm \"example.com/app/internal/math\"\n)\nimport \"os\"\n";
    let imps = extract_imports(Lang::Go, "a.go", go);
    assert!(imps.contains(&RawImport::Go("example.com/app/internal/math".into())));
    assert!(imps.contains(&RawImport::Go("os".into())));
}

#[test]
fn builds_waves_and_cycles() {
    let a = vec![RawImport::Include("b.h".into())];
    let b = vec![RawImport::Include("c.h".into())];
    let none: Vec<RawImport> = vec![];
    let x = vec![RawImport::Include("y.h".into())];
    let y = vec![RawImport::Include("x.h".into())];
    let files = vec![
        GraphFile {
            rel: "src/a.c",
            lang: Lang::C,
            code: 10,
            imports: &a,
        },
        GraphFile {
            rel: "src/b.c",
            lang: Lang::C,
            code: 10,
            imports: &b,
        },
        GraphFile {
            rel: "src/b.h",
            lang: Lang::C,
            code: 2,
            imports: &none,
        },
        GraphFile {
            rel: "include/c.h",
            lang: Lang::C,
            code: 2,
            imports: &none,
        },
        GraphFile {
            rel: "src/c.c",
            lang: Lang::C,
            code: 10,
            imports: &none,
        },
        GraphFile {
            rel: "src/x.c",
            lang: Lang::C,
            code: 5,
            imports: &x,
        },
        GraphFile {
            rel: "src/y.c",
            lang: Lang::C,
            code: 5,
            imports: &y,
        },
        GraphFile {
            rel: "src/x.h",
            lang: Lang::C,
            code: 1,
            imports: &none,
        },
        GraphFile {
            rel: "src/y.h",
            lang: Lang::C,
            code: 1,
            imports: &none,
        },
    ];
    let g = build(&files, &Project::default());
    let wave = |id: &str| g.units.iter().find(|u| u.id == id).unwrap().wave;
    // include/c.h pairs with src/c.c (unique stem), so c is the leaf.
    assert_eq!(wave("src/c"), 0);
    assert_eq!(wave("src/b"), 1);
    assert_eq!(wave("src/a"), 2);
    assert_eq!(g.cycles.len(), 1);
    assert!(g.units.iter().find(|u| u.id == "src/x").unwrap().tangled);
    assert_eq!(g.units.iter().find(|u| u.id == "src/c").unwrap().used_by, 1);
}

#[test]
fn resolves_python_relative_and_absolute() {
    let main = vec![
        RawImport::Py {
            module: "pkg.util".into(),
            names: vec![],
            level: 0,
        },
        RawImport::Py {
            module: "".into(),
            names: vec!["core".into()],
            level: 1,
        },
    ];
    let none: Vec<RawImport> = vec![];
    let files = vec![
        GraphFile {
            rel: "pkg/main.py",
            lang: Lang::Python,
            code: 10,
            imports: &main,
        },
        GraphFile {
            rel: "pkg/util.py",
            lang: Lang::Python,
            code: 10,
            imports: &none,
        },
        GraphFile {
            rel: "pkg/core.py",
            lang: Lang::Python,
            code: 10,
            imports: &none,
        },
        GraphFile {
            rel: "pkg/__init__.py",
            lang: Lang::Python,
            code: 0,
            imports: &none,
        },
    ];
    let g = build(&files, &Project::default());
    let main = g.units.iter().find(|u| u.id == "pkg/main").unwrap();
    assert_eq!(main.deps.len(), 2);
    assert_eq!(main.wave, 1);
}

#[test]
fn links_jvm_names_that_are_never_imported() {
    let sources = [
        (
            "src/main/java/p/A.java",
            "package p;\nimport x.Skip;\npublic class A { B b; Skip s; o.C c; // D\n  String t = \"D\"; }",
        ),
        (
            "src/main/java/p/B.java",
            "package p;\nimport p.util.*;\nclass B { Helper h; }",
        ),
        ("src/main/java/p/C.java", "package p;\nclass C {}"),
        ("src/main/java/p/D.java", "package p;\nclass D {}"),
        ("src/main/java/p/Skip.java", "package p;\nclass Skip {}"),
        (
            "src/main/java/p/util/Helper.java",
            "package p.util;\npublic class Helper {}",
        ),
        (
            "src/test/java/p/ATest.java",
            "package p;\nclass ATest { A a; }",
        ),
    ];
    let imports: Vec<_> = sources
        .iter()
        .map(|(rel, s)| extract_imports(Lang::Java, rel, s))
        .collect();
    let files: Vec<GraphFile> = sources
        .iter()
        .zip(&imports)
        .map(|((rel, _), imports)| GraphFile {
            rel,
            lang: Lang::Java,
            code: 1,
            imports,
        })
        .collect();
    let g = build(&files, &Project::default());
    let deps = |name: &str| -> Vec<&str> {
        let u = g.units.iter().find(|u| u.id.ends_with(name)).unwrap();
        u.deps.iter().map(|&d| file_name(&g.units[d].id)).collect()
    };
    assert_eq!(deps("p/A"), ["B"]);
    assert_eq!(deps("p/B"), ["Helper"]);
    assert_eq!(deps("p/ATest"), ["A"]);
}
