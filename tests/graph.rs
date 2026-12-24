//! The import graph on small projects of every shape: what is a leaf, and what is not certain.

use cargo_riir::scan::{ScanReport, Unit, scan};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A project on disk, deleted at the end of the test.
struct Project(PathBuf);

impl Project {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let dir = std::env::temp_dir().join(format!("riir-graph-{name}-{}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        for (rel, content) in files {
            let path = dir.join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
        Self(dir)
    }

    fn scan(&self) -> ScanReport {
        scan(&self.0, &Default::default()).unwrap()
    }

    fn run(&self, command: &str) -> String {
        let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
            .args(["riir", command])
            .arg(&self.0)
            .env("NO_COLOR", "1")
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn unit<'a>(report: &'a ScanReport, id: &str) -> &'a Unit {
    let ids: Vec<&str> = report.units.iter().map(|u| u.id.as_str()).collect();
    report
        .units
        .iter()
        .find(|u| u.id == id)
        .unwrap_or_else(|| panic!("no {id} in {ids:?}"))
}

/// What a unit depends on. Fails when something in it was not resolved.
fn deps<'a>(report: &'a ScanReport, id: &str) -> Vec<&'a str> {
    let unit = unit(report, id);
    assert!(unit.unresolved.is_empty(), "{:?}", unit.unresolved);
    unit.depends_on.iter().map(String::as_str).collect()
}

/// The imports of a unit that were not resolved.
fn unresolved<'a>(report: &'a ScanReport, id: &str) -> Vec<&'a str> {
    let unit = unit(report, id);
    unit.unresolved.iter().map(|i| i.import.as_str()).collect()
}

const X: &str = "export const x = 1\n";

#[test]
fn follows_the_paths_of_tsconfig() {
    let p = Project::new(
        "paths",
        &[
            ("package.json", r#"{"dependencies": {"react": "1"}}"#),
            // Comments, trailing commas, and the paths two files away.
            (
                "tsconfig.json",
                "{\n  // the base\n  \"extends\": \"./config/base\",\n}\n",
            ),
            (
                "config/base.json",
                r#"{"compilerOptions": {"baseUrl": "..", "paths": {"@/*": ["./src/*", "./other/*",], "exact": ["src/exact.ts"]}, /* c */ }}"#,
            ),
            (
                "src/app.ts",
                "import a from '@/lib/a'\nimport b from '@/b'\nimport c from 'exact'\nimport d from 'src/lib/d.js'\nimport React from 'react'\nimport './app.css'\nimport fs from 'node:fs'\nimport path from 'path'\n",
            ),
            ("src/lib/a.ts", X),
            ("other/b/index.tsx", X),
            ("src/exact.ts", X),
            ("src/lib/d.ts", X),
        ],
    );
    let r = p.scan();
    assert_eq!(
        deps(&r, "src/app"),
        ["other/b/index", "src/exact", "src/lib/a", "src/lib/d"]
    );
    assert_eq!(unit(&r, "src/lib/a").used_by, 1);
    assert_eq!(r.unresolved.imports, 0);
}

#[test]
fn follows_the_configurations_a_tsconfig_refers_to() {
    let p = Project::new(
        "references",
        &[
            ("web/package.json", "{}"),
            (
                "web/tsconfig.json",
                r#"{"files": [], "references": [{"path": "./tsconfig.web.json"}, {"path": "../missing"}]}"#,
            ),
            (
                "web/tsconfig.web.json",
                r#"{"extends": ["./a.json", "./tsconfig.web.json"], "compilerOptions": {"paths": {"~ui/*": ["${configDir}/src/ui/*"]}}}"#,
            ),
            ("web/src/main.ts", "import { x } from '~ui/button'\n"),
            ("web/src/ui/button.tsx", X),
        ],
    );
    let r = p.scan();
    assert_eq!(deps(&r, "web/src/main"), ["web/src/ui/button"]);
}

#[test]
fn follows_the_packages_of_a_monorepo() {
    let p = Project::new(
        "monorepo",
        &[
            ("package.json", r#"{"workspaces": ["packages/*"]}"#),
            (
                "packages/app/package.json",
                r##"{"name": "@me/app", "dependencies": {"@me/core": "workspace:*", "ui": "1.0.0", "zod": "3", "gone": "workspace:*"}, "imports": {"#db/*": "./src/db/*.ts", "#zod": "zod"}}"##,
            ),
            // The base is a package of the monorepo too.
            (
                "packages/app/tsconfig.json",
                r#"{"extends": "@me/config/base.json"}"#,
            ),
            ("packages/config/package.json", r#"{"name": "@me/config"}"#),
            (
                "packages/config/base.json",
                r#"{"compilerOptions": {"paths": {"@/*": ["${configDir}/src/*"]}}}"#,
            ),
            (
                "packages/app/src/main.ts",
                "import a from '@me/core'\nimport b from '@me/core/deep/b'\nimport c from 'ui'\nimport d from '#db/users'\nimport z from 'zod'\nimport z2 from '#zod'\nimport e from '@/e'\nimport css from 'ui/style.css'\n",
            ),
            ("packages/app/src/db/users.ts", X),
            ("packages/app/src/e.ts", X),
            ("packages/app/src/lost.ts", "import x from 'gone'\n"),
            (
                "packages/core/package.json",
                r#"{"name": "@me/core", "exports": {".": {"types": "./dist/index.d.ts", "import": "./dist/esm/index.js"}, "./deep/*": "./dist/deep/*.js"}}"#,
            ),
            ("packages/core/src/index.ts", X),
            ("packages/core/src/deep/b.ts", X),
            (
                "packages/ui/package.json",
                r#"{"name": "ui", "main": "lib/main.js"}"#,
            ),
            ("packages/ui/src/main.tsx", X),
            // Test data borrows the names of real packages.
            (
                "packages/ui/tests/fixtures/zod/package.json",
                r#"{"name": "zod"}"#,
            ),
        ],
    );
    let r = p.scan();
    assert_eq!(
        deps(&r, "packages/app/src/main"),
        [
            "packages/app/src/db/users",
            "packages/app/src/e",
            "packages/core/src/deep/b",
            "packages/core/src/index",
            "packages/ui/src/main",
        ]
    );
    assert_eq!(unresolved(&r, "packages/app/src/lost"), ["gone"]);
}

#[test]
fn a_type_only_import_is_neither_an_edge_nor_a_cycle() {
    let p = Project::new(
        "types",
        &[
            (
                "a.ts",
                "import { type B, type C } from './b'\nexport type A = B | C\nexport const a = 1\n",
            ),
            (
                "b.ts",
                "import { a } from './a'\nexport type B = 1\nexport type C = 2\n",
            ),
        ],
    );
    let r = p.scan();
    assert!(r.cycles.is_empty(), "{:?}", r.cycles);
    assert_eq!(deps(&r, "a"), [""; 0]);
    // A port needs the types, so the plan does not call it independent.
    assert_eq!(unit(&r, "a").types_from, ["b"]);
    assert_eq!(
        unit(&r, "a").reasons[0],
        "leaf at run time: only uses types of `b`"
    );
}

#[test]
fn finds_the_usual_aliases_without_a_configuration() {
    let p = Project::new(
        "usual",
        &[
            ("web/package.json", r#"{"dependencies": {"vue": "3"}}"#),
            ("web/vite.config.js", "export default {}\n"),
            (
                "web/src/App.vue",
                "<script setup>\nimport Card from '@/Card.vue'\nimport { x } from '~/store/x'\nimport y from './state.svelte'\n</script>\n<template><p>import z from './z'</p></template>\n",
            ),
            ("web/src/Card.vue", "<template><b/></template>\n"),
            ("web/src/store/x.js", X),
            ("web/src/state.svelte.js", X),
        ],
    );
    let r = p.scan();
    assert_eq!(
        deps(&r, "web/src/App"),
        ["web/src/Card", "web/src/state.svelte", "web/src/store/x"]
    );
}

fn doubts(name: &str) -> Project {
    Project::new(
        name,
        &[
            ("package.json", r#"{"dependencies": {"react": "1"}}"#),
            ("src/sure.ts", X),
            (
                "src/computed.ts",
                "export const load = (page) => import(page)\n",
            ),
            ("src/alias.ts", "import { y } from '@app/y'\n"),
            ("src/missing.ts", "import { y } from './y'\n"),
            ("src/outside.ts", "import { y } from '../../y'\n"),
            (
                "src/schema.ts",
                "// Code generated by x. DO NOT EDIT.\nexport const s = 1\n",
            ),
            ("src/uses_schema.ts", "import { s } from './schema'\n"),
            ("src/copied.ts", "import { v } from '../vendor/v'\n"),
            ("vendor/v.ts", X),
            ("src/above.ts", "import { load } from './computed'\n"),
        ],
    )
}

#[test]
fn says_which_leaves_are_not_certain() {
    let p = doubts("doubts-units");
    let r = p.scan();
    for (id, import) in [
        ("src/computed", "import(page)"),
        ("src/alias", "@app/y"),
        ("src/missing", "./y"),
        ("src/outside", "../../y"),
        ("src/uses_schema", "./schema"),
    ] {
        assert_eq!(unresolved(&r, id), [import]);
        let unit = unit(&r, id);
        assert!(!unit.certain);
        assert!(
            unit.reasons[0].starts_with("not certain to be a leaf"),
            "{:?}",
            unit.reasons
        );
    }
    // What is above a doubt is in doubt too, though its own imports are clear.
    assert_eq!(deps(&r, "src/above"), ["src/computed"]);
    assert!(!unit(&r, "src/above").certain);
    assert_eq!(unit(&r, "src/copied").vendored, ["../vendor/v"]);
    assert_eq!(
        unit(&r, "src/copied").reasons[0],
        "leaf, but it uses vendored code: `../vendor/v`"
    );
    assert_eq!(
        (
            r.unresolved.imports,
            r.unresolved.units,
            r.unresolved.leaves
        ),
        (5, 5, 5)
    );
}

#[test]
fn certain_leaves_go_first() {
    let r = doubts("doubts-order").scan();
    let first: Vec<&str> = r.first_targets(20).iter().map(|u| u.id.as_str()).collect();
    assert_eq!(first.len(), 8);
    assert_eq!(first[..2], ["src/copied", "src/sure"]);
    let wave0: Vec<bool> = r
        .units
        .iter()
        .filter(|u| u.wave == 0)
        .map(|u| u.certain)
        .collect();
    assert!(wave0.is_sorted_by(|a, b| a >= b), "{wave0:?}");
}

#[test]
fn scan_and_plan_show_what_was_not_followed() {
    let p = doubts("doubts-text");
    let warning =
        "5 imports in 5 modules are missing from the graph: 5 modules of wave 0 may not be leaves.";
    let text = p.run("scan");
    assert!(text.contains(warning), "{text}");
    let plan = p.run("plan");
    assert!(plan.contains(warning), "{plan}");
    assert!(
        plan.contains("### Imports missing from the graph"),
        "{plan}"
    );
    assert!(
        plan.contains("| `src/computed.ts` | `import(page)` | known only at run time |"),
        "{plan}"
    );
    // Nothing to warn about: no warning.
    let clean = Project::new(
        "clean",
        &[("a.ts", X), ("b.ts", "import { x } from './a'\n")],
    );
    assert!(!clean.run("scan").contains("missing from the graph"));
    assert!(!clean.run("plan").contains("missing from the graph"));
}

#[test]
fn doubts_what_shares_names_without_importing_them() {
    let p = Project::new(
        "globals",
        &[
            ("js/app.js", "App.start()\n"),
            ("js/lib.js", "var App = {}\n"),
            ("bin/run.js", "#!/usr/bin/env node\nconsole.log(1)\n"),
        ],
    );
    let r = p.scan();
    assert_eq!(unresolved(&r, "js/app"), ["(globals)"]);
    assert!(unit(&r, "bin/run").certain);
    let p = Project::new(
        "nuxt",
        &[
            ("package.json", r#"{"devDependencies": {"nuxt": "4"}}"#),
            ("app/pages/index.vue", "<template><Card/></template>\n"),
        ],
    );
    assert_eq!(unresolved(&p.scan(), "app/pages/index"), ["nuxt"]);
}

/// Hostile configuration must not hang, crash or read outside the project.
#[test]
fn survives_broken_configuration() {
    let p = Project::new(
        "broken",
        &[
            (
                "package.json",
                r#"{"name": 1, "exports": {"./*": ["*", null]}, "imports": []}"#,
            ),
            ("a/package.json", "not json"),
            (
                "a/tsconfig.json",
                r#"{"extends": "./tsconfig.json", "compilerOptions": {"paths": {"*": "x", "@/*": [1, "../../../*"]}}}"#,
            ),
            (
                "a/b.ts",
                "import x from '@/x'\nimport y from '..'\nimport z from '.'\nimport w from '/'\nimport v from '@'\nimport u from '#'\nimport t from ''\n",
            ),
        ],
    );
    let r = p.scan();
    assert!(!unit(&r, "a/b").certain);
    assert!(Path::new(&r.root).is_absolute());
}

#[test]
fn python_imports_count_by_when_they_run() {
    let p = Project::new(
        "python-when",
        &[
            ("pkg/__init__.py", ""),
            (
                "pkg/a.py",
                "\"\"\"Docs:\n\nfrom pkg import f\n\"\"\"\ntry:\n    from . import b\nexcept ImportError:\n    b = None\nif TYPE_CHECKING:\n    from .c import C\n",
            ),
            ("pkg/b.py", "X = 1\n"),
            ("pkg/c.py", "class C: pass\n"),
            (
                "pkg/lazy.py",
                "import os\ndef f():\n    import json\n    from .b import X\n",
            ),
            // The module also needs `b` to load: nothing to add.
            (
                "pkg/both.py",
                "from .b import X\ndef f():\n    from .b import X\n",
            ),
            (
                "pkg/plugins.py",
                "import importlib\ndef f(n):\n    return importlib.import_module(n)\n",
            ),
            ("pkg/f.py", "X = 2\n"),
            ("pkg/uses.py", "from pkg import f, test_data\n"),
            ("pkg/test_data.py", "X = 3\n"),
        ],
    );
    let r = p.scan();
    assert_eq!(deps(&r, "pkg/a"), ["pkg/b"]);
    assert_eq!(unit(&r, "pkg/a").types_from, ["pkg/c"]);
    assert_eq!(unresolved(&r, "pkg/lazy"), [".b.X"]);
    assert_eq!(
        unit(&r, "pkg/lazy").reasons[0],
        "loads alone, but its functions import `.b.X`"
    );
    assert_eq!(deps(&r, "pkg/both"), ["pkg/b"]);
    assert_eq!(unresolved(&r, "pkg/plugins"), ["import_module(n)"]);
    assert!(unit(&r, "pkg/f").certain);
    // One name is a module of the plan and the other one is not.
    assert_eq!(unit(&r, "pkg/uses").depends_on, ["pkg/f"]);
    assert_eq!(unresolved(&r, "pkg/uses"), ["pkg.test_data"]);
}

#[test]
fn python_looks_for_modules_where_python_does() {
    let p = Project::new(
        "python-roots",
        &[
            (
                "core/pyproject.toml",
                "[project]\nname = \"core\"\ndependencies = [\"installer\"]\n",
            ),
            ("core/src/app/__init__.py", "def main(): pass\n"),
            (
                "core/src/app/run.py",
                "import json\nimport installer\nimport requests\nfrom app import main, json as j\nfrom acme.cloud import store\nfrom acme.cloud.gone import x\n",
            ),
            // Same names as a library, a declared dependency and the standard library.
            ("core/src/app/installer.py", "X = 1\n"),
            ("core/src/app/requests.py", "X = 1\n"),
            ("core/src/app/json.py", "X = 1\n"),
            // A namespace package: no __init__.py in `acme` nor in `acme/cloud`.
            ("store/src/acme/cloud/store/__init__.py", "X = 1\n"),
            ("scripts/tool.py", "import helper\nimport requests\n"),
            ("scripts/helper.py", "X = 1\n"),
            ("scripts/requests.py", "X = 1\n"),
            ("up.py", "from ... import x\n"),
        ],
    );
    let r = p.scan();
    assert_eq!(
        unit(&r, "core/src/app/run").depends_on,
        [
            "core/src/app/__init__",
            "core/src/app/json",
            "store/src/acme/cloud/store/__init__"
        ]
    );
    assert_eq!(deps(&r, "scripts/tool"), ["scripts/helper"]);
    assert_eq!(unresolved(&r, "up"), ["...x"]);
}

#[test]
fn ruby_follows_requires_across_gems_and_constants() {
    let p = Project::new(
        "ruby",
        &[
            ("support/support.gemspec", ""),
            (
                "support/lib/support.rb",
                "module Support\n  autoload :Text, 'support/text'\nend\n",
            ),
            (
                "support/lib/support/text.rb",
                "module Support\n  module Text\n    def self.x; end\n  end\nend\n",
            ),
            (
                "record/lib/record/base.rb",
                "require 'support/text'\nrequire 'json'\nmodule Record\n  class Base\n    TYPES = {}\n    def save = Errors.new(\"Cache\") # Cache\n  end\nend\n",
            ),
            (
                "record/lib/record/errors.rb",
                "module Record\n  class Errors < StandardError; end\nend\n",
            ),
            (
                "record/lib/record/cache.rb",
                "module Record\n  class Cache\n    x = 1\n  end\nend\n",
            ),
            (
                "record/lib/record/native.rb",
                "require 'record/record_ext'\n",
            ),
            // Rails: no `require` at all, and associations by name.
            (
                "app/models/user.rb",
                "class User < ApplicationRecord\n  has_many :blog_posts\nend\n",
            ),
            (
                "app/models/blog_post.rb",
                "class BlogPost < ApplicationRecord\n  scope :x, -> { 1 }\nend\n",
            ),
            (
                "app/models/application_record.rb",
                "class ApplicationRecord < Record::Base\nend\n",
            ),
            ("config/initializers/user.rb", "class User\n  y\nend\n"),
            (
                "lib/core_ext/string.rb",
                "class String\n  def z; end\nend\n",
            ),
            ("lib/plain.rb", "class Plain\n  def t = String.new\nend\n"),
        ],
    );
    let r = p.scan();
    assert_eq!(
        deps(&r, "support/lib/support"),
        ["support/lib/support/text"]
    );
    assert_eq!(
        deps(&r, "record/lib/record/base"),
        ["record/lib/record/errors", "support/lib/support/text"]
    );
    assert_eq!(
        unresolved(&r, "record/lib/record/native"),
        ["record/record_ext"]
    );
    assert_eq!(
        deps(&r, "app/models/user"),
        ["app/models/application_record", "app/models/blog_post"]
    );
    assert_eq!(
        deps(&r, "app/models/application_record"),
        ["record/lib/record/base"]
    );
    assert_eq!(deps(&r, "lib/plain"), [""; 0]);
    assert!(unit(&r, "lib/plain").reasons[0].starts_with("leaf: names nothing internal"));
}

#[test]
fn kotlin_functions_have_a_file() {
    let p = Project::new(
        "kotlin",
        &[
            (
                "src/main/kotlin/org/acme/app/Headers.kt",
                "package org.acme.app\nimport org.acme.app.internal.commonGet\nimport org.acme.app.proto.HeaderProto\nimport org.other.lib.Thing\nclass Headers { fun get() = commonGet() }\n",
            ),
            // The file is not called like the function, nor is it where the package says.
            (
                "src/main/kotlin/-Common.kt",
                "package org.acme.app.internal\ninternal fun Any.commonGet(): String = \"\"\n",
            ),
            (
                "src/main/kotlin/org/acme/app/Near.kt",
                "package org.acme.app\nclass Near { fun x() = pad(\"a\".trimmed()) }\n",
            ),
            (
                "src/main/kotlin/org/acme/app/Util.kt",
                "package org.acme.app\nfun pad(s: String) = s\nfun String.trimmed() = this\n",
            ),
            (
                "src/main/java/org/acme/app/Old.java",
                "package org.acme.app;\nclass Old { String s = UtilKt.pad(\"\"); org.acme.app.Near n; }\n",
            ),
        ],
    );
    let r = p.scan();
    let dir = "src/main/kotlin/org/acme/app";
    let headers = unit(&r, &format!("{dir}/Headers"));
    assert_eq!(headers.depends_on, ["src/main/kotlin/-Common"]);
    // Our own package, but the build writes the file.
    assert_eq!(
        headers.unresolved[0].import,
        "org.acme.app.proto.HeaderProto"
    );
    assert_eq!(headers.unresolved.len(), 1);
    let util = format!("{dir}/Util");
    assert_eq!(deps(&r, &format!("{dir}/Near")), [util.as_str()]);
    let near = format!("{dir}/Near");
    assert_eq!(
        deps(&r, "src/main/java/org/acme/app/Old"),
        [near.as_str(), util.as_str()]
    );
}

#[test]
fn scala_groups_and_packages_are_read() {
    let p = Project::new(
        "scala",
        &[
            (
                "a/src/main/scala/A.scala",
                "package acme\npackage core\nimport acme.model.{User, Role => R}\nimport acme.Tools._\nobject A extends Base\n",
            ),
            (
                "m/src/main/scala/User.scala",
                "package acme.model\ncase class User(n: Int)\n",
            ),
            (
                "m/src/main/scala/Roles.scala",
                "package acme.model\nsealed trait Role\n",
            ),
            (
                "m/src/main/scala/Tools.scala",
                "package acme\nobject Tools { def t = 1 }\n",
            ),
            (
                "m/src/main/scala/Base.scala",
                "package acme\nabstract class Base\n",
            ),
        ],
    );
    let dir = "m/src/main/scala";
    let want = ["Base", "Roles", "Tools", "User"].map(|n| format!("{dir}/{n}"));
    assert_eq!(deps(&p.scan(), "a/src/main/scala/A"), want);
}

#[test]
fn go_finds_the_packages_of_every_module() {
    let p = Project::new(
        "go",
        &[
            ("go.mod", "module acme.dev/app // the app\n"),
            (
                "main.go",
                "package main\nimport (\n\t\"fmt\" // (std)\n\t\"acme.dev/app/api/v1\"\n\t\"acme.dev/app/log\"\n\t\"github.com/x/log\"\n)\n",
            ),
            ("log/log.go", "package log\n"),
            // A module inside the path of the other one, kept somewhere else.
            ("staging/api/go.mod", "module acme.dev/app/api\n"),
            ("staging/api/v1/types.go", "package v1\n"),
            ("pb/a.pb.go", "package pb\n"),
            ("mixed/m.go", "package mixed\n"),
            (
                "mixed/m.pb.go",
                "// Code generated by x. DO NOT EDIT.\npackage mixed\nimport \"acme.dev/app/log\"\n",
            ),
            (
                "server/s.go",
                "package server\nimport \"acme.dev/app/pb\"\n",
            ),
            (
                "fast/f.go",
                "package fast\n// #include \"f.h\"\nimport \"C\"\n",
            ),
            ("fast/f.c", "int f(void) { return 1; }\n"),
        ],
    );
    let r = p.scan();
    assert_eq!(deps(&r, "./*.go"), ["log/*.go", "staging/api/v1/*.go"]);
    assert_eq!(unresolved(&r, "server/*.go"), ["acme.dev/app/pb"]);
    assert_eq!(deps(&r, "fast/*.go"), ["fast/f"]);
    // Nobody ports the generated half of a package, but the package needs what it imports.
    assert_eq!(deps(&r, "mixed/*.go"), ["log/*.go"]);
    // Before go.mod, the path came from where the project was in $GOPATH.
    let old = Project::new(
        "gopath",
        &[
            (
                "main.go",
                "package main\nimport \"github.com/acme/app/log\"\nimport \"golang.org/x/net\"\n",
            ),
            ("log/log.go", "package log\n"),
        ],
    );
    assert_eq!(deps(&old.scan(), "./*.go"), ["log/*.go"]);
}

#[test]
fn c_headers_that_are_missing_leave_a_doubt() {
    let p = Project::new(
        "c",
        &[
            (
                "src/a.c",
                "#include \"config.h\"\n#include \"limits.h\"\n#include \"zlib.h\"\n#include \"table.inc\"\n#include \"../inc/b.h\"\n",
            ),
            ("src/table.inc", "1, 2,\n"),
            ("inc/b.h", "int b(void);\n"),
            (
                "src/c.c",
                "#include \"release.h\"\n#include <b.h>\n#include <regex.h>\n",
            ),
            ("compat/regex.h", "int r;\n"),
            ("src/d.c", "#include \"settings.h\"\n"),
            ("src/settings.h.in", "#define X @X@\n"),
            ("src/e.c", "#include \"../../../outside.h\"\n"),
        ],
    );
    let r = p.scan();
    assert_eq!(deps(&r, "src/a"), ["inc/b"]);
    assert_eq!(unresolved(&r, "src/c"), ["release.h"]);
    assert_eq!(unit(&r, "src/c").depends_on, ["inc/b"]);
    assert_eq!(deps(&r, "src/d"), [""; 0]);
    assert_eq!(unresolved(&r, "src/e"), ["../../../outside.h"]);
}

/// Every module of a package takes the compiled extension, or a helper, through the `__init__` that
/// imports them all: that is not one cycle of the whole package.
#[test]
fn a_name_taken_through_init_leads_to_where_it_comes_from() {
    let p = Project::new(
        "python-init",
        &[
            (
                "pkg/__init__.py",
                "from . import _ext\nfrom .base import Base as Root\nfrom .a import A\nfrom .b import B\nfrom .rest import *\nVERSION = '1'\n",
            ),
            ("pkg/base.py", "class Base: pass\n"),
            ("pkg/rest.py", "def helper(): pass\n"),
            (
                "pkg/a.py",
                "from . import _ext\nfrom pkg import Root\nclass A(Root): pass\n",
            ),
            ("pkg/b.py", "from pkg import A, helper\nclass B(A): pass\n"),
            ("pkg/c.py", "from . import VERSION\n"),
            ("pkg/d.py", "from . import _speed\n"),
        ],
    );
    let r = p.scan();
    let tangled: Vec<&str> = r
        .units
        .iter()
        .filter(|u| u.tangled)
        .map(|u| u.id.as_str())
        .collect();
    assert!(tangled.is_empty(), "{tangled:?}");
    assert_eq!(unit(&r, "pkg/a").depends_on, ["pkg/base"]);
    assert_eq!(unresolved(&r, "pkg/a"), ["._ext"], "no source file has it");
    assert_eq!(deps(&r, "pkg/b"), ["pkg/a", "pkg/rest"]);
    // This one is written there.
    assert_eq!(deps(&r, "pkg/c"), ["pkg/__init__"]);
    assert_eq!(unresolved(&r, "pkg/d"), ["._speed"]);
}

/// A name can have two sources, one chosen when the package loads, and be bound without an `=`.
#[test]
fn an_init_can_give_a_name_in_more_than_one_way() {
    let p = Project::new(
        "python-init-ways",
        &[
            (
                "pkg/__init__.py",
                "import sys\nif sys.platform == 'win32':\n    from .win import opener\nelse:\n    from .posix import opener\ntry:\n    from .fast import run\nexcept ImportError:\n    def run(): pass\nfrom .importer import load\nwith open('v') as f:\n    pass\nfor LEVEL in (1, 2):\n    pass\n",
            ),
            ("pkg/win.py", "def opener(): pass\n"),
            ("pkg/posix.py", "def opener(): pass\n"),
            ("pkg/fast.py", "def run(): pass\n"),
            ("pkg/importer.py", "def load(): pass\n"),
            ("a.py", "from pkg import opener\n"),
            ("b.py", "from pkg import run\n"),
            ("c.py", "from pkg import load\n"),
            ("d.py", "from pkg import LEVEL\n"),
        ],
    );
    let r = p.scan();
    assert_eq!(deps(&r, "a"), ["pkg/posix", "pkg/win"]);
    assert_eq!(deps(&r, "b"), ["pkg/__init__", "pkg/fast"]);
    assert_eq!(deps(&r, "c"), ["pkg/importer"]);
    assert_eq!(deps(&r, "d"), ["pkg/__init__"]);
}

/// When nobody can tell where a name comes from, it is the `__init__` that is needed.
#[test]
fn an_init_that_cannot_be_read_is_needed_as_a_whole() {
    let p = Project::new(
        "python-init-open",
        &[
            ("pkg/__init__.py", "def __getattr__(name):\n    return 1\n"),
            ("pkg/a.py", "from pkg import thing\n"),
            ("two/__init__.py", "from .x import name\n"),
            ("two/x.py", "from two import name\n"),
        ],
    );
    let r = p.scan();
    assert_eq!(deps(&r, "pkg/a"), ["pkg/__init__"]);
    // They take it from each other: it ends, and nothing is invented.
    assert_eq!(unit(&r, "two/x").files, ["two/x.py"]);
}
