# Rust crate equivalents

<!-- Generated from data/crate-map.toml by `cargo riir crates --all --format markdown`. Do not edit by hand. -->

What to reach for in Rust when the original code uses a given library or idea. Crates are listed best-default first. Always check the current version and maintenance status on [crates.io](https://crates.io) or [lib.rs](https://lib.rs) before adding one, and prefer `cargo add <crate>` so you get the latest release.

Contents: [Python (PyPI)](#python-pypi) · [JavaScript / TypeScript (npm)](#javascript--typescript-npm) · [Go](#go) · [Java / Kotlin (Maven, Gradle)](#java--kotlin-maven-gradle) · [C# / .NET (NuGet)](#c--net-nuget) · [Ruby (gems)](#ruby-gems) · [PHP (Composer)](#php-composer) · [C / C++ libraries](#c--c-libraries) · [Concepts (any language)](#concepts-any-language)

## Python (PyPI)

| Original | Rust | Notes |
|---|---|---|
| requests, httpx, urllib3, aiohttp | `reqwest`, `ureq` | reqwest for async/full-featured clients, ureq for simple blocking calls |
| flask, fastapi, starlette, django, sanic, bottle, tornado, litestar | `axum`, `actix-web` | axum (tokio + tower) is the common default; Django's admin/ORM have no 1:1 equivalent |
| uvicorn, gunicorn, hypercorn | `tokio`, `hyper` | not needed: a Rust web server is its own production binary |
| sqlalchemy, psycopg2, psycopg2-binary, psycopg, asyncpg, peewee, tortoise-orm, sqlmodel | `sqlx`, `diesel`, `sea-orm`, `tokio-postgres` | sqlx = compile-time checked SQL; diesel/sea-orm = ORM style |
| pymysql, mysqlclient, mysql-connector-python | `sqlx`, `mysql_async` |  |
| sqlite3 | `rusqlite`, `sqlx` | rusqlite is the closest to Python's sqlite3 module |
| redis, aioredis | `redis`, `fred` |  |
| pymongo, motor | `mongodb` | official MongoDB driver |
| numpy | `ndarray`, `nalgebra`, `faer` | ndarray for n-dim arrays; nalgebra/faer for linear algebra; numpy crate to share arrays with PyO3 |
| pandas, polars, pyarrow, dask | `polars`, `arrow`, `datafusion` | polars is written in Rust; datafusion for SQL over Arrow |
| scipy | `statrs`, `nalgebra`, `faer`, `rustfft` | no single equivalent: pick per submodule (stats, linalg, fft) |
| scikit-learn, sklearn | `linfa`, `smartcore` | coverage is narrower than scikit-learn; keep training in Python if you depend on many estimators |
| torch, pytorch, tensorflow, keras, jax | `burn`, `candle-core`, `tch` | candle/burn for inference and training in Rust; tch binds libtorch; often keep training in Python |
| onnxruntime, onnx | `ort`, `tract-onnx` | ort wraps ONNX Runtime; tract is pure Rust |
| transformers, tokenizers | `tokenizers`, `candle-transformers` | Hugging Face tokenizers is a Rust crate already |
| pillow, pil | `image`, `fast_image_resize` |  |
| opencv-python, cv2, opencv-contrib-python | `opencv`, `image`, `imageproc` | opencv crate binds the C++ library; imageproc is pure Rust but smaller |
| matplotlib, seaborn, plotly | `plotters` |  |
| click, typer, argparse, docopt, fire | `clap` | clap derive is the de-facto standard |
| pydantic, marshmallow, attrs, dataclasses, cattrs | `serde`, `validator`, `garde` | structs + #[derive(Deserialize)] + a validation crate |
| json, orjson, ujson, simplejson, rapidjson | `serde_json`, `simd-json`, `sonic-rs` |  |
| pyyaml, yaml, ruamel-yaml | `serde_norway`, `serde_yaml_ng` | serde_yaml is archived; check lib.rs for the currently maintained fork |
| toml, tomli, tomllib, tomlkit | `toml`, `toml_edit` | toml_edit preserves formatting like tomlkit |
| msgpack | `rmp-serde` |  |
| csv | `csv` |  |
| logging, loguru, structlog | `tracing`, `tracing-subscriber`, `log` | tracing for structured logs and spans |
| asyncio, trio, anyio, uvloop, gevent | `tokio` | tokio is the default async runtime |
| multiprocessing, concurrent, concurrent-futures, threading, joblib | `rayon`, `crossbeam`, `tokio` | rayon for data parallelism (no GIL!); std::thread for plain threads |
| re, regex | `regex`, `fancy-regex` | regex has no backreferences/lookaround (linear time); fancy-regex adds them |
| datetime, arrow, pendulum, python-dateutil, dateutil, pytz, zoneinfo | `jiff`, `time` | jiff has first-class time zones; time where a library asks for it (sqlx, diesel); chrono is unmaintained |
| subprocess, sh, plumbum | `std::process`, `duct` |  |
| pathlib, os-path, shutil, glob | `std::path`, `std::fs`, `walkdir`, `glob` |  |
| pytest, unittest, nose, nose2 | `built-in #[test]`, `rstest`, `insta` | rstest = fixtures/parametrize, insta = snapshot tests |
| hypothesis | `proptest`, `quickcheck` |  |
| mock, pytest-mock, unittest-mock | `mockall` | prefer trait-based seams over mocking |
| celery, rq, dramatiq, huey | `apalis`, `lapin` | apalis for background jobs; lapin for raw RabbitMQ |
| boto3, botocore, aiobotocore | `aws-sdk-s3`, `aws-config` | official AWS SDK for Rust, one crate per service |
| jinja2, mako, chameleon | `minijinja`, `askama`, `tera` | minijinja is by the author of Jinja2; askama checks templates at compile time |
| beautifulsoup4, bs4, lxml, html5lib | `scraper`, `quick-xml`, `roxmltree` |  |
| cryptography, pycryptodome, pycryptodomex, pynacl, pyopenssl | `rustls`, `ring`, `aes-gcm`, `chacha20poly1305`, `ed25519-dalek` | RustCrypto crates per primitive; rustls for TLS |
| hashlib, xxhash, blake3 | `sha2`, `md-5`, `blake3`, `xxhash-rust` |  |
| bcrypt, argon2-cffi, passlib | `bcrypt`, `argon2`, `password-hash` | use bcrypt to verify existing bcrypt hashes; argon2 only as a deliberate migration |
| pyjwt, jwt, python-jose | `jsonwebtoken` |  |
| uuid | `uuid` |  |
| rich, colorama, termcolor, blessed | `owo-colors`, `anstream`, `console` |  |
| tqdm, alive-progress | `indicatif` |  |
| textual, curses, urwid, prompt-toolkit | `ratatui`, `crossterm`, `reedline` |  |
| questionary, inquirer, pyinquirer | `inquire`, `dialoguer` |  |
| python-dotenv, dotenv | `dotenvy` |  |
| grpcio, grpcio-tools | `tonic` |  |
| protobuf | `prost` |  |
| websockets, websocket-client | `tokio-tungstenite` |  |
| paramiko, asyncssh, fabric | `russh`, `ssh2` | russh is pure Rust; ssh2 binds libssh2 |
| zipfile, zlib, gzip, tarfile, lzma, zstandard, lz4, brotli | `zip`, `flate2`, `tar`, `xz2`, `zstd`, `lz4_flex`, `brotli` |  |
| tkinter, pyqt5, pyqt6, pyside2, pyside6, wxpython, kivy, dearpygui, pysimplegui | `egui`, `iced`, `slint`, `tauri` | GUI ports are expensive; consider keeping the UI and moving the core to Rust |
| pygame, arcade, pyglet | `bevy`, `macroquad` |  |
| networkx, igraph | `petgraph` |  |
| sympy | — | no mature equivalent: keep symbolic math in Python |
| watchdog | `notify` |  |
| schedule, apscheduler | `tokio-cron-scheduler` |  |
| smtplib, yagmail, email | `lettre`, `mail-parser` |  |
| markdown, mistune, markdown-it-py, commonmark | `pulldown-cmark`, `comrak` |  |
| pyinstaller, nuitka, cx-freeze, py2exe | `cargo build --release` | not needed: Rust produces a single native binary |
| cachetools, functools-lru-cache, diskcache | `moka`, `lru`, `cached` |  |
| decimal, fractions | `rust_decimal`, `num-rational`, `num-bigint` |  |
| prometheus-client, opentelemetry-api, opentelemetry-sdk | `prometheus`, `metrics`, `opentelemetry` |  |
| kafka-python, confluent-kafka, aiokafka | `rdkafka` |  |
| pika, aio-pika | `lapin` |  |
| elasticsearch, opensearch-py | `elasticsearch`, `opensearch` |  |
| selenium, playwright, pyppeteer | `chromiumoxide`, `fantoccini`, `headless_chrome` | fantoccini speaks WebDriver; chromiumoxide speaks CDP |
| openpyxl, xlrd, xlsxwriter | `calamine`, `rust_xlsxwriter` | calamine reads, rust_xlsxwriter writes |
| pypdf, pypdf2, reportlab, pdfminer-six, pymupdf | `lopdf`, `printpdf`, `pdf-extract` |  |
| cython, cffi, ctypes, pybind11 | `pyo3`, `maturin` | PyO3 + maturin replace C extensions; see the python-to-rust skill |
| werkzeug, wsgiref, asgiref | `axum`, `hyper`, `http`, `tower` | request/response types live in the http crate; middleware in tower |
| itsdangerous | `cookie`, `hmac`, `sha2` | cookie's signed/private jars cover the common case |
| blinker, pydispatcher | `tokio::sync::broadcast`, `crossbeam-channel` | signals become channels or plain callbacks |
| markupsafe, html | `askama`, `html-escape` | template engines escape by default |
| certifi | `webpki-roots`, `rustls-native-certs` |  |
| charset-normalizer, chardet, cchardet | `chardetng`, `encoding_rs` |  |
| idna | `idna`, `url` |  |
| packaging, semver | `semver`, `pep440_rs` |  |
| pyparsing, lark, ply, parsimonious | `winnow`, `nom`, `pest`, `chumsky` |  |
| more-itertools, toolz, itertools, functools, collections | `itertools`, `std::collections` |  |
| tenacity, retrying, backoff | `backon`, `tokio-retry` |  |
| psutil, py-cpuinfo | `sysinfo`, `raw-cpuid` |  |
| tabulate, prettytable, texttable | `comfy-table`, `tabled` |  |
| humanize | `humansize`, `jiff` | humansize for file sizes; jiff prints and parses durations such as 2h 30m |
| filelock, portalocker | `fs4`, `fd-lock` |  |
| platformdirs, appdirs | `directories`, `dirs` |  |
| pexpect | `rexpect` |  |
| docker | `bollard` |  |
| kubernetes | `kube`, `k8s-openapi` |  |
| pygments | `syntect`, `tree-sitter-highlight` |  |
| pydantic-settings, dynaconf, configparser, configobj | `figment`, `config` |  |
| six, typing-extensions, typing, future, importlib-metadata, importlib-resources, setuptools-scm, mypy-extensions, types-requests, types-pyyaml | — | compatibility/typing shims: not needed in Rust |
| pytest-asyncio, pytest-trio, anyio-pytest | `#[tokio::test]` |  |
| pytest-xdist, pytest-randomly, pytest-timeout, pytest-benchmark | `cargo-nextest`, `criterion` |  |
| coverage, pytest-cov | `cargo-llvm-cov` |  |
| black, ruff, flake8, pylint, mypy, pyright, isort, autopep8, yapf, bandit, pre-commit, tox, nox, pip-tools, setuptools, wheel, pip, build, twine, hatchling, flit-core, poetry-core, pdm-backend | — | dev/build tooling: rustfmt, clippy and cargo replace it; nothing to port |
| sphinx, mkdocs, mkdocs-material, furo, sphinx-rtd-theme, myst-parser, sphinx-autodoc-typehints, pallets-sphinx-themes, sphinxcontrib-log-cabinet, sphinx-tabs | — | docs tooling: keep it, or use rustdoc + mdBook |

## JavaScript / TypeScript (npm)

| Original | Rust | Notes |
|---|---|---|
| express, koa, fastify, hapi, @hapi/hapi, @nestjs/core, restify, hono, polka, @koa/router, @koa/cors, koa-body, koa-compose, koa-compress, koa-session, koa-static, koa-helmet, @nestjs/common, @nestjs/platform-express, @nestjs/platform-fastify | `axum`, `actix-web` |  |
| axios, node-fetch, got, superagent, undici, ky, request | `reqwest`, `ureq` |  |
| left-pad, pad-left, pad-start, is-odd, is-even, is-number, isarray, repeat-string, object-assign, array-flatten, array-uniq, string.prototype.trim, is-positive-integer, is-plain-object | `std` | no crate needed: the standard library or the type system already does this |
| lodash, underscore, ramda, lodash-es | `itertools`, `std::iter` | most helpers are iterator adapters already |
| moment, dayjs, date-fns, luxon, moment-timezone | `jiff`, `time` |  |
| zod, yup, joi, class-validator, io-ts, valibot, superstruct | `serde`, `validator`, `garde` | parse, don't validate: types + #[derive(Deserialize)] |
| ajv, jsonschema | `jsonschema` |  |
| typeorm, prisma, @prisma/client, sequelize, knex, drizzle-orm, mikro-orm, kysely, objection | `sqlx`, `diesel`, `sea-orm` |  |
| pg, postgres, pg-promise, pg-cursor, pg-connection-string | `tokio-postgres`, `sqlx` |  |
| mysql, mysql2 | `sqlx`, `mysql_async` |  |
| sqlite3, better-sqlite3 | `rusqlite`, `sqlx` |  |
| mongoose, mongodb | `mongodb` |  |
| redis, ioredis | `redis`, `fred` |  |
| commander, yargs, minimist, oclif, meow, cac, citty, nopt, arg | `clap` |  |
| chalk, kleur, picocolors, colors, ansi-colors, ansis, yoctocolors, colorette | `owo-colors`, `anstream` |  |
| ora, cli-progress, listr2, progress | `indicatif` |  |
| inquirer, prompts, enquirer, @clack/prompts, prompt, read, @inquirer/prompts | `inquire`, `dialoguer`, `cliclack` |  |
| dotenv | `dotenvy` |  |
| winston, pino, bunyan, debug, loglevel | `tracing`, `tracing-subscriber` |  |
| jest, mocha, vitest, ava, jasmine, tap, uvu, chai, should, chai-as-promised | `built-in #[test]`, `rstest`, `insta` | jest snapshots -> insta |
| fast-check | `proptest`, `quickcheck` |  |
| sinon, testdouble | `mockall` |  |
| ws, socket.io, isomorphic-ws | `tokio-tungstenite`, `axum`, `socketioxide` | axum has a ws feature; socketioxide speaks the socket.io protocol |
| uuid, nanoid, cuid, uid, @paralleldrive/cuid2 | `uuid`, `nanoid` |  |
| jsonwebtoken, jose, passport-jwt | `jsonwebtoken` |  |
| bcrypt, bcryptjs, argon2 | `bcrypt`, `argon2` | use bcrypt to verify existing bcrypt hashes; argon2 only as a deliberate migration |
| sharp, jimp | `image`, `fast_image_resize` |  |
| marked, markdown-it, remark, showdown, micromark | `pulldown-cmark`, `comrak`, `markdown` |  |
| handlebars, ejs, pug, nunjucks, mustache, eta, liquidjs, express-handlebars | `minijinja`, `askama`, `tera`, `handlebars` |  |
| cheerio, jsdom, htmlparser2, parse5, linkedom | `scraper`, `html5ever`, `lol_html` | lol_html for streaming HTML rewriting |
| puppeteer, playwright, @playwright/test, selenium-webdriver | `chromiumoxide`, `fantoccini`, `headless_chrome` |  |
| graphql, apollo-server, @apollo/server, graphql-yoga, type-graphql | `async-graphql`, `juniper` |  |
| @grpc/grpc-js, grpc | `tonic` |  |
| protobufjs, google-protobuf, @bufbuild/protobuf | `prost` |  |
| rxjs | `futures`, `tokio-stream` | streams + combinators |
| electron | `tauri` | tauri keeps your web UI and swaps the Node backend for Rust |
| react, react-dom, vue, svelte, @angular/core, solid-js, preact, next, nuxt | `leptos`, `dioxus`, `yew` | honest take: frontends usually stay in TS; move logic to Rust/WASM only where it pays |
| webpack, esbuild, rollup, vite, parcel, babel, @babel/core, terser, eslint, prettier, typescript, tsc | — | build tooling, not runtime code: don't port it (Rust-based options exist: rspack, rolldown, oxc, biome, swc) |
| csv-parse, papaparse, fast-csv, csv-parser, csv-stringify, @json2csv/node | `csv` |  |
| js-yaml, yaml | `serde_norway`, `serde_yaml_ng` | serde_yaml is archived; check lib.rs for the maintained fork |
| xml2js, fast-xml-parser, xmldom, sax, @xmldom/xmldom, xmlbuilder, xmlbuilder2, xml | `quick-xml`, `roxmltree` |  |
| nodemailer | `lettre` |  |
| node-cron, cron, node-schedule, agenda | `tokio-cron-scheduler` |  |
| chokidar, watchpack, @parcel/watcher | `notify` |  |
| glob, fast-glob, globby, minimatch, micromatch, ignore, anymatch | `glob`, `globset`, `ignore` |  |
| semver | `semver`, `nodejs-semver` | semver is Cargo's flavour, not npm's: no \|\|, hyphen ranges or v prefix, and comparators need commas. nodejs-semver is closer, still not identical: diff it against node-semver's fixtures |
| bullmq, bull, bee-queue | `apalis` |  |
| kafkajs, node-rdkafka | `rdkafka` |  |
| amqplib | `lapin` |  |
| aws-sdk, @aws-sdk/* | `aws-sdk-s3`, `aws-config` | one aws-sdk-<service> crate per service |
| stripe | `async-stripe` | community-maintained |
| three, babylonjs, pixi.js | `wgpu`, `bevy`, `three-d` |  |
| immutable, immer | `imbl`, `rpds` | ownership often removes the need for immutable collections |
| lru-cache, node-cache, keyv | `moka`, `lru` |  |
| p-limit, p-queue, async, bluebird, p-map | `tokio`, `futures` | tokio::sync::Semaphore, futures::stream::buffer_unordered |
| big.js, decimal.js, bignumber.js, bn.js | `rust_decimal`, `num-bigint` |  |
| crypto-js, node-forge, tweetnacl, @noble/hashes, @noble/curves | `sha2`, `aes-gcm`, `ed25519-dalek`, `ring` |  |
| @opentelemetry/api, @opentelemetry/sdk-node, prom-client, @opentelemetry/* | `opentelemetry`, `prometheus`, `metrics` |  |
| @napi-rs/cli, neon-cli, node-gyp, node-addon-api, nan | `napi`, `napi-derive` | native addons -> napi-rs; see the js-ts-to-rust skill |
| @types/* | — | type stubs: not needed, Rust types are the source of truth |
| nodemon, ts-node, tsx, husky, lint-staged, concurrently, cross-env, rimraf, npm-run-all, dotenv-cli, ts-jest, @swc/core, tsup, turbo, lerna, nx, changesets, @changesets/cli, typescript-eslint, @typescript-eslint/parser, @typescript-eslint/eslint-plugin, eslint-config-prettier, eslint-plugin-import, @babel/preset-env, @babel/preset-typescript, @babel/preset-react, @rollup/*, @eslint/*, @commitlint/*, @semantic-release/*, semantic-release, release-it, auto-changelog, globals, eslint-plugin-jest, eslint-plugin-prettier, eslint-plugin-react, eslint-plugin-n, eslint-plugin-node, eslint-plugin-unicorn, babel-loader, ts-loader, typedoc, jsdoc, xo, standard, neostandard | — | dev tooling: cargo, cargo-watch/bacon and just replace it; nothing to port |
| supertest, nock, msw, light-my-request | `axum-test`, `wiremock`, `httpmock` |  |
| nyc, c8, istanbul | `cargo-llvm-cov` |  |
| body-parser, cors, helmet, morgan, compression, cookie-parser, express-session, multer, express-rate-limit, serve-favicon, express-basic-auth, express-static-gzip, connect-flash, @fastify/cors, @fastify/helmet, @fastify/compress, @fastify/cookie, @fastify/static, @fastify/session, @fastify/rate-limit | `axum`, `tower-http`, `tower-sessions`, `tower_governor` | Express middleware maps to axum extractors + tower-http layers |
| passport, passport-local, next-auth, @auth/core, openid-client | `axum-login`, `oauth2`, `openidconnect` |  |
| uuidv4, short-uuid | `uuid` |  |
| fs-extra, graceful-fs, mkdirp, del, tmp, tempy | `std::fs`, `tempfile`, `walkdir` |  |
| execa, cross-spawn, shelljs, zx | `std::process`, `duct`, `xshell` |  |
| eventemitter3, events, mitt | `tokio::sync::broadcast`, `crossbeam-channel` |  |
| openai, langchain, @langchain/core, ai | `reqwest`, `serde_json` | LLM SDKs: check lib.rs for current community clients, or call the HTTP API with reqwest |
| accepts, content-disposition, content-type, cookie, cookie-signature, encodeurl, escape-html, etag, finalhandler, fresh, http-errors, mime, mime-types, on-finished, parseurl, proxy-addr, qs, range-parser, router, send, serve-static, statuses, type-is, vary, raw-body, negotiator, path-to-regexp, querystring, mime-db | `http`, `headers`, `tower-http`, `mime_guess`, `serde_urlencoded`, `cookie` | HTTP plumbing micro-packages: typed headers, ServeDir, status codes and routing ship with the axum/tower stack |
| once, inherits, safe-buffer, setprototypeof, merge-descriptors, depd, ee-first, destroy, unpipe, util-deprecate, object-assign, core-js, regenerator-runtime, tslib, @babel/runtime, es6-promise, util | — | JavaScript language shims/polyfills: not needed in Rust (#[deprecated] replaces depd) |
| https-proxy-agent, http-proxy-agent, proxy-from-env, global-agent, socks-proxy-agent | `reqwest` | built in: reqwest reads HTTP_PROXY/HTTPS_PROXY by default; SOCKS needs its `socks` feature |
| follow-redirects | `reqwest` | built in: reqwest follows up to 10 redirects by default (follow-redirects: 21) |
| form-data | `reqwest` | client side: reqwest's `multipart` feature |
| multer-storage-s3, formidable, busboy, @fastify/busboy, @fastify/multipart | `multer`, `axum` | server-side uploads: axum's `multipart` feature is built on the multer crate |
| tough-cookie, fetch-cookie, http-cookie-agent | `cookie_store`, `reqwest` | reqwest's `cookies` feature keeps a jar; cookie_store to save and load it |
| file-type | `infer`, `file-format` | by magic numbers; each knows a different set of formats |
| ms | `jiff` | jiff reads `2d` or `1h 30m` as a duration, but not a bare number, which ms takes as milliseconds |
| open | `open`, `opener` |  |
| archiver, adm-zip, jszip, unzipper, yazl, yauzl | `zip`, `tar` |  |
| tar, tar-stream, tar-fs | `tar` |  |
| fflate, pako | `flate2`, `zip` |  |
| ci-info, is-ci | `is_ci` | is_ci only says whether it runs in CI, not on which service |
| croner, cron-parser | `croner`, `cron` | check the fields and the time zone: cron dialects differ |
| diff, fast-diff, diff-match-patch | `similar` | similar finds differences; it does not apply fuzzy patches |
| strip-ansi | `strip-ansi-escapes`, `anstream` |  |
| string-width, wcwidth, wcwidth.js | `unicode-width` | unicode-width counts escape codes as text: strip them first |
| compare-versions | `semver` | semver rejects versions without three parts, such as 1.2 |
| escape-string-regexp | `regex` | built in: regex::escape |
| fast-json-patch, rfc6902 | `json-patch` |  |
| fast-json-stringify, fast-safe-stringify, json-stringify-safe, json-stable-stringify | `serde_json` | serde_json has no circular references to guard against; its maps sort keys unless `preserve_order` is on |
| fastest-levenshtein, leven, js-levenshtein | `strsim` |  |
| filesize, pretty-bytes, bytes | `bytesize` | the units and rounding of the text differ |
| pretty-ms | `jiff` | jiff's friendly duration format: the text differs |
| chardet, jschardet | `chardetng` | detects the encodings of web pages, fewer than chardet |
| iconv-lite, iconv | `encoding_rs` | only the encodings of the web standard: no UTF-32 or most DOS code pages |
| mqtt | `rumqttc` |  |
| sanitize-html, dompurify, isomorphic-dompurify, xss | `ammonia` | the default allow-list differs: write yours down and test it |
| validator | `validator` | the crate has only a few of the checks of the npm package |
| web-push | `web-push` |  |
| lightningcss, postcss, autoprefixer, clean-css, cssnano, csso | `lightningcss` | covers prefixes and minifying, but runs no PostCSS plugins |
| sass, node-sass, sass-embedded | `grass` | grass follows an older dart-sass: compare the CSS |
| entities, html-entities, he, html-escaper | `html-escape` |  |
| toml, @iarna/toml, smol-toml | `toml` |  |
| ini | `rust-ini` |  |
| bson | `bson` |  |
| @msgpack/msgpack, msgpackr, msgpack-lite | `rmp-serde` |  |
| cbor, cbor-x | `ciborium` |  |
| which, command-exists | `which` |  |
| ssh2, node-ssh | `russh`, `ssh2` | russh is async Rust; ssh2 binds libssh2 |
| ssh2-sftp-client | `russh-sftp`, `ssh2` |  |
| simple-git, isomorphic-git, nodegit | `gix`, `git2` | simple-git runs the git program, hooks included; these libraries don't run hooks |
| chroma-js, color, tinycolor2 | `palette` |  |
| turndown | `htmd` | the Markdown differs in details; no turndown plugins |
| html-to-text | `html2text` |  |
| highlight.js, prismjs, shiki | `syntect` | other grammars and themes: the HTML differs |
| i18next | `fluent-bundle`, `rust-i18n` | another message format: translations need converting |
| pdfkit, pdf-lib | `printpdf`, `lopdf` | no automatic text flow; lopdf to edit existing files |
| pdf-parse, pdfjs-dist | `pdf-extract`, `lopdf` | text extraction only, not rendering |
| qrcode, qrcode-generator, qrcode-terminal | `qrcode` |  |
| zxcvbn, @zxcvbn-ts/core | `zxcvbn` | scores can differ: dictionaries and version differ |
| pbkdf2 | `pbkdf2` |  |
| otpauth, otplib, speakeasy | `totp-rs` |  |
| @simplewebauthn/server, @passwordless-id/webauthn | `webauthn-rs` |  |
| samlify, @node-saml/node-saml, passport-saml | `samael` | young crate: signatures need its `xmlsec` feature and the C library |
| @modelcontextprotocol/sdk, @modelcontextprotocol/server, @modelcontextprotocol/client, @modelcontextprotocol/node | `rmcp` | the official Rust SDK of the Model Context Protocol |
| @babel/parser, acorn, espree, esprima, meriyah, flow-parser, oxc-parser | `oxc_parser`, `swc_ecma_parser` | the syntax tree is not ESTree: code that walks it must be rewritten |
| mdast-util-from-markdown, mdast-util-gfm, mdast-util-math, remark-parse, unified | `markdown` | gives an mdast tree; there are no unified plugins |
| @mozilla/readability | `dom_smoothie` |  |
| @resvg/resvg-js, @resvg/resvg-wasm | `resvg` |  |
| source-map | `sourcemap` |  |
| source-map-support | — | not needed: Rust backtraces already name the source lines |
| reflect-metadata | — | no runtime reflection in Rust: use derive macros |
| class-transformer | `serde` |  |
| ssh-config, shell-quote, string-argv | `shlex`, `shell-words` | only splits and quotes words: no variables or operators |
| spdx-expression-parse, spdx-satisfies | `spdx` |  |
| cacache | `cacache` | the Rust crate by the author of the npm one |
| ssri | `ssri` |  |
| write-file-atomic | `tempfile` | write a NamedTempFile in the same folder and `persist` it |
| proper-lockfile | `fd-lock`, `fs4` | file locks of the OS, not lock directories: no stale locks to clean |
| signal-exit, exit-hook, death | `tokio`, `ctrlc` | Drop does not run on signals or process::exit |
| retry, p-retry, async-retry, exponential-backoff | `backon` |  |
| toad-cache, @isaacs/ttlcache | `moka`, `lru` |  |
| memoizee, moize, memoize, mem, p-memoize | `cached` |  |
| ipaddr.js, is-cidr, ip-cidr | `ipnet` | std::net parses single addresses; ipnet adds ranges |
| psl, tldts | `psl` | the list of suffixes is compiled in: update the crate |
| rss, feed | `rss`, `atom_syndication` |  |
| mailparser | `mail-parser` |  |
| imapflow, imap, node-imap | `async-imap` |  |
| ldapts, ldapjs | `ldap3` | client only: no LDAP server |
| mssql, tedious | `tiberius` |  |
| oracledb | `oracle` | needs the Oracle client libraries, as the npm driver's thick mode does |
| nostr-tools | `nostr` |  |
| yjs | `yrs` | the Rust port of Yjs, with the same update format |
| systeminformation, pidusage, ps-list | `sysinfo` |  |
| cli-table3, cli-table, text-table, fast-text-table | `comfy-table`, `tabled` |  |
| supports-color | `supports-color` |  |
| terminal-link, supports-hyperlinks | `supports-hyperlinks` |  |
| configstore, conf | `confy` | another file location and format: old settings are not read |
| config, convict, nconf, rc, cosmiconfig | `config`, `figment` | neither runs JavaScript config files |
| camelcase, change-case, decamelize, dashify | `heck` | acronyms and digits may split differently |
| @sentry/node | `sentry` |  |
| @google-cloud/storage | `google-cloud-storage`, `object_store` |  |
| @azure/storage-blob | `azure_storage_blob`, `object_store` |  |
| @azure/storage-queue | `azure_storage_queue` |  |
| @azure/identity | `azure_identity` | not every credential type of the JavaScript library |
| @azure/keyvault-secrets | `azure_security_keyvault_secrets` |  |
| @qdrant/js-client-rest | `qdrant-client` | the Rust client speaks gRPC: another port on the server |
| @elastic/elasticsearch | `elasticsearch` | official client, still published as alpha |
| meilisearch | `meilisearch-sdk` |  |
| connect-redis | `tower-sessions-redis-store` | sessions stored by connect-redis are not read |
| connect-pg-simple | `tower-sessions-sqlx-store` | another table layout: existing sessions are not read |
| http-graceful-shutdown | `axum` | built in: serve(..).with_graceful_shutdown(..) |
| get-port, detect-port, portfinder | — | not needed: bind to port 0 and read the address |
| rfdc, clone-deep, lodash.clonedeep, fast-deep-equal, deep-equal, lodash.isequal | — | not needed: derive Clone and PartialEq |
| type-fest, safer-buffer, buffer, readable-stream, string-decoder, get-stdin | `std` | std covers it: types, byte slices, std::io |

## Go

| Original | Rust | Notes |
|---|---|---|
| github.com/gin-gonic/gin, github.com/labstack/echo, github.com/go-chi/chi, github.com/gofiber/fiber, github.com/gorilla/mux, net/http-server | `axum`, `actix-web` |  |
| net/http, github.com/go-resty/resty | `reqwest`, `hyper`, `axum` | client -> reqwest; server -> axum/hyper |
| github.com/spf13/cobra, github.com/urfave/cli, flag, github.com/alecthomas/kong | `clap` |  |
| github.com/spf13/viper, github.com/kelseyhightower/envconfig, github.com/caarlos0/env | `figment`, `config`, `envy` |  |
| github.com/sirupsen/logrus, go.uber.org/zap, github.com/rs/zerolog, log/slog, log | `tracing`, `tracing-subscriber` |  |
| gorm.io/gorm, github.com/jmoiron/sqlx, database/sql, github.com/jackc/pgx, github.com/lib/pq, entgo.io/ent, github.com/sqlc-dev/sqlc | `sqlx`, `diesel`, `sea-orm`, `tokio-postgres` | sqlc users will feel at home with sqlx's checked queries |
| github.com/redis/go-redis, github.com/go-redis/redis, github.com/gomodule/redigo | `redis`, `fred` |  |
| go.mongodb.org/mongo-driver | `mongodb` |  |
| github.com/stretchr/testify, testing | `built-in #[test]`, `pretty_assertions`, `rstest` |  |
| github.com/golang/mock, go.uber.org/mock, github.com/vektra/mockery | `mockall` |  |
| google.golang.org/grpc | `tonic` |  |
| google.golang.org/protobuf, github.com/golang/protobuf | `prost` |  |
| encoding/json, github.com/json-iterator/go, github.com/goccy/go-json, github.com/tidwall/gjson | `serde_json`, `sonic-rs` |  |
| gopkg.in/yaml.v2, gopkg.in/yaml.v3, sigs.k8s.io/yaml | `serde_norway`, `serde_yaml_ng` |  |
| github.com/BurntSushi/toml, github.com/pelletier/go-toml | `toml` |  |
| encoding/csv | `csv` |  |
| context | `tokio-util` | tokio_util::sync::CancellationToken + explicit timeouts |
| sync, golang.org/x/sync, golang.org/x/sync/errgroup | `tokio`, `rayon`, `crossbeam` | errgroup -> tokio::task::JoinSet; sync.WaitGroup -> std::thread::scope |
| github.com/google/uuid, github.com/gofrs/uuid | `uuid` |  |
| github.com/gorilla/websocket, nhooyr.io/websocket, github.com/coder/websocket | `tokio-tungstenite` |  |
| github.com/charmbracelet/bubbletea, github.com/rivo/tview, github.com/charmbracelet/lipgloss | `ratatui`, `crossterm` |  |
| github.com/prometheus/client_golang, go.opentelemetry.io/otel | `prometheus`, `metrics`, `opentelemetry` |  |
| github.com/golang-jwt/jwt, github.com/dgrijalva/jwt-go | `jsonwebtoken` |  |
| golang.org/x/crypto, crypto/tls, crypto/sha256 | `rustls`, `sha2`, `argon2`, `bcrypt`, `chacha20poly1305` |  |
| github.com/aws/aws-sdk-go, github.com/aws/aws-sdk-go-v2 | `aws-sdk-s3`, `aws-config` |  |
| github.com/segmentio/kafka-go, github.com/IBM/sarama, github.com/Shopify/sarama, github.com/confluentinc/confluent-kafka-go | `rdkafka` |  |
| github.com/nats-io/nats.go | `async-nats` |  |
| k8s.io/client-go, sigs.k8s.io/controller-runtime | `kube`, `k8s-openapi` |  |
| github.com/fsnotify/fsnotify | `notify` |  |
| golang.org/x/time/rate | `governor` |  |
| github.com/shopspring/decimal | `rust_decimal` |  |
| regexp | `regex` | both are linear-time RE2-style engines |
| time | `std::time`, `jiff`, `time` |  |
| os/exec | `std::process`, `duct` |  |
| html/template, text/template | `askama`, `minijinja`, `tera` |  |
| github.com/spf13/pflag | `clap` |  |
| github.com/cpuguy83/go-md2man | `clap_mangen` | generates man pages from your clap definition |
| github.com/inconshreveable/mousetrap | — | Windows double-click detection: rarely needed |
| go.yaml.in/yaml | `serde_norway`, `serde_yaml_ng` |  |
| github.com/stretchr/objx, github.com/davecgh/go-spew, github.com/pmezard/go-difflib, github.com/google/go-cmp | `pretty_assertions`, `similar` | test helpers |

## Java / Kotlin (Maven, Gradle)

| Original | Rust | Notes |
|---|---|---|
| spring-boot-starter-web, spring-webmvc, spring-boot-starter-webflux, spring-boot, quarkus-resteasy, micronaut-http-server, jakarta.servlet-api, javax.servlet-api, javalin, ktor-server-core, ktor-server-netty, spark-core | `axum`, `actix-web` | no DI container needed: pass state explicitly (axum State) |
| jackson-databind, jackson-core, gson, moshi, kotlinx-serialization-json | `serde`, `serde_json` |  |
| hibernate-core, spring-boot-starter-data-jpa, jakarta.persistence-api, mybatis, jooq, exposed-core, postgresql, mysql-connector-java, mysql-connector-j | `sqlx`, `diesel`, `sea-orm` |  |
| slf4j-api, logback-classic, log4j-core, log4j-api, kotlin-logging, kotlin-logging-jvm | `tracing`, `tracing-subscriber` |  |
| junit, junit-jupiter, junit-jupiter-api, testng, kotest-runner-junit5, assertj-core, hamcrest | `built-in #[test]`, `rstest`, `pretty_assertions` |  |
| mockito-core, mockk, mockito-kotlin | `mockall` |  |
| guava, commons-lang3, commons-collections4, commons-io | `std`, `itertools` | most of it is in std |
| caffeine | `moka` | moka is modeled after Caffeine |
| okhttp, httpclient, httpclient5, retrofit, ktor-client-core, feign-core | `reqwest` |  |
| netty-all, netty-handler, vertx-core | `tokio`, `hyper`, `tower` |  |
| lombok | `#[derive(...)]` | derive macros cover it |
| picocli, jcommander, commons-cli, clikt | `clap` |  |
| kafka-clients, spring-kafka | `rdkafka` |  |
| grpc-netty, grpc-protobuf, grpc-stub, grpc-kotlin-stub | `tonic` |  |
| protobuf-java, protobuf-kotlin | `prost` |  |
| jjwt, jjwt-api, java-jwt, nimbus-jose-jwt | `jsonwebtoken` |  |
| reactor-core, rxjava, kotlinx-coroutines-core | `tokio`, `futures` |  |
| javafx-controls, javafx, swing, compose-desktop | `egui`, `iced`, `slint` |  |
| jsoup | `scraper` |  |
| poi, poi-ooxml | `calamine`, `rust_xlsxwriter` |  |
| pdfbox, itextpdf, itext7-core | `lopdf`, `printpdf` |  |
| bcprov-jdk18on, bcprov-jdk15on | `rustls`, `ring`, `aes-gcm` |  |
| joda-time, threetenbp, kotlinx-datetime | `jiff`, `time` |  |
| jedis, lettuce-core, redisson | `redis`, `fred` |  |
| elasticsearch-java, elasticsearch-rest-high-level-client | `elasticsearch` |  |
| resilience4j-core, resilience4j-retry, failsafe | `tower`, `backon` | tower middleware: retry, timeout, rate limit |
| spring-boot-starter-actuator, micrometer-core, micrometer-registry-prometheus | `metrics`, `metrics-exporter-prometheus` | health and info endpoints are routes of your own |
| commons-codec | `base64`, `hex`, `sha2` |  |
| commons-collections | `std`, `itertools` |  |
| h2 | `rusqlite` | another SQL dialect: queries need checking |
| jackson-annotations, jackson-datatype-jsr310, jackson-datatype-jdk8, jackson-module-parameter-names, jackson-module-kotlin | `serde` | Option and serde attributes; dates need the serde feature of jiff or time |
| javax.annotation-api, jakarta.annotation-api, jsr305, checker-qual, spotbugs-annotations, jcip-annotations, error_prone_annotations, spring-boot-configuration-processor | — | not needed in Rust |
| jcl-over-slf4j, jul-to-slf4j, log4j-over-slf4j, commons-logging, jboss-logging, log4j, slf4j-simple, log4j-slf4j-impl, spring-boot-starter-logging, spring-boot-starter-log4j2 | `tracing`, `tracing-log` | tracing-log takes the records of the `log` crate |
| spring-boot-starter-thymeleaf, thymeleaf, freemarker | `askama`, `minijinja` | templates must be rewritten |
| spring-boot-starter-validation, hibernate-validator, jakarta.validation-api | `validator`, `garde` |  |
| spring-boot-starter-webmvc | `axum`, `actix-web` |  |
| spring-boot-starter-websocket | `axum`, `tokio-tungstenite` | no STOMP broker |
| spring-boot-starter-cache | `moka` |  |
| spring-boot-starter-security, spring-security-web, shiro-core, shiro-spring, shiro-web | `axum-login`, `casbin` | no equivalent of the whole framework: authentication and rules apart |
| spring-security-crypto | `argon2`, `bcrypt` |  |
| mariadb-java-client | `sqlx`, `mysql_async` |  |
| ojdbc8, ojdbc11 | `oracle` | needs the Oracle client libraries |
| mssql-jdbc | `tiberius` |  |
| sqlite-jdbc | `rusqlite`, `sqlx` |  |
| hikaricp | `deadpool`, `bb8` | sqlx has its own pool |
| antlr4-runtime | `pest`, `lalrpop` | the grammar must be rewritten |
| args4j | `clap` |  |
| guice, dagger | — | not needed: pass dependencies as arguments, behind a trait if they vary |
| snakeyaml | `serde_norway`, `serde_yaml_ng` | YAML 1.1 and 1.2 read values such as `yes` differently |
| fastjson, fastjson2 | `serde_json` |  |
| jansi | `anstream`, `owo-colors` |  |
| jline | `rustyline`, `reedline` |  |
| jna | `libloading` |  |
| re2j | `regex` |  |
| jakarta.mail-api, angus-mail, javax.mail | `lettre`, `async-imap` | lettre sends, async-imap reads |
| logging-interceptor | `reqwest`, `tracing` | log around the calls, or use a tower layer |
| reactor-netty-core, reactor-netty-http, tomcat-embed-core | `hyper`, `tokio` | not needed with axum, which is its own server |
| springdoc-openapi-starter-webmvc-ui | `utoipa`, `utoipa-swagger-ui` |  |
| owasp-java-html-sanitizer | `ammonia` | the policy must be written again |
| oshi-core | `sysinfo` |  |
| client-java | `kube` |  |
| jfreechart | `plotters` | charts to images; no interactive Swing view |
| webauthn4j-core | `webauthn-rs` |  |

## C# / .NET (NuGet)

| Original | Rust | Notes |
|---|---|---|
| newtonsoft.json, system.text.json, microsoft.aspnetcore.mvc.newtonsoftjson | `serde`, `serde_json` |  |
| microsoft.aspnetcore.app, microsoft.aspnetcore.mvc, microsoft.aspnetcore.openapi, swashbuckle.aspnetcore | `axum`, `utoipa` | utoipa generates OpenAPI from Rust types |
| microsoft.entityframeworkcore, microsoft.entityframeworkcore.sqlserver, npgsql.entityframeworkcore.postgresql, dapper, npgsql, microsoft.entityframeworkcore.relational, aspire.npgsql.entityframeworkcore.postgresql, pgvector.entityframeworkcore | `sqlx`, `diesel`, `sea-orm`, `tiberius` | tiberius for SQL Server |
| serilog, nlog, microsoft.extensions.logging, log4net, serilog.enrichers.thread, serilog.expressions, nlog.layouts.clefjsonlayout | `tracing`, `tracing-subscriber` |  |
| xunit, nunit, mstest.testframework, fluentassertions | `built-in #[test]`, `rstest` |  |
| moq, nsubstitute, fakeiteasy | `mockall` |  |
| automapper, mapster, automapper.extensions.microsoft.dependencyinjection | `From/Into impls` | explicit From impls are idiomatic |
| polly | `tower`, `backon` |  |
| commandlineparser, system.commandline, spectre.console.cli | `clap` |  |
| grpc.net.client, grpc.aspnetcore, google.protobuf | `tonic`, `prost` |  |
| avalonia, microsoft.maui.controls, wpf, winforms | `slint`, `egui`, `iced`, `tauri` |  |
| hangfire.core, quartz, quartz.extensions.hosting, quartz.extensions.dependencyinjection | `apalis`, `tokio-cron-scheduler` |  |
| stackexchange.redis | `redis`, `fred` |  |
| fluentvalidation, fluentvalidation.dependencyinjectionextensions | `validator`, `garde` |  |
| mediatr | — | not needed: plain traits and functions |
| mailkit, mimekit | `lettre`, `async-imap`, `mail-parser` | lettre sends, async-imap reads, mail-parser parses |
| microsoft.extensions.dependencyinjection, microsoft.extensions.dependencyinjection.abstractions, autofac, autofac.extensions.dependencyinjection, dryioc.dll | — | not needed: pass dependencies as arguments, behind a trait if they vary |
| microsoft.data.sqlclient, system.data.sqlclient | `tiberius` |  |
| microsoft.data.sqlite, system.data.sqlite, microsoft.entityframeworkcore.sqlite | `rusqlite`, `sqlx` |  |
| mysqlconnector, mysql.data, pomelo.entityframeworkcore.mysql | `sqlx`, `mysql_async` |  |
| fluentmigrator, fluentmigrator.runner, fluentmigrator.runner.core, fluentmigrator.runner.postgres, fluentmigrator.runner.mysql, fluentmigrator.runner.sqlite, dbup-core | `refinery`, `sqlx` | migrations are SQL files: C# ones must be rewritten |
| microsoft.aspnetcore.authentication.jwtbearer, system.identitymodel.tokens.jwt | `jsonwebtoken` | no key discovery from an authority: fetch and refresh the keys yourself |
| microsoft.aspnetcore.cryptography.keyderivation | `pbkdf2`, `argon2` |  |
| microsoft.extensions.caching.stackexchangeredis | `redis`, `fred` |  |
| microsoft.extensions.caching.memory, bitfaster.caching, lazycache.aspnetcore, ziggycreatures.fusioncache | `moka` | in memory only: no second level or backplane |
| microsoft.extensions.configuration, microsoft.extensions.configuration.commandline, microsoft.extensions.configuration.environmentvariables, microsoft.extensions.configuration.usersecrets, microsoft.extensions.configuration.json | `config`, `figment` | no user secrets store |
| microsoft.extensions.options, microsoft.extensions.options.configurationextensions | `serde` | not needed: deserialize the settings into a struct |
| microsoft.extensions.http | `reqwest` | share one Client: it pools connections |
| microsoft.extensions.hosting, microsoft.extensions.hosting.abstractions | `tokio` |  |
| microsoft.extensions.hosting.windowsservices, system.serviceprocess.servicecontroller | `windows-service` |  |
| serilog.aspnetcore, serilog.settings.configuration, serilog.sinks.console, serilog.sinks.file, serilog.sinks.async, serilog.extensions.logging, nlog.extensions.logging, microsoft.extensions.logging.console, microsoft.extensions.logging.debug | `tracing-subscriber`, `tracing-appender` | no log settings file: set them up in code |
| sixlabors.imagesharp, skiasharp | `image`, `tiny-skia` | image for files and pixels, tiny-skia for 2D drawing; no text layout |
| svg.skia, svg | `resvg` |  |
| system.collections.immutable | `imbl`, `rpds` |  |
| system.text.encodings.web | `html-escape` |  |
| system.diagnostics.process | `std::process` |  |
| system.threading.tasks.extensions, system.linq.queryable, system.componentmodel.annotations, jetbrains.annotations | — | not needed in Rust |
| awssdk.s3 | `aws-sdk-s3`, `aws-config` |  |
| awssdk.sqs | `aws-sdk-sqs`, `aws-config` |  |
| awssdk.simpleemail, awssdk.simpleemailv2 | `aws-sdk-sesv2`, `aws-config` | SES API v2 |
| azure.storage.blobs | `azure_storage_blob`, `object_store` |  |
| azure.storage.queues | `azure_storage_queue` |  |
| azure.identity | `azure_identity` | not every credential type of the .NET library |
| microsoft.azure.cosmos | `azure_data_cosmos` |  |
| rabbitmq.client | `lapin` | AMQP 0-9-1; no automatic topology recovery by default |
| csvhelper | `csv` |  |
| markdig | `pulldown-cmark`, `comrak` | the HTML differs in details; extensions must be turned on |
| htmlsanitizer | `ammonia` | the default allow-list differs: write yours down and test it |
| handlebars.net, morestachio | `handlebars`, `minijinja` |  |
| closedxml, epplus, documentformat.openxml | `calamine`, `rust_xlsxwriter` | one reads and one writes: no editing in place |
| sharpziplib, sharpcompress, dotnetzip | `zip`, `tar`, `flate2` |  |
| stripe.net | `async-stripe` |  |
| sentry, sentry.aspnetcore | `sentry` |  |
| prometheus-net, prometheus-net.aspnetcore | `metrics`, `metrics-exporter-prometheus` |  |
| maxmind.geoip2 | `maxminddb` |  |
| otp.net | `totp-rs` |  |
| fido2, fido2.aspnet | `webauthn-rs` |  |
| dnsclient | `hickory-resolver` |  |
| dotnet.glob | `globset` |  |
| ignore | `ignore` |  |
| ncrontab, cronos | `croner`, `cron` | check the fields and the time zone: cron dialects differ |
| diacritical.net | `deunicode` |  |
| ipaddressrange | `ipnet` |  |
| monotorrent | `librqbit` |  |
| aspnetcoreratelimit | `tower_governor` |  |
| swashbuckle.aspnetcore.redoc | `utoipa-redoc` |  |
| microsoft.aspnetcore.spaservices.extensions | `tower-http` | serves the built files; no dev-server proxy |
| linq2db | `sea-orm`, `diesel`, `sqlx` | no LINQ: queries are rewritten |
| pgvector | `pgvector` |  |

## Ruby (gems)

| Original | Rust | Notes |
|---|---|---|
| rails, sinatra, rack, hanami, roda, grape | `axum`, `loco-rs`, `actix-web` | loco is a Rails-inspired framework |
| activerecord, sequel, pg, mysql2, sqlite3 | `sqlx`, `diesel`, `sea-orm` |  |
| rspec, rspec-core, rspec-expectations, rspec-rails, minitest, test-unit, shoulda-matchers | `built-in #[test]`, `rstest` |  |
| sidekiq, resque, good_job, delayed_job, solid_queue | `apalis` |  |
| nokogiri | `scraper`, `quick-xml` |  |
| faraday, httparty, rest-client, typhoeus, http, excon, net-http | `reqwest` |  |
| thor, optparse, dry-cli | `clap` |  |
| redis, redis-client, hiredis, hiredis-client | `redis` |  |
| puma, unicorn, falcon | `tokio`, `hyper` | not needed: the Rust server is the binary |
| rubocop, rubocop-ast, rubocop-performance, rubocop-rails, rubocop-rspec, rubocop-minitest, standard | — | use cargo clippy for lints and cargo fmt for formatting |
| rake | — | use Cargo for standard build tasks; port custom Rake tasks separately |
| bundler | — | Cargo manages dependencies and the lockfile |
| activesupport | `jiff`, `heck`, `itertools` | mostly std; the core extensions have no single equivalent |
| json, oj, multi_json, yajl-ruby | `serde_json` |  |
| active_model_serializers, jbuilder, blueprinter, alba | `serde`, `serde_json` | derive Serialize on a response struct |
| json_schemer, json-schema | `jsonschema` |  |
| csv | `csv` |  |
| psych | `serde_norway`, `serde_yaml_ng` | serde_yaml is archived; YAML with Ruby objects has no equivalent |
| rexml, ox, libxml-ruby | `quick-xml`, `roxmltree` | roxmltree is a read-only tree; quick-xml reads and writes as a stream |
| msgpack | `rmp-serde` |  |
| google-protobuf, grpc | `prost`, `tonic` |  |
| plist | `plist` |  |
| redcarpet, kramdown, commonmarker | `pulldown-cmark`, `comrak` | kramdown and redcarpet have their own extensions: compare the HTML |
| haml, slim, erubi | `askama`, `maud`, `minijinja` | askama and maud check templates at compile time |
| liquid | `liquid` |  |
| mustache | `handlebars` | Handlebars extends Mustache; check whitespace and lambdas |
| loofah, sanitize, rails-html-sanitizer | `ammonia` |  |
| rouge, coderay | `syntect` |  |
| sassc, sassc-embedded, dartsass-rails | `grass` |  |
| devise, warden, sorcery, authlogic | `axum-login`, `tower-sessions`, `password-auth` | no 1:1 equivalent: routes, views and mails are yours to write |
| bcrypt, argon2 | `bcrypt`, `argon2` | use bcrypt to verify existing bcrypt hashes; argon2 only as a deliberate migration |
| jwt | `jsonwebtoken` |  |
| omniauth, omniauth-oauth2, omniauth_openid_connect, oauth2 | `oauth2`, `openidconnect` |  |
| rotp | `totp-rs` |  |
| webauthn | `webauthn-rs` |  |
| pundit, cancancan | `casbin` | often a plain function per action is enough |
| rack-cors | `tower-http` | the cors feature |
| rack-attack | `tower_governor`, `governor` |  |
| dry-validation, dry-schema | `garde`, `validator` |  |
| aasm, state_machines | `statig` | an enum and a match is often enough |
| kaminari, will_paginate, pagy | — | LIMIT/OFFSET or keyset queries with your database crate |
| graphql | `async-graphql`, `juniper` |  |
| elasticsearch | `elasticsearch` |  |
| dalli | `memcache` |  |
| lru_redux | `moka`, `lru` |  |
| connection_pool | `deadpool`, `bb8` | sqlx has its own pool |
| concurrent-ruby, parallel | `rayon`, `tokio`, `crossbeam` | rayon for CPU work, tokio for I/O |
| bunny, sneakers | `lapin` |  |
| rdkafka, ruby-kafka, karafka | `rdkafka` |  |
| whenever, rufus-scheduler, clockwork, sidekiq-scheduler | `tokio-cron-scheduler`, `apalis` |  |
| websocket-driver, faye-websocket, actioncable | `tokio-tungstenite`, `axum` |  |
| web-push, webpush | `web-push` |  |
| mail, actionmailer, pony | `lettre`, `mail-parser` | lettre builds and sends; mail-parser reads |
| carrierwave, shrine, paperclip, kt-paperclip, activestorage | `object_store`, `aws-sdk-s3` |  |
| aws-sdk-s3 | `aws-sdk-s3`, `object_store` |  |
| mini_magick, rmagick, image_processing, ruby-vips | `image`, `fast_image_resize` | resized pixels will not match ImageMagick or libvips |
| prawn | `krilla`, `printpdf`, `typst` |  |
| pdf-reader | `lopdf`, `pdf-extract` |  |
| rubyzip | `zip` |  |
| roo | `calamine` |  |
| caxlsx, axlsx | `rust_xlsxwriter` |  |
| rqrcode | `qrcode` |  |
| tzinfo, tzinfo-data | `jiff` |  |
| i18n, rails-i18n | `fluent`, `rust-i18n` |  |
| money | `rusty-money`, `rust_decimal` | keep the rounding mode of the original |
| bigdecimal | `bigdecimal`, `rust_decimal` | rust_decimal has at most 28-29 digits |
| addressable | `url` | url follows the WHATWG rules, Addressable RFC 3986: some URLs normalise differently |
| public_suffix | `psl` |  |
| mime-types, mini_mime, marcel | `mime_guess` | marcel also looks at the content |
| maxminddb | `maxminddb` |  |
| dotenv, dotenv-rails | `dotenvy` |  |
| logger, lograge, semantic_logger | `tracing`, `tracing-subscriber` |  |
| opentelemetry-api, opentelemetry-sdk | `opentelemetry` |  |
| sentry-ruby, sentry-rails | `sentry` |  |
| prometheus-client, prometheus_exporter | `prometheus`, `metrics` |  |
| pastel, colorize, rainbow, colored2 | `owo-colors` |  |
| tty-prompt, highline | `inquire`, `dialoguer` |  |
| ruby-progressbar, tty-progressbar | `indicatif` |  |
| terminal-table, tty-table | `comfy-table`, `tabled` |  |
| diffy, diff-lcs | `similar` |  |
| listen | `notify` |  |
| guard | `bacon`, `watchexec-cli` | command-line tools, not dependencies |
| octokit | `octocrab` |  |
| rugged, git | `gix`, `git2` |  |
| stripe | `async-stripe` |  |
| ruby-macho | `object`, `goblin` |  |
| webmock, vcr | `wiremock`, `mockito` | these start a local server: the base URL has to be configurable |
| faker, factory_bot, factory_bot_rails, fabrication | `fake` |  |
| capybara, selenium-webdriver | `thirtyfour`, `fantoccini` |  |
| simplecov | `cargo-llvm-cov` | a command-line tool, not a dependency |
| benchmark-ips | `criterion`, `divan` |  |
| stackprof, ruby-prof, vernier | `samply`, `pprof` |  |
| memory_profiler | `dhat` |  |
| brakeman, bundler-audit | `cargo-audit`, `cargo-deny` | they check dependencies; brakeman's analysis of your code has no equivalent |
| sorbet, sorbet-runtime, sorbet-static-and-runtime, tapioca | — | the compiler checks the types |
| yard, rdoc, sdoc | — | cargo doc |
| bootsnap, zeitwerk, spring | — | nothing to load at run time |
| pry, byebug, debug | — | rust-gdb or rust-lldb, or dbg! |
| rb-sys, ffi, magnus | `magnus`, `rb-sys` | native gems -> magnus; see other-languages-to-rust |

## PHP (Composer)

| Original | Rust | Notes |
|---|---|---|
| laravel/framework, symfony/http-kernel, symfony/framework-bundle, slim/slim, laminas/laminas-mvc | `axum`, `loco-rs`, `actix-web` |  |
| guzzlehttp/guzzle, symfony/http-client | `reqwest` |  |
| doctrine/orm, doctrine/dbal, illuminate/database | `sqlx`, `diesel`, `sea-orm` |  |
| monolog/monolog | `tracing` |  |
| phpunit/phpunit, pestphp/pest | `built-in #[test]`, `rstest` |  |
| twig/twig, illuminate/view | `minijinja`, `askama`, `tera` |  |
| symfony/console | `clap` |  |
| firebase/php-jwt, lcobucci/jwt | `jsonwebtoken` |  |
| predis/predis, phpredis | `redis` |  |
| psr/log | `tracing`, `log` | a logging facade: pick the subscriber at the top of the program |
| psr/http-message, psr/http-factory, fig/http-message-util | `http` |  |
| psr/container, psr/event-dispatcher, psr/clock, psr/cache, psr/simple-cache, psr/link, psr/http-client, psr/http-server-handler, psr/http-server-middleware, psr/http-server-factory | — | not needed: these are interfaces; declare a trait where you need one |
| symfony/polyfill-ctype, symfony/polyfill-iconv, symfony/polyfill-intl-grapheme, symfony/polyfill-intl-icu, symfony/polyfill-intl-idn, symfony/polyfill-intl-normalizer, symfony/polyfill-intl-messageformatter, symfony/polyfill-mbstring, symfony/polyfill-php73, symfony/polyfill-php80, symfony/polyfill-php81, symfony/polyfill-php82, symfony/polyfill-php83, symfony/polyfill-php84, symfony/polyfill-php85, symfony/polyfill-php86, symfony/polyfill-uuid, paragonie/random_compat | — | not needed: they add functions of newer PHP versions |
| symfony/process | `std::process`, `duct` | std::process has no timeout of its own |
| composer/semver | `semver` | Composer constraints (^, ~, \|\|, stability flags) are not read the same way |
| intervention/image | `image`, `fast_image_resize` |  |
| league/flysystem, league/flysystem-local, league/flysystem-aws-s3-v3, league/flysystem-memory | `object_store` | local, memory, S3, GCS and Azure behind one trait; no permissions or visibility |
| aws/aws-sdk-php | `aws-sdk-s3`, `aws-config` | one crate per service |
| symfony/event-dispatcher | — | usually plain function calls; tokio::sync::broadcast if listeners are unknown |
| symfony/http-foundation | `http`, `axum` |  |
| symfony/routing, nikic/fast-route | `axum`, `matchit` |  |
| symfony/mailer, phpmailer/phpmailer, swiftmailer/swiftmailer, symfony/mime, symfony/mailgun-mailer, symfony/postmark-mailer | `lettre` | SMTP and MIME; for a provider's HTTP API use reqwest |
| bacon/bacon-qr-code, endroid/qr-code | `qrcode` |  |
| composer/ca-bundle | `rustls-platform-verifier`, `webpki-roots` | not a file: TLS clients use the system's or Mozilla's roots |
| egulias/email-validator | `email_address` | syntax only: no DNS checks |
| ezyang/htmlpurifier, stevebauman/purify, mews/purifier, xemlock/htmlpurifier-html5 | `ammonia` | the default allow-list differs: write yours down and test it |
| justinrainbow/json-schema, opis/json-schema | `jsonschema` |  |
| laravel/socialite, league/oauth2-client, socialiteproviders/discord, socialiteproviders/gitlab, socialiteproviders/microsoft-azure, socialiteproviders/okta, socialiteproviders/openidconnect, socialiteproviders/twitch | `oauth2`, `openidconnect` | no ready-made providers: set each one's URLs |
| laravel/tinker, psy/psysh | — | no REPL in Rust: write a test or a small binary |
| league/commonmark, erusev/parsedown, michelf/php-markdown | `pulldown-cmark`, `comrak` | the HTML differs in details; extensions must be turned on |
| ramsey/uuid, symfony/uid | `uuid`, `ulid` |  |
| symfony/finder, symfony/filesystem | `walkdir`, `globset`, `std::fs` |  |
| symfony/yaml, mustangostang/spyc | `serde_norway`, `serde_yaml_ng` | YAML 1.1 and 1.2 read values such as `yes` differently |
| dragonmantank/cron-expression | `croner`, `cron` | check the fields and the time zone: cron dialects differ |
| fakerphp/faker | `fake` |  |
| giggsey/libphonenumber-for-php, giggsey/libphonenumber-for-php-lite | `phonenumber` | no geocoding or carrier names |
| guzzlehttp/psr7, slim/psr7, nyholm/psr7, laminas/laminas-diactoros | `http` |  |
| guzzlehttp/promises, react/promise | `futures` | async/await replaces most of it |
| nesbot/carbon, cakephp/chronos | `jiff`, `time` | format strings differ from PHP's date() |
| pragmarx/google2fa, robthree/twofactorauth, spomky-labs/otphp, pragmarx/google2fa-laravel, jc5/google2fa-laravel | `totp-rs` |  |
| vlucas/phpdotenv, symfony/dotenv | `dotenvy` |  |
| webmozart/assert, beberlei/assert | — | not needed: assert! and types |
| symfony/dependency-injection, php-di/php-di, pimple/pimple | — | not needed: pass dependencies as arguments, behind a trait if they vary |
| symfony/config | `config`, `figment` |  |
| symfony/expression-language | `cel`, `rhai` | another syntax: stored expressions need converting |
| symfony/translation | `fluent-bundle`, `rust-i18n` | another message format: translations need converting |
| voku/portable-ascii | `deunicode` | transliterations differ and there are no per-language rules |
| sentry/sentry, sentry/sentry-laravel, sentry/sentry-symfony | `sentry` |  |
| php-amqplib/php-amqplib | `lapin` |  |
| meilisearch/meilisearch-php | `meilisearch-sdk` |  |
| elasticsearch/elasticsearch | `elasticsearch` | official client, still published as alpha |
| opensearch-project/opensearch-php | `opensearch` |  |
| brick/math, moneyphp/money | `rust_decimal`, `num-bigint` | rust_decimal holds about 28 digits; no currencies |
| dompdf/dompdf, tecnickcom/tcpdf, mpdf/mpdf, knplabs/knp-snappy | `chromiumoxide`, `printpdf` | no HTML-to-PDF library of the same kind: print with Chrome, or build the PDF |
| geoip2/geoip2, maxmind-db/reader | `maxminddb` |  |
| james-heinrich/getid3, wapmorgan/mp3info | `lofty`, `symphonia` | audio tags only, not video |
| league/csv | `csv` |  |
| league/html-to-markdown | `htmd` |  |
| league/uri | `url` | url follows the WHATWG standard, not RFC 3986 |
| deepdiver/zipstreamer, maennchen/zipstream-php | `zip`, `async_zip` |  |
| pear/archive_tar | `tar` |  |
| spatie/laravel-permission | `casbin` | roles and permissions; the database tables are yours |
| web-auth/webauthn-lib, laravel/passkeys | `webauthn-rs` |  |
| webonyx/graphql-php | `async-graphql`, `juniper` |  |
| sabre/dav | `dav-server` | WebDAV only: no CalDAV or CardDAV server |
| onelogin/php-saml | `samael` | young crate: signatures need its `xmlsec` feature and the C library |
| matthiasmullie/minify, tubalmartin/cssmin, tedivm/jshrink | `lightningcss`, `oxc_minifier` | lightningcss for CSS, oxc_minifier for JavaScript |
| mck89/peast | `oxc_parser` |  |
| sebastian/diff | `similar` |  |
| seld/jsonlint | `serde_json` | serde_json errors give line and column |
| filp/whoops, spatie/laravel-ignition, nunomaduro/collision, symfony/error-handler | `anyhow`, `color-eyre` | reports in the terminal, no error page |
| symfony/var-dumper | — | not needed: dbg! and {:#?} |
| laravel/prompts | `inquire`, `dialoguer` |  |
| nunomaduro/termwind | `owo-colors` |  |
| symfony/serializer, league/fractal, jms/serializer | `serde` |  |
| symfony/validator, illuminate/validation | `validator`, `garde` |  |
| symfony/cache, illuminate/cache | `moka`, `redis` |  |
| illuminate/console | `clap` |  |
| illuminate/mail | `lettre` |  |
| illuminate/queue | `apalis` |  |
| illuminate/session | `tower-sessions` |  |
| illuminate/hashing | `argon2`, `bcrypt` | Laravel's hashes are bcrypt or argon2: both crates verify them |
| illuminate/container, illuminate/contracts | — | mostly not needed: std, traits and arguments |
| symfony/monolog-bridge | `tracing` |  |
| laravel/cashier, stripe/stripe-php | `async-stripe` |  |
| laminas/laminas-escaper | `html-escape` | no escaping for JavaScript or CSS contexts |
| masterminds/html5 | `html5ever`, `scraper` |  |
| pelago/emogrifier, tijsverkoyen/css-to-inline-styles | `css-inline` |  |
| saloonphp/saloon | `reqwest` |  |
| mockery/mockery | `mockall` |  |
| phpstan/phpstan, vimeo/psalm, friendsofphp/php-cs-fixer, squizlabs/php_codesniffer, laravel/pint, rector/rector, larastan/larastan | — | tooling: cargo clippy and rustfmt |
| mlocati/ip-lib | `ipnet` | std::net parses single addresses; ipnet adds ranges |
| laravel/serializable-closure, laminas/laminas-httphandlerrunner | — | not needed: no closures to serialize, and the server sends the response |
| asm89/stack-cors, fruitcake/php-cors | `tower-http` | its `cors` feature |
| illuminate/filesystem | `std::fs`, `object_store` |  |
| illuminate/config | `config`, `figment` |  |

## C / C++ libraries

| Original | Rust | Notes |
|---|---|---|
| curl, libcurl, cpr | `reqwest`, `ureq`, `curl` | curl crate if you must keep libcurl behaviour |
| openssl, libssl, libcrypto, boringssl, mbedtls, wolfssl, gnutls | `rustls`, `ring`, `aws-lc-rs`, `openssl` | rustls for TLS; openssl crate only when you need exact OpenSSL behaviour |
| zlib, libz, miniz | `flate2`, `zlib-rs` | flate2 defaults to a pure-Rust backend |
| bzlib, bzip2 | `bzip2` |  |
| lz4 | `lz4_flex` |  |
| zstd | `zstd` |  |
| lzma, liblzma, xz | `xz2`, `lzma-rs` |  |
| sqlite3, sqlite | `rusqlite` | bundled feature compiles SQLite for you |
| pthread, threads, openmp, omp, tbb | `std::thread`, `rayon`, `crossbeam` | rayon replaces OpenMP parallel-for; std::thread::scope for structured threads |
| libuv, uv, libevent, event2, asio, boost/asio, libev | `tokio`, `mio` |  |
| boost | `std`, `itertools`, `petgraph`, `tokio` | map per Boost library: asio->tokio, graph->petgraph, program_options->clap, filesystem->std::fs |
| boost/program_options, getopt, argp, cxxopts, cli, cli11, gflags, argparse | `clap` |  |
| boost/filesystem | `std::fs`, `std::path`, `walkdir` |  |
| boost/graph | `petgraph` |  |
| nlohmann, nlohmann_json, rapidjson, cjson, jansson, json-c, simdjson, jsoncpp, json | `serde_json`, `simd-json`, `sonic-rs` |  |
| yaml-cpp, yaml, libyaml | `serde_norway`, `serde_yaml_ng` |  |
| libxml, libxml2, tinyxml2, pugixml, expat, rapidxml, xerces | `quick-xml`, `roxmltree`, `xml-rs` |  |
| fmt, spdlog, glog, log4cxx, log4cplus, plog, loguru, syslog | `tracing`, `log`, `format! (std)` | fmt's syntax inspired Rust's format! – it's built in |
| gtest, googletest, catch, catch2, doctest, check, cmocka, unity, cunit, boost/test, cppunit | `built-in #[test]`, `rstest`, `insta` | keep the old suite as the parity oracle while porting |
| gmock, fff, trompeloeil, fakeit | `mockall` |  |
| google/protobuf, protobuf, protobuf-c, nanopb | `prost`, `protobuf` |  |
| grpc, grpcpp, grpc++ | `tonic` |  |
| png, libpng, jpeglib, libjpeg, jpeg, turbojpeg, stb, stb_image, stb_image_write, tiff, tiffio, webp, gif_lib | `image`, `png`, `zune-jpeg` |  |
| libavcodec, libavformat, libavutil, libswscale, ffmpeg | `ffmpeg-next`, `symphonia` | ffmpeg-next binds FFmpeg; symphonia is pure-Rust audio decoding |
| sdl, sdl2, sdl3 | `sdl2`, `sdl3`, `winit`, `macroquad` |  |
| gl, glew, glad, glfw, glfw3, opengl, glut, freeglut | `glow`, `glutin`, `winit`, `wgpu` | wgpu if you can leave raw OpenGL behind |
| vulkan, volk | `ash`, `vulkano`, `wgpu` |  |
| qt, qt5, qt6, qtcore, qtgui, qtwidgets, qtquick, qtqml, qtnetwork, qapplication, qwidget, qobject, qstring, qcoreapplication, qmainwindow | `cxx-qt`, `slint` | keep Qt and bridge with CXX-Qt, or rewrite the UI in slint |
| gtk, gtk3, gtk4, glib, gio | `gtk4`, `glib`, `gio` | gtk-rs bindings |
| imgui, dear-imgui | `egui`, `imgui` |  |
| eigen, eigen3, blas, cblas, lapack, lapacke, armadillo, openblas, mkl | `nalgebra`, `faer`, `ndarray` |  |
| fftw, fftw3, kissfft | `rustfft`, `realfft` |  |
| regex, pcre, pcre2, re2, boost/regex, oniguruma | `regex`, `fancy-regex`, `pcre2` |  |
| readline, editline, linenoise, libedit, replxx | `rustyline`, `reedline` |  |
| ncurses, curses, ncursesw, notcurses, ftxui | `ratatui`, `crossterm` |  |
| sodium, libsodium, nacl | `dryoc`, `chacha20poly1305`, `x25519-dalek`, `ed25519-dalek` | RustCrypto crates per primitive, or dryoc for a libsodium-like API |
| git2, libgit2 | `gix`, `git2` | gix (gitoxide) is pure Rust; git2 binds libgit2 |
| libssh, libssh2 | `russh`, `ssh2` |  |
| hiredis, redis-plus-plus | `redis` |  |
| libpq, libpq-fe, pqxx, libpqxx, postgresql | `tokio-postgres`, `postgres`, `sqlx` |  |
| mysql, mysqlclient, mariadb | `mysql`, `mysql_async`, `sqlx` |  |
| libusb, libusb-1.0, hidapi | `nusb`, `rusb`, `hidapi` | nusb is pure Rust |
| pcap, libpcap | `pcap`, `pnet` |  |
| lua, lauxlib, lualib, luajit | `mlua` |  |
| jemalloc, mimalloc, tcmalloc | `tikv-jemallocator`, `mimalloc` |  |
| archive, libarchive, minizip, libzip | `zip`, `tar`, `compress-tools` |  |
| iconv, uchardet | `encoding_rs`, `chardetng` |  |
| unicode, icu, icu-uc, icu-i18n | `icu` | ICU4X |
| uuid, libuuid | `uuid` |  |
| uthash, khash, klib, glib-hash, sys/queue | `std::collections` | HashMap, BTreeMap, Vec, VecDeque; intrusive lists become Vec/indices |
| cairo, skia, agg | `tiny-skia`, `vello`, `cairo-rs` |  |
| freetype, freetype2, ft2build, harfbuzz, hb, fontconfig | `swash`, `harfrust`, `fontdb`, `cosmic-text` |  |
| portaudio, alsa, pulseaudio, jack, openal, miniaudio | `cpal`, `rodio` |  |
| zeromq, zmq, nanomsg, nng | `zeromq`, `zmq` |  |
| mosquitto, paho-mqtt | `rumqttc` |  |
| libmodbus, modbus | `tokio-modbus` |  |
| freertos, zephyr, cmsis, hal, stm32, arduino | `embassy-executor`, `embedded-hal`, `rtic` | see the embedded Rust book; check your chip's HAL crate |
| llvm, clang | `inkwell`, `cranelift` |  |

## Concepts (any language)

| Original | Rust | Notes |
|---|---|---|
| error-handling, exceptions, try-catch, errors | `thiserror`, `anyhow`, `miette` | thiserror for library error enums, anyhow for applications |
| unit-testing, testing, tests | `built-in #[test]`, `rstest`, `insta`, `pretty_assertions` |  |
| property-testing, property-based-testing, fuzz-testing-light | `proptest`, `quickcheck` |  |
| fuzzing, fuzz, libfuzzer, afl | `cargo-fuzz`, `libfuzzer-sys`, `afl`, `arbitrary` | cargo fuzz init; seed the corpus with your old test inputs |
| snapshot-testing, golden-files, approval-testing | `insta` |  |
| benchmarking, benchmarks, bench | `criterion`, `divan`, `hyperfine (CLI)` |  |
| mocking, mocks, test-doubles | `mockall` |  |
| undefined-behavior-detection, ub, sanitizers, valgrind, memory-checker | `miri (cargo +nightly miri test)`, `-Zsanitizer=address` | run FFI tests under Miri and ASan |
| async, async-runtime, event-loop, coroutines, green-threads | `tokio`, `smol` |  |
| data-parallelism, parallel-for, thread-pool | `rayon` |  |
| serialization, serde, marshalling | `serde`, `serde_json`, `postcard`, `rmp-serde` |  |
| cli, argument-parsing, command-line | `clap` |  |
| configuration, config, settings | `figment`, `config`, `serde` |  |
| logging, tracing, observability | `tracing`, `tracing-subscriber`, `opentelemetry` |  |
| http-server, web-framework, rest-api | `axum`, `actix-web` |  |
| http-client | `reqwest`, `ureq` |  |
| orm, database, sql | `sqlx`, `diesel`, `sea-orm` |  |
| gui, desktop-app | `slint`, `egui`, `iced`, `tauri` |  |
| tui, terminal-ui | `ratatui`, `crossterm` |  |
| game-engine, games | `bevy`, `macroquad`, `fyrox` |  |
| embedded, microcontroller, firmware, rtos | `embassy-executor`, `embedded-hal`, `rtic`, `probe-rs` |  |
| wasm, webassembly, browser | `wasm-bindgen`, `wasm-pack`, `web-sys` |  |
| python-bindings, python-extension | `pyo3`, `maturin` |  |
| node-bindings, node-addon, nodejs-native | `napi`, `napi-derive` |  |
| c-bindings, c-ffi, c-abi | `bindgen`, `cbindgen`, `cc` | bindgen: C headers -> Rust; cbindgen: Rust -> C headers; cc: compile C from build.rs |
| cpp-bindings, cpp-ffi, c++-interop | `cxx` | autocxx (bindings generated from headers) was archived by Google in 2026; a fork continues it: github.com/Choochmeque/autocxx |
| mobile-bindings, kotlin-bindings, swift-bindings | `uniffi`, `swift-bridge` |  |
| java-bindings, jni | `jni`, `uniffi` |  |
| dotnet-bindings, csharp-bindings, pinvoke | `csbindgen` |  |
| c-to-rust-transpiler, transpiler, transpile | `c2rust` | output is unsafe Rust that mirrors C: a starting point, not the destination |
| dependency-injection, di, ioc-container | — | not needed: pass dependencies explicitly, use traits for seams |
| inheritance, class-hierarchy, oop | — | traits + composition; closed hierarchies become enums |
| garbage-collection, gc, shared-mutable-graph | `Rc/Arc`, `slotmap`, `typed-arena`, `petgraph` | prefer ownership trees and indices; arenas for graphs |

