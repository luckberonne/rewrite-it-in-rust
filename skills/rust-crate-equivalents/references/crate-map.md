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
| express, koa, fastify, hapi, @hapi/hapi, @nestjs/core, restify, hono, polka | `axum`, `actix-web` |  |
| axios, node-fetch, got, superagent, undici, ky, request | `reqwest`, `ureq` |  |
| left-pad, pad-left, pad-start, is-odd, is-even, is-number, isarray, repeat-string, object-assign, array-flatten, array-uniq, string.prototype.trim, is-positive-integer, is-plain-object | `std` | no crate needed: the standard library or the type system already does this |
| lodash, underscore, ramda, lodash-es | `itertools`, `std::iter` | most helpers are iterator adapters already |
| moment, dayjs, date-fns, luxon, moment-timezone | `jiff`, `time` |  |
| zod, yup, joi, class-validator, io-ts, valibot, superstruct | `serde`, `validator`, `garde` | parse, don't validate: types + #[derive(Deserialize)] |
| ajv, jsonschema | `jsonschema` |  |
| typeorm, prisma, @prisma/client, sequelize, knex, drizzle-orm, mikro-orm, kysely, objection | `sqlx`, `diesel`, `sea-orm` |  |
| pg, postgres, pg-promise | `tokio-postgres`, `sqlx` |  |
| mysql, mysql2 | `sqlx`, `mysql_async` |  |
| sqlite3, better-sqlite3 | `rusqlite`, `sqlx` |  |
| mongoose, mongodb | `mongodb` |  |
| redis, ioredis | `redis`, `fred` |  |
| commander, yargs, minimist, oclif, meow, cac, citty | `clap` |  |
| chalk, kleur, picocolors, colors, ansi-colors | `owo-colors`, `anstream` |  |
| ora, cli-progress, listr2, progress | `indicatif` |  |
| inquirer, prompts, enquirer, @clack/prompts | `inquire`, `dialoguer`, `cliclack` |  |
| dotenv | `dotenvy` |  |
| winston, pino, bunyan, debug, loglevel | `tracing`, `tracing-subscriber` |  |
| jest, mocha, vitest, ava, jasmine, tap, uvu | `built-in #[test]`, `rstest`, `insta` | jest snapshots -> insta |
| fast-check | `proptest`, `quickcheck` |  |
| sinon, testdouble | `mockall` |  |
| ws, socket.io, isomorphic-ws | `tokio-tungstenite`, `axum`, `socketioxide` | axum has a ws feature; socketioxide speaks the socket.io protocol |
| uuid, nanoid, cuid | `uuid`, `nanoid` |  |
| jsonwebtoken, jose, passport-jwt | `jsonwebtoken` |  |
| bcrypt, bcryptjs, argon2 | `bcrypt`, `argon2` | use bcrypt to verify existing bcrypt hashes; argon2 only as a deliberate migration |
| sharp, jimp | `image`, `fast_image_resize` |  |
| marked, markdown-it, remark, showdown, micromark | `pulldown-cmark`, `comrak`, `markdown` |  |
| handlebars, ejs, pug, nunjucks, mustache, eta, liquidjs | `minijinja`, `askama`, `tera`, `handlebars` |  |
| cheerio, jsdom, htmlparser2, parse5 | `scraper`, `html5ever`, `lol_html` | lol_html for streaming HTML rewriting |
| puppeteer, playwright, @playwright/test, selenium-webdriver | `chromiumoxide`, `fantoccini`, `headless_chrome` |  |
| graphql, apollo-server, @apollo/server, graphql-yoga, type-graphql | `async-graphql`, `juniper` |  |
| @grpc/grpc-js, grpc | `tonic` |  |
| protobufjs, google-protobuf, @bufbuild/protobuf | `prost` |  |
| rxjs | `futures`, `tokio-stream` | streams + combinators |
| electron | `tauri` | tauri keeps your web UI and swaps the Node backend for Rust |
| react, react-dom, vue, svelte, @angular/core, solid-js, preact, next, nuxt | `leptos`, `dioxus`, `yew` | honest take: frontends usually stay in TS; move logic to Rust/WASM only where it pays |
| webpack, esbuild, rollup, vite, parcel, babel, @babel/core, terser, eslint, prettier, typescript, tsc | — | build tooling, not runtime code: don't port it (Rust-based options exist: rspack, rolldown, oxc, biome, swc) |
| csv-parse, papaparse, fast-csv, csv-parser | `csv` |  |
| js-yaml, yaml | `serde_norway`, `serde_yaml_ng` | serde_yaml is archived; check lib.rs for the maintained fork |
| xml2js, fast-xml-parser, xmldom, sax | `quick-xml`, `roxmltree` |  |
| nodemailer | `lettre` |  |
| node-cron, cron, node-schedule, agenda | `tokio-cron-scheduler` |  |
| chokidar | `notify` |  |
| glob, fast-glob, globby, minimatch, micromatch | `glob`, `globset`, `ignore` |  |
| semver | `semver`, `nodejs-semver` | semver is Cargo's flavour, not npm's: no \|\|, hyphen ranges or v prefix, and comparators need commas. nodejs-semver is closer, still not identical: diff it against node-semver's fixtures |
| bullmq, bull, bee-queue | `apalis` |  |
| kafkajs, node-rdkafka | `rdkafka` |  |
| amqplib | `lapin` |  |
| aws-sdk, @aws-sdk/* | `aws-sdk-s3`, `aws-config` | one aws-sdk-<service> crate per service |
| stripe | `async-stripe` | community-maintained |
| three, babylonjs, pixi.js | `wgpu`, `bevy`, `three-d` |  |
| immutable, immer | `imbl`, `rpds` | ownership often removes the need for immutable collections |
| lru-cache, node-cache, keyv | `moka`, `lru` |  |
| p-limit, p-queue, async, bluebird | `tokio`, `futures` | tokio::sync::Semaphore, futures::stream::buffer_unordered |
| big.js, decimal.js, bignumber.js, bn.js | `rust_decimal`, `num-bigint` |  |
| crypto-js, node-forge, tweetnacl, @noble/hashes, @noble/curves | `sha2`, `aes-gcm`, `ed25519-dalek`, `ring` |  |
| @opentelemetry/api, @opentelemetry/sdk-node, prom-client | `opentelemetry`, `prometheus`, `metrics` |  |
| @napi-rs/cli, neon-cli, node-gyp, node-addon-api, nan | `napi`, `napi-derive` | native addons -> napi-rs; see the js-ts-to-rust skill |
| @types/* | — | type stubs: not needed, Rust types are the source of truth |
| nodemon, ts-node, tsx, husky, lint-staged, concurrently, cross-env, rimraf, npm-run-all, dotenv-cli, ts-jest, @swc/core, tsup, turbo, lerna, nx, changesets, @changesets/cli, typescript-eslint, @typescript-eslint/parser, @typescript-eslint/eslint-plugin, eslint-config-prettier, eslint-plugin-import | — | dev tooling: cargo, cargo-watch/bacon and just replace it; nothing to port |
| supertest, nock, msw | `axum-test`, `wiremock`, `httpmock` |  |
| nyc, c8, istanbul | `cargo-llvm-cov` |  |
| body-parser, cors, helmet, morgan, compression, cookie-parser, express-session, multer, express-rate-limit | `axum`, `tower-http`, `tower-sessions`, `tower_governor` | Express middleware maps to axum extractors + tower-http layers |
| passport, passport-local, next-auth, @auth/core | `axum-login`, `oauth2`, `openidconnect` |  |
| uuidv4, short-uuid | `uuid` |  |
| fs-extra, graceful-fs, mkdirp, del, tmp, tempy | `std::fs`, `tempfile`, `walkdir` |  |
| execa, cross-spawn, shelljs, zx | `std::process`, `duct`, `xshell` |  |
| eventemitter3, events, mitt | `tokio::sync::broadcast`, `crossbeam-channel` |  |
| openai, langchain, @langchain/core, ai | `reqwest`, `serde_json` | LLM SDKs: check lib.rs for current community clients, or call the HTTP API with reqwest |
| accepts, content-disposition, content-type, cookie, cookie-signature, encodeurl, escape-html, etag, finalhandler, fresh, http-errors, mime, mime-types, on-finished, parseurl, proxy-addr, qs, range-parser, router, send, serve-static, statuses, type-is, vary, raw-body, negotiator, path-to-regexp, querystring | `http`, `headers`, `tower-http`, `mime_guess`, `serde_urlencoded`, `cookie` | HTTP plumbing micro-packages: typed headers, ServeDir, status codes and routing ship with the axum/tower stack |
| once, inherits, safe-buffer, setprototypeof, merge-descriptors, depd, ee-first, destroy, unpipe, util-deprecate, object-assign, core-js, regenerator-runtime, tslib, @babel/runtime, es6-promise, util | — | JavaScript language shims/polyfills: not needed in Rust (#[deprecated] replaces depd) |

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

## C# / .NET (NuGet)

| Original | Rust | Notes |
|---|---|---|
| newtonsoft.json, system.text.json | `serde`, `serde_json` |  |
| microsoft.aspnetcore.app, microsoft.aspnetcore.mvc, microsoft.aspnetcore.openapi, swashbuckle.aspnetcore | `axum`, `utoipa` | utoipa generates OpenAPI from Rust types |
| microsoft.entityframeworkcore, microsoft.entityframeworkcore.sqlserver, npgsql.entityframeworkcore.postgresql, dapper, npgsql | `sqlx`, `diesel`, `sea-orm`, `tiberius` | tiberius for SQL Server |
| serilog, nlog, microsoft.extensions.logging, log4net | `tracing`, `tracing-subscriber` |  |
| xunit, nunit, mstest.testframework, fluentassertions | `built-in #[test]`, `rstest` |  |
| moq, nsubstitute, fakeiteasy | `mockall` |  |
| automapper, mapster | `From/Into impls` | explicit From impls are idiomatic |
| polly | `tower`, `backon` |  |
| commandlineparser, system.commandline, spectre.console.cli | `clap` |  |
| grpc.net.client, grpc.aspnetcore, google.protobuf | `tonic`, `prost` |  |
| avalonia, microsoft.maui.controls, wpf, winforms | `slint`, `egui`, `iced`, `tauri` |  |
| hangfire.core, quartz | `apalis`, `tokio-cron-scheduler` |  |
| stackexchange.redis | `redis`, `fred` |  |
| fluentvalidation | `validator`, `garde` |  |
| mediatr | — | not needed: plain traits and functions |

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

