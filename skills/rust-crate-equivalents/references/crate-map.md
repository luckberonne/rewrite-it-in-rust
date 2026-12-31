# Rust crate equivalents

<!-- Generated from data/crate-map.toml by `cargo riir crates --all --format markdown`. Do not edit by hand. -->

What to reach for in Rust when the original code uses a given library or idea. Crates are listed best-default first. Always check the current version and maintenance status on [crates.io](https://crates.io) or [lib.rs](https://lib.rs) before adding one, and prefer `cargo add <crate>` so you get the latest release.

Contents: [Python (PyPI)](#python-pypi) · [JavaScript / TypeScript (npm)](#javascript--typescript-npm) · [Go](#go) · [Java / Kotlin (Maven, Gradle)](#java--kotlin-maven-gradle) · [C# / .NET (NuGet)](#c--net-nuget) · [Ruby (gems)](#ruby-gems) · [PHP (Composer)](#php-composer) · [C / C++ libraries](#c--c-libraries) · [Concepts (any language)](#concepts-any-language)

## Python (PyPI)

| Original | Rust | Notes |
|---|---|---|
| requests, httpx, urllib3, aiohttp, pycurl, geventhttpclient | `reqwest`, `ureq` | reqwest for async/full-featured clients, ureq for simple blocking calls |
| flask, fastapi, starlette, django, sanic, bottle, tornado, litestar, cherrypy, channels | `axum`, `actix-web` | axum (tokio + tower) is the common default; Django's admin/ORM have no 1:1 equivalent |
| uvicorn, gunicorn, hypercorn, granian | `tokio`, `hyper` | not needed: a Rust web server is its own production binary |
| sqlalchemy, psycopg2, psycopg2-binary, psycopg, asyncpg, peewee, tortoise-orm, sqlmodel, psycopg-c, flask-sqlalchemy | `sqlx`, `diesel`, `sea-orm`, `tokio-postgres` | sqlx = compile-time checked SQL; diesel/sea-orm = ORM style |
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
| click, typer, argparse, docopt, fire, configargparse, jsonargparse | `clap` | clap derive is the de-facto standard; it reads environment variables (env feature) but not config files |
| pydantic, marshmallow, attrs, dataclasses, cattrs, pydantic-core, msgspec | `serde`, `validator`, `garde` | structs + #[derive(Deserialize)] + a validation crate |
| json, orjson, ujson, simplejson, rapidjson, meteorjson | `serde_json`, `simd-json`, `sonic-rs` |  |
| pyyaml, yaml, ruamel-yaml | `serde_norway`, `serde_yaml_ng` | serde_yaml is archived; check lib.rs for the currently maintained fork |
| toml, tomli, tomllib, tomlkit | `toml`, `toml_edit` | toml_edit preserves formatting like tomlkit |
| msgpack | `rmp-serde` |  |
| csv | `csv` |  |
| logging, loguru, structlog, python-json-logger | `tracing`, `tracing-subscriber`, `log` | tracing for structured logs and spans; its json feature writes JSON lines, with other field names |
| asyncio, trio, anyio, uvloop, gevent, greenlet | `tokio` | tokio is the default async runtime |
| multiprocessing, concurrent, concurrent-futures, threading, joblib | `rayon`, `crossbeam`, `tokio` | rayon for data parallelism (no GIL!); std::thread for plain threads |
| re, regex | `regex`, `fancy-regex` | regex has no backreferences/lookaround (linear time); fancy-regex adds them |
| datetime, arrow, pendulum, python-dateutil, dateutil, pytz, zoneinfo, tzdata, pyrfc3339, isodate | `jiff`, `time` | jiff has first-class time zones; time where a library asks for it (sqlx, diesel); chrono is unmaintained |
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
| zipfile, zlib, gzip, tarfile, lzma, zstandard, lz4, brotli, brotlicffi, backports-zstd | `zip`, `flate2`, `tar`, `xz2`, `zstd`, `lz4_flex`, `brotli` |  |
| tkinter, pyqt5, pyqt6, pyside2, pyside6, wxpython, kivy, dearpygui, pysimplegui | `egui`, `iced`, `slint`, `tauri` | GUI ports are expensive; consider keeping the UI and moving the core to Rust |
| pygame, arcade, pyglet | `bevy`, `macroquad` |  |
| networkx, igraph | `petgraph` |  |
| sympy | — | no mature equivalent: keep symbolic math in Python |
| watchdog, watchfiles | `notify` |  |
| schedule, apscheduler, cronsim | `tokio-cron-scheduler`, `croner` | tokio-cron-scheduler wants a seconds field first; croner takes 5 fields |
| smtplib, yagmail, email, flask-mail | `lettre`, `mail-parser` |  |
| markdown, mistune, markdown-it-py, commonmark | `pulldown-cmark`, `comrak` |  |
| pyinstaller, nuitka, cx-freeze, py2exe, pyinstaller-hooks-contrib, delocate | `cargo build --release` | not needed: Rust produces a single native binary |
| cachetools, functools-lru-cache, diskcache | `moka`, `lru`, `cached` |  |
| decimal, fractions | `rust_decimal`, `num-rational`, `num-bigint` |  |
| prometheus-client, opentelemetry-api, opentelemetry-sdk, opentelemetry-distro, opentelemetry-exporter-otlp-proto-grpc, opentelemetry-exporter-otlp-proto-http, opentelemetry-exporter-otlp, opentelemetry-semantic-conventions | `prometheus`, `metrics`, `opentelemetry`, `opentelemetry-otlp` | the Python auto-instrumentation packages have no equivalent: add the spans in the code |
| kafka-python, confluent-kafka, aiokafka | `rdkafka` |  |
| pika, aio-pika | `lapin` |  |
| elasticsearch, opensearch-py | `elasticsearch`, `opensearch` |  |
| selenium, playwright, pyppeteer | `chromiumoxide`, `fantoccini`, `headless_chrome` | fantoccini speaks WebDriver; chromiumoxide speaks CDP |
| openpyxl, xlrd, xlsxwriter | `calamine`, `rust_xlsxwriter` | calamine reads, rust_xlsxwriter writes |
| pypdf, pypdf2, reportlab, pdfminer-six, pymupdf, pikepdf | `lopdf`, `printpdf`, `pdf-extract` |  |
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
| more-itertools, toolz, itertools, functools, collections, funcy, sortedcontainers | `itertools`, `std::collections` |  |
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
| pydantic-settings, dynaconf, configparser, configobj, confuse | `figment`, `config` |  |
| six, typing-extensions, typing, future, importlib-metadata, importlib-resources, setuptools-scm, mypy-extensions, types-requests, types-pyyaml, django-stubs-ext, types-python-dateutil | — | compatibility/typing shims: not needed in Rust |
| pytest-asyncio, pytest-trio, anyio-pytest | `#[tokio::test]` |  |
| pytest-xdist, pytest-randomly, pytest-timeout, pytest-benchmark | `cargo-nextest`, `criterion` |  |
| coverage, pytest-cov | `cargo-llvm-cov` |  |
| black, ruff, flake8, pylint, mypy, pyright, isort, autopep8, yapf, bandit, pre-commit, tox, nox, pip-tools, setuptools, wheel, pip, build, twine, hatchling, flit-core, poetry-core, pdm-backend, pyflakes, pycodestyle, pyproject-hooks, trove-classifiers | — | dev/build tooling: rustfmt, clippy and cargo replace it; nothing to port |
| sphinx, mkdocs, mkdocs-material, furo, sphinx-rtd-theme, myst-parser, sphinx-autodoc-typehints, pallets-sphinx-themes, sphinxcontrib-log-cabinet, sphinx-tabs | — | docs tooling: keep it, or use rustdoc + mdBook |
| babel, flask-babel | `icu`, `rust-i18n` | icu formats numbers and dates from CLDR data; rust-i18n has its own files and does not read gettext .po/.mo catalogs |
| authlib, oauthlib, requests-oauthlib, httpx-oauth | `oauth2`, `openidconnect`, `oxide-auth` | oauth2/openidconnect are clients; oxide-auth for a server |
| defusedxml | `roxmltree`, `quick-xml` | no custom entity expansion by default: roxmltree rejects a DTD unless you allow it |
| feedparser | `feed-rs` | feed-rs does not sanitize the HTML of the entries |
| feedgen, pyrss2gen | `rss`, `atom_syndication` |  |
| flask-login | `axum-login`, `tower-sessions` | existing session cookies are not read |
| jsonschema | `jsonschema`, `boon` |  |
| mutagen, mediafile | `lofty` |  |
| paho-mqtt | `rumqttc`, `paho-mqtt` | rumqttc is pure Rust; paho-mqtt binds the C library |
| sentry-sdk | `sentry` |  |
| statsd | `cadence` |  |
| whitenoise | `tower-http`, `rust-embed` | ServeDir serves files; rust-embed puts them in the binary |
| flask-cors, django-cors-headers, flask-compress, django-compression-middleware | `tower-http` | CorsLayer and CompressionLayer; CORS is closed until you allow origins |
| wtforms, flask-wtf | `validator`, `garde`, `axum_csrf` | no form rendering: the HTML goes in the template; CSRF is a separate crate |
| flask-limiter, requests-ratelimiter | `governor`, `tower_governor` | the limits are kept in memory of one process |
| djangorestframework, flask-restful, flask-restx | `axum`, `utoipa` | no serializers, viewsets or browsable API: write handlers with serde types |
| drf-spectacular | `utoipa` |  |
| graphene, graphql-core, graphql-relay | `async-graphql`, `juniper` |  |
| flask-socketio, python-socketio, python-engineio | `socketioxide`, `engineioxide`, `rust_socketio` | socketioxide and engineioxide are servers; rust_socketio is a client |
| flask-migrate, alembic | `sqlx`, `refinery` | plain SQL migrations: nothing is generated from the models, and the version table is not Alembic's |
| django-storages | `object_store` |  |
| azure-storage-blob, azure-identity, azure-core | `azure_storage_blob`, `azure_identity`, `azure_core` | official Azure SDK for Rust |
| google-cloud-storage, google-cloud-pubsub, google-auth | `google-cloud-storage`, `google-cloud-pubsub`, `google-cloud-auth` | official Google Cloud client libraries, one crate per service |
| google-api-python-client | `google-drive3`, `google-cloud-auth` | one generated crate per API (google-drive3 is Drive); Google Cloud services have official google-cloud-* crates |
| dnspython, aiodns | `hickory-resolver`, `hickory-proto` |  |
| curl-cffi | `wreq`, `wreq-util` | browser TLS fingerprints come from wreq-util; they are not the same set as curl-impersonate's |
| h2, hyperframe | `h2` |  |
| h11 | `hyper`, `httparse` |  |
| wsproto | `tungstenite` | tungstenite does the I/O itself; wsproto only the protocol |
| aioquic | `quinn`, `h3` | h3 (HTTP/3) is still 0.0.x |
| ifaddr | `if-addrs` |  |
| ldap3 | `ldap3` |  |
| pyzmq | `zeromq` | pure Rust, without all socket types and options of libzmq |
| pyotp | `totp-rs` | its builder refuses secrets under 128 bits by default, which pyotp accepts |
| fido2 | `webauthn-rs` |  |
| pysaml2 | `samael` | young crate (0.1): check the flows you need |
| python-gnupg | `sequoia-openpgp`, `pgp` | they implement OpenPGP themselves: GnuPG's keyring and agent are not used |
| email-validator | `email_address`, `validator` | syntax only: no DNS deliverability check |
| validators | `validator`, `url` |  |
| nh3 | `ammonia` | nh3 is a binding of ammonia |
| jiter | `jiter`, `serde_json` | jiter is written in Rust |
| ijson | `struson`, `serde_json` |  |
| jq | `jaq-core` | jaq differs from jq in some filters and number handling |
| jsonpath-ng | `serde_json_path` | RFC 9535 syntax: the jsonpath-ng extensions are not there |
| sqlparse | `sqlparser` | a real parser: it rejects what it cannot parse and does not reformat like sqlparse |
| linkify-it-py | `linkify` |  |
| inscriptis | `html2text` | the text layout differs |
| python-magic, puremagic, python-magic-bin | `infer`, `tree_magic_mini`, `magic` | magic binds libmagic and gives the same answers; infer knows far fewer types |
| pathspec | `ignore`, `globset` |  |
| pathvalidate | `sanitize-filename` |  |
| rapidfuzz | `rapidfuzz`, `strsim` | the Rust rapidfuzz has fewer scorers and no process.extract |
| jellyfish | `strsim`, `rphonetic` | strsim for distances, rphonetic for phonetic codes |
| unidecode, text-unidecode | `deunicode` | a few transliterations differ |
| titlecase | `titlecase` |  |
| timeago | `timeago` |  |
| pytimeparse | `jiff` | the accepted formats differ from pytimeparse's: check each form you read |
| parsedatetime | `interim` | English only, and a smaller set of phrases |
| langdetect | `whatlang`, `lingua` | other models: results differ on short texts |
| phonenumbers, phonenumberslite | `phonenumber` |  |
| faker | `fake` | the generated values differ for the same seed |
| zxcvbn | `zxcvbn` |  |
| segno, qrcode | `qrcode` |  |
| zxing-cpp | `rxing` |  |
| pystache, pybars3, chevron | `handlebars`, `ramhorns` | ramhorns for Mustache, handlebars for Handlebars |
| ua-parser, user-agents | `uaparser` | needs the regexes.yaml of uap-core |
| python-ipware | `axum-client-ip` | you choose the one header your proxy sets |
| publicsuffix2, tldextract | `psl`, `publicsuffix` | psl embeds the list; publicsuffix loads it |
| pdf2image | `pdfium-render` | needs the Pdfium library; pdf2image uses Poppler |
| whoosh | `tantivy` | other index format and query syntax: index again |
| tantivy | `tantivy` | the Python package is a binding of this crate |
| sqlite-vec | `sqlite-vec` | the same C extension: load it with rusqlite |
| qdrant-client | `qdrant-client` | official client |
| sentence-transformers | `fastembed`, `candle-transformers` | fastembed runs a set list of models with ONNX Runtime |
| oracledb, cx-oracle | `oracle` | binds ODPI-C: needs the Oracle client libraries |
| pyodbc | `odbc-api` |  |
| psycopg-pool | `deadpool-postgres`, `sqlx` |  |
| sshtunnel | `russh` | no ready-made tunnel: forward a direct-tcpip channel |
| ssh-python, scp | `russh`, `ssh2` |  |
| kombu | `lapin` | AMQP only: kombu's other transports and serializers are not there |
| rq-scheduler | `apalis` | jobs already in Redis are not read: drain the queue first |
| stripe | `async-stripe` | not from Stripe; check that it covers the calls and API version you use |
| pyacoustid | `rusty-chromaprint`, `reqwest` | computes the fingerprint; call the AcoustID web API yourself |
| resampy | `rubato` | other filters: samples are not identical |
| py7zr | `sevenz-rust2` |  |
| rarfile | `unrar` | binds the UnRAR C++ code, with its licence |
| reflink | `reflink-copy` |  |
| pyperclip | `arboard` |  |
| python-mpd2 | `mpd_client` |  |
| pywin32, pywin32-ctypes | `windows`, `windows-sys` |  |
| jeepney, dbus-python, dbus-fast | `zbus` |  |
| secretstorage, keyring | `keyring`, `secret-service` |  |
| pygobject | `glib`, `gtk4` | gtk-rs bindings |
| llfuse, pyfuse3, mfusepy, fusepy | `fuser` |  |
| pyserial | `serialport` |  |
| zeroconf | `mdns-sd` |  |
| bleak | `btleplug` |  |
| pyusb | `nusb`, `rusb` |  |
| pymodbus | `tokio-modbus` |  |
| evdev | `evdev` |  |
| distro | `os_info` | names and version strings differ |
| tzlocal | `iana-time-zone`, `jiff` |  |
| macholib, pefile | `goblin` |  |
| concurrent-log-handler | `file-rotate` | rotates by size; it does not lock the file between processes |
| shtab | `clap_complete` |  |
| resolvelib | `pubgrub` | another algorithm: the chosen versions and error messages differ |
| maxminddb, maxminddb-geolite2, geoip2 | `maxminddb` | the database file is not included |
| diff-match-patch | `similar` | diffs only: no fuzzy match or patch format of diff-match-patch |
| yarl, furl | `url` |  |
| multidict | `http`, `multimap` | http::HeaderMap for headers |
| aiofiles | `tokio::fs` |  |
| voluptuous | `serde`, `garde` |  |
| numba | — | not needed: Rust is compiled ahead of time |
| debugpy | — | debugger server: not needed, use a native debugger |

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
| github.com/gin-gonic/gin, github.com/labstack/echo, github.com/go-chi/chi, github.com/gofiber/fiber, github.com/gorilla/mux, net/http-server, github.com/julienschmidt/httprouter, github.com/valyala/fasthttp | `axum`, `actix-web` |  |
| net/http, github.com/go-resty/resty | `reqwest`, `hyper`, `axum` | client -> reqwest; server -> axum/hyper |
| github.com/spf13/cobra, github.com/urfave/cli, flag, github.com/alecthomas/kong, github.com/alecthomas/kingpin | `clap` |  |
| github.com/spf13/viper, github.com/kelseyhightower/envconfig, github.com/caarlos0/env | `figment`, `config`, `envy` |  |
| github.com/sirupsen/logrus, go.uber.org/zap, github.com/rs/zerolog, log/slog, log, github.com/go-kit/log, k8s.io/klog, github.com/hashicorp/go-hclog | `tracing`, `tracing-subscriber` |  |
| gorm.io/gorm, github.com/jmoiron/sqlx, database/sql, github.com/jackc/pgx, github.com/lib/pq, entgo.io/ent, github.com/sqlc-dev/sqlc, gorm.io/driver | `sqlx`, `diesel`, `sea-orm`, `tokio-postgres` | sqlc users will feel at home with sqlx's checked queries |
| github.com/redis/go-redis, github.com/go-redis/redis, github.com/gomodule/redigo | `redis`, `fred` |  |
| go.mongodb.org/mongo-driver | `mongodb` |  |
| github.com/stretchr/testify, testing | `built-in #[test]`, `pretty_assertions`, `rstest` |  |
| github.com/golang/mock, go.uber.org/mock, github.com/vektra/mockery | `mockall` |  |
| google.golang.org/grpc | `tonic` |  |
| google.golang.org/protobuf, github.com/golang/protobuf, github.com/gogo/protobuf | `prost` |  |
| encoding/json, github.com/json-iterator/go, github.com/goccy/go-json, github.com/tidwall/gjson | `serde_json`, `sonic-rs` |  |
| gopkg.in/yaml.v2, gopkg.in/yaml.v3, sigs.k8s.io/yaml, github.com/goccy/go-yaml | `serde_norway`, `serde_yaml_ng` |  |
| github.com/BurntSushi/toml, github.com/pelletier/go-toml | `toml` |  |
| encoding/csv | `csv` |  |
| context | `tokio-util` | tokio_util::sync::CancellationToken + explicit timeouts |
| sync, golang.org/x/sync, golang.org/x/sync/errgroup | `tokio`, `rayon`, `crossbeam` | errgroup -> tokio::task::JoinSet; sync.WaitGroup -> std::thread::scope |
| github.com/google/uuid, github.com/gofrs/uuid | `uuid` |  |
| github.com/gorilla/websocket, nhooyr.io/websocket, github.com/coder/websocket | `tokio-tungstenite` |  |
| github.com/charmbracelet/bubbletea, github.com/rivo/tview, github.com/charmbracelet/lipgloss, charm.land/bubbletea, charm.land/lipgloss, charm.land/bubbles, github.com/charmbracelet/bubbles, github.com/gdamore/tcell | `ratatui`, `crossterm` |  |
| github.com/prometheus/client_golang, go.opentelemetry.io/otel, github.com/prometheus/client_model, github.com/prometheus/common | `prometheus`, `prometheus-client`, `metrics`, `opentelemetry` |  |
| github.com/golang-jwt/jwt, github.com/dgrijalva/jwt-go | `jsonwebtoken` |  |
| golang.org/x/crypto, crypto/tls, crypto/sha256 | `rustls`, `sha2`, `argon2`, `bcrypt`, `chacha20poly1305` |  |
| github.com/aws/aws-sdk-go, github.com/aws/aws-sdk-go-v2, github.com/aws/smithy-go | `aws-sdk-s3`, `aws-config` | smithy types come with the aws-sdk-* crates |
| github.com/segmentio/kafka-go, github.com/IBM/sarama, github.com/Shopify/sarama, github.com/confluentinc/confluent-kafka-go | `rdkafka` |  |
| github.com/nats-io/nats.go | `async-nats` |  |
| k8s.io/client-go, sigs.k8s.io/controller-runtime | `kube`, `k8s-openapi` |  |
| github.com/fsnotify/fsnotify | `notify` |  |
| golang.org/x/time/rate, golang.org/x/time | `governor` |  |
| github.com/shopspring/decimal | `rust_decimal` |  |
| regexp | `regex` | both are linear-time RE2-style engines |
| time | `std::time`, `jiff`, `time` |  |
| os/exec | `std::process`, `duct` |  |
| html/template, text/template | `askama`, `minijinja`, `tera` |  |
| github.com/spf13/pflag | `clap` |  |
| github.com/cpuguy83/go-md2man | `clap_mangen` | generates man pages from your clap definition |
| github.com/inconshreveable/mousetrap | — | Windows double-click detection: rarely needed |
| go.yaml.in/yaml | `serde_norway`, `serde_yaml_ng` |  |
| github.com/stretchr/objx, github.com/davecgh/go-spew, github.com/pmezard/go-difflib, github.com/google/go-cmp, github.com/sergi/go-diff | `pretty_assertions`, `similar` | test helpers |
| golang.org/x/sys | `libc`, `rustix`, `nix`, `windows-sys` | std covers much of it |
| golang.org/x/text | `encoding_rs`, `unicode-normalization`, `icu` | pick by sub-package: encodings, normalization, or locale rules |
| golang.org/x/term | `crossterm`, `rpassword`, `console` | rpassword for ReadPassword; std::io::IsTerminal for IsTerminal |
| golang.org/x/net | `hyper`, `h2`, `html5ever`, `socket2` | pick by sub-package: http2, html, sockets |
| golang.org/x/net/html | `scraper`, `html5ever` |  |
| golang.org/x/oauth2 | `oauth2` | no automatic token refresh in the HTTP client |
| golang.org/x/image | `image` |  |
| golang.org/x/mod | `semver` | only the semver part: Go versions start with v; no go.mod parser |
| github.com/klauspost/compress | `flate2`, `zstd`, `snap`, `brotli` | no S2 codec here; compressed bytes differ from Go's |
| github.com/klauspost/cpuid | `raw-cpuid` | std::arch::is_x86_feature_detected! covers feature checks |
| github.com/klauspost/reedsolomon | `reed-solomon-simd` | its shards are not compatible with klauspost's: existing data cannot be repaired with it |
| github.com/cespare/xxhash, github.com/zeebo/xxh3 | `xxhash-rust`, `twox-hash` |  |
| github.com/mattn/go-isatty | `std::io::IsTerminal` | in the standard library |
| github.com/mattn/go-colorable, github.com/fatih/color, github.com/gookit/color, github.com/mgutz/ansi, github.com/charmbracelet/x/ansi | `owo-colors`, `anstream`, `anstyle`, `strip-ansi-escapes` | anstream handles NO_COLOR and Windows consoles |
| github.com/mattn/go-runewidth, github.com/rivo/uniseg | `unicode-width`, `unicode-segmentation` | widths of emoji and ambiguous characters can differ |
| github.com/mattn/go-sqlite3, modernc.org/sqlite | `rusqlite`, `sqlx` | the same file format |
| github.com/go-sql-driver/mysql | `sqlx`, `mysql_async` |  |
| github.com/microsoft/go-mssqldb | `tiberius` |  |
| github.com/coreos/go-systemd | `sd-notify`, `libsystemd`, `tracing-journald` |  |
| github.com/dustin/go-humanize | `humansize`, `num-format`, `jiff` | the wording differs from go-humanize |
| github.com/hashicorp/golang-lru, github.com/patrickmn/go-cache, github.com/jellydator/ttlcache, github.com/bluele/gcache | `moka`, `lru` | lru for a plain LRU; moka has TTL and is thread safe |
| github.com/miekg/dns | `hickory-proto`, `hickory-server` |  |
| github.com/quic-go/quic-go | `quinn`, `h3` | h3 (HTTP/3) is still 0.0.x |
| github.com/yuin/goldmark | `pulldown-cmark`, `comrak` | the HTML differs: compare the output on real documents |
| github.com/yuin/goldmark-emoji, github.com/kyokomi/emoji | `emojis` |  |
| github.com/yuin/gopher-lua | `mlua` | mlua binds the C Lua; gopher-lua is Lua 5.1 |
| go.etcd.io/bbolt, github.com/boltdb/bolt | `redb` | other file format: existing databases must be converted |
| github.com/syndtr/goleveldb | `rusty-leveldb`, `rocksdb` | rusty-leveldb keeps the LevelDB format |
| go.uber.org/automaxprocs | — | not needed: std::thread::available_parallelism reads cgroup limits |
| github.com/KimMachineGun/automemlimit | — | not needed: there is no garbage collector to limit |
| go.uber.org/atomic | `std::sync::atomic` |  |
| gopkg.in/natefinch/lumberjack.v2 | `file-rotate`, `tracing-appender` | file-rotate rotates by size; tracing-appender only by time |
| github.com/ProtonMail/go-crypto | `pgp`, `sequoia-openpgp` |  |
| github.com/atotto/clipboard | `arboard` |  |
| github.com/cenkalti/backoff | `backon` | the default delays and the time limit differ |
| github.com/felixge/fgprof, github.com/google/pprof | `pprof` | samples on-CPU time only, unlike fgprof |
| github.com/getkin/kin-openapi, github.com/pb33f/libopenapi | `openapiv3`, `oas3` | parsing only, no request validation; openapiv3 is for 3.0, oas3 for 3.1 |
| github.com/go-ldap/ldap | `ldap3` |  |
| github.com/hashicorp/go-version, github.com/coreos/go-semver, github.com/Masterminds/semver, github.com/blang/semver | `semver` | strict SemVer with Cargo's constraint syntax: a leading v and short versions are rejected |
| github.com/kballard/go-shellquote, github.com/google/shlex, github.com/mattn/go-shellwords | `shlex`, `shell-words` |  |
| github.com/mholt/archives, github.com/mholt/archiver | `zip`, `tar`, `flate2`, `sevenz-rust2` | no single API for all formats |
| github.com/ulikunitz/xz | `liblzma` |  |
| github.com/andybalholm/brotli | `brotli` |  |
| github.com/golang/snappy | `snap` |  |
| github.com/pierrec/lz4 | `lz4_flex` |  |
| github.com/mitchellh/go-homedir, github.com/adrg/xdg | `dirs`, `directories`, `xdg` |  |
| github.com/mitchellh/mapstructure, github.com/go-viper/mapstructure | `serde` | deserialize from a serde_json::Value or toml::Value; keys match by exact case |
| github.com/opencontainers/image-spec, github.com/opencontainers/go-digest, github.com/distribution/reference | `oci-spec`, `oci-client` |  |
| github.com/pkg/sftp | `russh-sftp`, `ssh2` |  |
| github.com/pkg/xattr | `xattr` |  |
| github.com/pkg/errors, github.com/go-errors/errors | `anyhow`, `thiserror` |  |
| github.com/pkg/browser, github.com/skratchdot/open-golang | `open`, `webbrowser` |  |
| github.com/shirou/gopsutil | `sysinfo` |  |
| github.com/spf13/afero | `vfs`, `tempfile` | often a trait of your own or a temporary directory is enough |
| go.opentelemetry.io/contrib | `opentelemetry-http`, `axum-tracing-opentelemetry`, `opentelemetry-otlp` | pick by sub-package; there is no automatic instrumentation of clients |
| go.opentelemetry.io/proto/otlp | `opentelemetry-proto` |  |
| google.golang.org/api | `google-drive3`, `google-cloud-auth` | one generated crate per API (google-drive3 is Drive); Google Cloud services have official google-cloud-* crates |
| cloud.google.com/go/storage, cloud.google.com/go/pubsub, cloud.google.com/go/auth, cloud.google.com/go/compute/metadata | `google-cloud-storage`, `google-cloud-pubsub`, `google-cloud-auth` | official Google Cloud client libraries |
| github.com/Azure/azure-sdk-for-go/sdk/azcore, github.com/Azure/azure-sdk-for-go/sdk/azidentity, github.com/Azure/azure-sdk-for-go/sdk/storage/azblob | `azure_core`, `azure_identity`, `azure_storage_blob` | official Azure SDK for Rust |
| gocloud.dev | `object_store` | blob storage only |
| github.com/minio/minio-go | `minio`, `aws-sdk-s3`, `object_store` |  |
| github.com/gabriel-vasile/mimetype, github.com/h2non/filetype | `infer`, `tree_magic_mini` | infer knows fewer types |
| github.com/gin-contrib/cors, github.com/rs/cors, github.com/go-chi/cors, github.com/gin-contrib/gzip, github.com/NYTimes/gziphandler, github.com/gorilla/handlers | `tower-http` | CORS, compression and request logs as layers |
| github.com/gorilla/sessions | `tower-sessions` | existing session cookies are not read |
| github.com/gorilla/feeds | `rss`, `atom_syndication` |  |
| github.com/gobwas/glob, github.com/bmatcuk/doublestar | `globset` | check how * treats / (literal_separator is off by default) |
| github.com/huandu/xstrings | `heck` | case conversions only |
| github.com/joho/godotenv | `dotenvy` |  |
| github.com/lucasb-eyer/go-colorful | `palette` |  |
| github.com/microcosm-cc/bluemonday | `ammonia` | other allow lists: review the policy |
| github.com/moby/moby, github.com/docker/docker | `bollard` |  |
| github.com/olekukonko/tablewriter | `comfy-table`, `tabled` |  |
| github.com/pires/go-proxyproto | `ppp` | parses the header; you wire it to the listener |
| github.com/pquerna/otp | `totp-rs` |  |
| github.com/puzpuzpuz/xsync | `dashmap` |  |
| github.com/rabbitmq/amqp091-go | `lapin` |  |
| github.com/rcrowley/go-metrics | `metrics` |  |
| github.com/samber/lo | `itertools` | std iterators cover most of it |
| github.com/tetratelabs/wazero | `wasmtime`, `wasmi` |  |
| github.com/wk8/go-ordered-map, github.com/emirpasic/gods | `indexmap`, `std::collections` |  |
| goftp.io/server | `libunftp` |  |
| github.com/jlaffaye/ftp | `suppaftp` |  |
| k8s.io/api, k8s.io/apimachinery | `k8s-openapi`, `kube` |  |
| mvdan.cc/xurls | `linkify` | finds URLs with a scheme by default |
| github.com/alecthomas/chroma | `syntect` | other themes and lexers |
| github.com/charmbracelet/huh, charm.land/huh, github.com/AlecAivazis/survey, github.com/manifoldco/promptui | `inquire`, `dialoguer` |  |
| github.com/charmbracelet/glamour, charm.land/glamour | `termimad` |  |
| github.com/briandowns/spinner, github.com/cheggaaa/pb, github.com/schollz/progressbar | `indicatif` |  |
| github.com/creack/pty | `portable-pty` |  |
| github.com/caddyserver/certmagic, github.com/mholt/acmez, github.com/go-acme/lego | `rustls-acme`, `instant-acme` | not as complete as certmagic: fewer challenges, no DNS providers |
| github.com/google/cel-go, cel.dev/cel-go | `cel` | fewer extensions than cel-go: check the ones you use, and what you rely on its type checker for |
| bazil.org/fuse, github.com/hanwen/go-fuse | `fuser` |  |
| github.com/Microsoft/go-winio | `tokio`, `windows-sys` | tokio::net::windows has named pipes |
| github.com/PuerkitoBio/goquery | `scraper` |  |
| github.com/JohannesKaufmann/html-to-markdown | `htmd` | the Markdown differs |
| github.com/agnivade/levenshtein | `strsim` |  |
| github.com/dlclark/regexp2 | `fancy-regex` | not all .NET syntax |
| github.com/alecthomas/participle | `pest`, `chumsky` |  |
| github.com/beevik/ntp | `rsntp` |  |
| github.com/blevesearch/bleve | `tantivy` | other index format: index again |
| github.com/bradfitz/gomemcache | `memcache` |  |
| github.com/disintegration/imaging | `image`, `fast_image_resize` | other resize filters: pixels differ |
| github.com/eclipse/paho.mqtt.golang | `rumqttc` |  |
| github.com/elastic/go-elasticsearch | `elasticsearch` | the official crate is still an alpha |
| github.com/emersion/go-imap | `async-imap` |  |
| github.com/wneessen/go-mail, gopkg.in/gomail.v2 | `lettre` |  |
| github.com/jhillyerd/enmime | `mail-parser` |  |
| github.com/robfig/cron, github.com/go-co-op/gocron | `tokio-cron-scheduler`, `croner` | tokio-cron-scheduler wants a seconds field first; croner takes the 5 fields of robfig/cron v3 |
| github.com/go-git/go-git | `gix`, `git2` | git2 binds libgit2 |
| github.com/go-jose/go-jose | `josekit`, `jsonwebtoken` | josekit binds OpenSSL |
| github.com/go-playground/validator | `validator`, `garde` | rules are attributes, with other names than the Go tags |
| github.com/go-webauthn/webauthn | `webauthn-rs` |  |
| github.com/go-zookeeper/zk | `zookeeper-client` |  |
| go.etcd.io/etcd/client | `etcd-client` |  |
| github.com/gofrs/flock | `fs4`, `fd-lock` |  |
| github.com/google/go-github | `octocrab` |  |
| github.com/hashicorp/go-retryablehttp | `reqwest-retry`, `reqwest-middleware` |  |
| github.com/kardianos/service | `service-manager`, `windows-service` |  |
| github.com/oklog/ulid | `ulid` |  |
| github.com/oklog/run | `tokio` | tokio::task::JoinSet and a CancellationToken |
| github.com/influxdata/influxdb-client-go | `influxdb` |  |
| github.com/testcontainers/testcontainers-go | `testcontainers` |  |
| github.com/vektah/gqlparser, github.com/99designs/gqlgen | `async-graphql`, `async-graphql-parser` | code first: no code generated from the schema |
| github.com/oschwald/geoip2-golang, github.com/oschwald/maxminddb-golang | `maxminddb` |  |
| github.com/google/gopacket, github.com/gopacket/gopacket | `etherparse`, `pcap` |  |
| github.com/mdlayher/netlink | `neli`, `rtnetlink` |  |
| gopkg.in/ini.v1 | `rust-ini` |  |
| howett.net/plist | `plist` |  |
| xorm.io/xorm, xorm.io/builder | `sea-orm`, `sqlx` |  |
| github.com/santhosh-tekuri/jsonschema | `jsonschema`, `boon` |  |
| github.com/sahilm/fuzzy | `nucleo-matcher` | the ranking differs |
| github.com/edsrzf/mmap-go | `memmap2` |  |
| github.com/editorconfig/editorconfig-core-go | `ec4rs` |  |
| github.com/armon/go-socks5 | `fast-socks5` |  |
| github.com/tinylib/msgp, github.com/vmihailenco/msgpack | `rmp-serde` | structs are written as arrays by default; Go encoders write maps (use to_vec_named) |
| github.com/zalando/go-keyring | `keyring` |  |
| filippo.io/edwards25519 | `curve25519-dalek` |  |
| github.com/zeebo/blake3 | `blake3` |  |

## Java / Kotlin (Maven, Gradle)

| Original | Rust | Notes |
|---|---|---|
| spring-boot-starter-web, spring-webmvc, spring-boot-starter-webflux, spring-boot, quarkus-resteasy, micronaut-http-server, jakarta.servlet-api, javax.servlet-api, javalin, ktor-server-core, ktor-server-netty, spark-core | `axum`, `actix-web` | no DI container needed: pass state explicitly (axum State) |
| jackson-databind, jackson-core, gson, moshi, kotlinx-serialization-json | `serde`, `serde_json` |  |
| hibernate-core, spring-boot-starter-data-jpa, jakarta.persistence-api, mybatis, jooq, exposed-core, postgresql, mysql-connector-java, mysql-connector-j | `sqlx`, `diesel`, `sea-orm` |  |
| org.eclipse.jgit | `gix`, `git2` | git2 binds libgit2 |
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
| curl, libcurl, cpr, coeurl | `reqwest`, `ureq`, `curl` | curl crate if you must keep libcurl behaviour |
| openssl, libssl, libcrypto, boringssl, mbedtls, wolfssl, gnutls | `rustls`, `ring`, `aws-lc-rs`, `openssl` | rustls for TLS; openssl crate only when you need exact OpenSSL behaviour |
| zlib, libz, miniz, zlib-ng, zlibng | `flate2`, `zlib-rs` | flate2 defaults to a pure-Rust backend |
| bzlib, bzip2 | `bzip2` |  |
| lz4, liblz4 | `lz4_flex` |  |
| zstd, libzstd | `zstd` |  |
| lzma, liblzma, xz | `xz2`, `lzma-rs` |  |
| sqlite3, sqlite, unofficial-sqlite3 | `rusqlite` | bundled feature compiles SQLite for you |
| pthread, threads, openmp, omp, tbb, pthreads, pthreads4w | `std::thread`, `rayon`, `crossbeam` | rayon replaces OpenMP parallel-for; std::thread::scope for structured threads |
| libuv, uv, libevent, event2, asio, boost/asio, libev, libevent_core, libevent_pthreads, libevent_openssl, libevent_windows | `tokio`, `mio` |  |
| boost | `std`, `itertools`, `petgraph`, `tokio` | map per Boost library: asio->tokio, graph->petgraph, program_options->clap, filesystem->std::fs |
| boost/program_options, getopt, argp, cxxopts, cli, cli11, gflags, argparse, boost-program-options | `clap` |  |
| boost/filesystem | `std::fs`, `std::path`, `walkdir` |  |
| boost/graph | `petgraph` |  |
| nlohmann, nlohmann_json, rapidjson, cjson, jansson, json-c, simdjson, jsoncpp, json | `serde_json`, `simd-json`, `sonic-rs` |  |
| yaml-cpp, yaml, libyaml, ryml, fyaml, libfyaml | `serde_norway`, `serde_yaml_ng` |  |
| libxml, libxml2, tinyxml2, pugixml, expat, rapidxml, xerces, libxml-2.0 | `quick-xml`, `roxmltree`, `xml-rs` |  |
| fmt, spdlog, glog, log4cxx, log4cplus, plog, loguru, syslog | `tracing`, `log`, `format! (std)` | fmt's syntax inspired Rust's format! – it's built in |
| gtest, googletest, catch, catch2, doctest, check, cmocka, unity, cunit, boost/test, cppunit | `built-in #[test]`, `rstest`, `insta` | keep the old suite as the parity oracle while porting |
| gmock, fff, trompeloeil, fakeit | `mockall` |  |
| google/protobuf, protobuf, protobuf-c, nanopb | `prost`, `protobuf` |  |
| grpc, grpcpp, grpc++ | `tonic` |  |
| png, libpng, jpeglib, libjpeg, jpeg, turbojpeg, stb, stb_image, stb_image_write, tiff, tiffio, webp, gif_lib, libjpeg-turbo, libtiff-4, libwebp | `image`, `png`, `zune-jpeg` |  |
| libavcodec, libavformat, libavutil, libswscale, ffmpeg, libavdevice, libavfilter, libswresample | `ffmpeg-next`, `symphonia` | ffmpeg-next binds FFmpeg; symphonia is pure-Rust audio decoding |
| sdl, sdl2, sdl3 | `sdl2`, `sdl3`, `winit`, `macroquad` |  |
| gl, glew, glad, glfw, glfw3, opengl, glut, freeglut, gles2, gles3, glesv2 | `glow`, `glutin`, `winit`, `wgpu` | wgpu if you can leave raw OpenGL behind |
| vulkan, volk | `ash`, `vulkano`, `wgpu` |  |
| qt, qt5, qt6, qtcore, qtgui, qtwidgets, qtquick, qtqml, qtnetwork, qapplication, qwidget, qobject, qstring, qcoreapplication, qmainwindow, qtbase, qttools, qtsvg, qtdeclarative, qtimageformats, qttranslations, qt5dbus, qt6dbus | `cxx-qt`, `slint` | keep Qt and bridge with CXX-Qt, or rewrite the UI in slint |
| gtk, gtk3, gtk4, glib, gio, gtk+-3.0, gtkmm-3.0, gtkmm-4.0, glib-2.0, glib2, gio-2.0, gio-unix-2.0, gobject-2.0, gthread2, gmodule2, glibmm-2.4, glibmm-2.68, giomm-2.4, giomm-2.68 | `gtk4`, `glib`, `gio` | gtk-rs bindings |
| imgui, dear-imgui | `egui`, `imgui` |  |
| eigen, eigen3, blas, cblas, lapack, lapacke, armadillo, openblas, mkl | `nalgebra`, `faer`, `ndarray` |  |
| fftw, fftw3, kissfft | `rustfft`, `realfft` |  |
| regex, pcre, pcre2, re2, boost/regex, oniguruma, boost-regex, libpcre, libpcre2-8, pcre2-8 | `regex`, `fancy-regex`, `pcre2` |  |
| readline, editline, linenoise, libedit, replxx | `rustyline`, `reedline` |  |
| ncurses, curses, ncursesw, notcurses, ftxui | `ratatui`, `crossterm` |  |
| sodium, libsodium, nacl | `dryoc`, `chacha20poly1305`, `x25519-dalek`, `ed25519-dalek` | RustCrypto crates per primitive, or dryoc for a libsodium-like API |
| git2, libgit2 | `gix`, `git2` | gix (gitoxide) is pure Rust; git2 binds libgit2 |
| libssh, libssh2 | `russh`, `ssh2` |  |
| hiredis, redis-plus-plus | `redis` |  |
| libpq, libpq-fe, pqxx, libpqxx, postgresql | `tokio-postgres`, `postgres`, `sqlx` |  |
| mysql, mysqlclient, mariadb | `mysql`, `mysql_async`, `sqlx` |  |
| libusb, libusb-1.0, hidapi, hidapi-hidraw, hidapi-libusb | `nusb`, `rusb`, `hidapi` | nusb is pure Rust |
| pcap, libpcap | `pcap`, `pnet` |  |
| lua, lauxlib, lualib, luajit | `mlua` |  |
| jemalloc, mimalloc, tcmalloc, gperftools, libtcmalloc_minimal, tcmalloc_minimal | `tikv-jemallocator`, `mimalloc` |  |
| archive, libarchive, minizip, libzip, archive_entry, minizipng, minizip-ng | `zip`, `tar`, `compress-tools` |  |
| iconv, uchardet | `encoding_rs`, `chardetng` |  |
| unicode, icu, icu-uc, icu-i18n | `icu` | ICU4X |
| uuid, libuuid | `uuid` |  |
| uthash, khash, klib, glib-hash, sys/queue | `std::collections` | HashMap, BTreeMap, Vec, VecDeque; intrusive lists become Vec/indices |
| cairo, skia, agg | `tiny-skia`, `vello`, `cairo-rs` |  |
| freetype, freetype2, ft2build, harfbuzz, hb, fontconfig | `swash`, `harfrust`, `fontdb`, `cosmic-text` |  |
| portaudio, alsa, pulseaudio, jack, openal, miniaudio, libpulse, libpulse-simple, libasound | `cpal`, `rodio` |  |
| zeromq, zmq, nanomsg, nng, libzmq | `zeromq`, `zmq` |  |
| mosquitto, paho-mqtt, pahomqttcpp | `rumqttc` |  |
| libmodbus, modbus | `tokio-modbus` |  |
| freertos, zephyr, cmsis, hal, stm32, arduino | `embassy-executor`, `embedded-hal`, `rtic` | see the embedded Rust book; check your chip's HAL crate |
| llvm, clang | `inkwell`, `cranelift` |  |
| gettext, intl, libintl | `gettext-rs`, `fluent` | gettext-rs binds GNU gettext and reads the same .mo files; fluent is pure Rust with its own format, so translations must be converted |
| x11, xcb, x11-xcb, xi, xext, xfixes, xrandr, xv, xpresent, xscrnsaver, libxi, libxtst, xtst, xcb-ewmh, xcb-icccm | `x11rb` | pure Rust X11 protocol client with its extensions as features; it follows XCB, so Xlib code is rewritten rather than translated |
| wayland, wayland-client, wayland-cursor, wayland-egl, wayland-server, wayland-protocols, wayland-scanner | `wayland-client`, `wayland-server`, `wayland-protocols` | pure Rust protocol by default; the system feature uses libwayland, for when C code shares the connection |
| wlroots, wlroots-0.21 | `smithay` | a compositor library in Rust, not bindings to wlroots: the compositor is redesigned around it |
| xkbcommon, libxkbcommon | `xkbcommon` | binds libxkbcommon |
| libdrm, xf86drm, xf86drmmode | `drm` | talks to the kernel by ioctl, without libdrm |
| gbm | `gbm` | binds libgbm |
| egl | `khronos-egl`, `glutin` | both use the system's EGL |
| libinput | `input` | binds libinput |
| libevdev | `evdev` | pure Rust, reads the kernel interface itself |
| udev, libudev | `udev` | binds libudev |
| systemd, libsystemd | `libsystemd`, `sd-notify`, `zbus` | libsystemd and sd-notify are pure Rust (notify, journal, socket activation); sd-bus calls become zbus |
| dbus, dbus1, dbus-1 | `zbus` | pure Rust D-Bus, without libdbus |
| libsecret, libsecret-1 | `secret-service`, `keyring` | secret-service speaks the same D-Bus API; keyring also covers macOS and Windows |
| qtkeychain, qt6keychain, qt5keychain | `keyring` | items saved by QtKeychain may use other service and account names: check that the port still finds them |
| qhotkey | `global-hotkey` | on Linux it works on X11 only |
| pipewire, libpipewire-0.3 | `pipewire` | binds libpipewire |
| netlink, linux/netlink, nl, libnl-3.0, libnl-genl-3.0 | `neli`, `rtnetlink` | pure Rust netlink; rtnetlink for routes and links |
| sys/capability, cap, libcap-ng | `caps` | pure Rust, without libcap |
| sys/epoll, sys/event | `mio`, `tokio` | mio wraps epoll and kqueue; its events are edge-triggered, so a loop that relies on level-triggered epoll must drain each source |
| sys/inotify | `inotify`, `notify` | inotify for the same Linux events; notify is portable and reports its own event kinds |
| security/pam_appl, pam | `pam`, `nonstick` | both link libpam and are little used: review before trusting them with logins |
| selinux | `selinux` | binds libselinux |
| dl, dlfcn-win32 | `libloading` |  |
| elf, libelf | `object`, `goblin` | pure Rust; no libelf-style in-place editing of a file |
| libunwind | `backtrace`, `unwinding` | backtrace covers printing a stack trace; unwinding replaces the unwinder itself |
| sensors | `lm-sensors` | binds libsensors |
| usdt | `usdt` | probe definitions are declared again for the crate |
| valgrind | `crabgrind` | client requests only; built without the Valgrind headers, a request panics |
| corefoundation | `core-foundation`, `objc2-core-foundation` | bindings to the macOS framework |
| iokit | `objc2-io-kit` | bindings to the macOS framework |
| appkit, cocoa | `objc2-app-kit` | bindings to the macOS framework |
| jni | `jni` | binds the JVM's native interface |
| gcrypt, libgcrypt, nettle | `sha2`, `aes-gcm`, `ed25519-dalek` | RustCrypto crates, one per primitive: list the ciphers and modes in use first, not all have a crate |
| botan, botan-2, botan-3 | `botan` | binds the Botan library |
| argon2, libargon2 | `argon2` | pure Rust; pass the same variant and parameters, its defaults are not those of the calling code |
| gmp, gmpxx | `rug`, `num-bigint` | rug binds GMP; num-bigint is pure Rust and covers integers only |
| krb5, kerberos, gssapi | `cross-krb5`, `libgssapi` | both call the system's GSSAPI (SSPI on Windows) |
| pcsc, pcsclite, libpcsclite | `pcsc` | binds the system's PC/SC library |
| cares, c-ares, ares, unbound | `hickory-resolver`, `c-ares` | hickory-resolver is pure Rust; DNSSEC validation is a feature to turn on; c-ares binds the C library |
| nghttp2 | `h2`, `hyper` | pure Rust HTTP/2 |
| nghttp3 | `h3` | h3 is still 0.0.x: expect gaps and API changes |
| libwebsockets | `tokio-tungstenite` | WebSocket only: libwebsockets' HTTP server part becomes hyper or axum |
| libmicrohttpd, httplib | `tiny_http`, `hyper` |  |
| brotli | `brotli` | pure Rust |
| snappy | `snap` | pure Rust, raw and framed formats |
| xxhash | `xxhash-rust`, `twox-hash` | pure Rust |
| lzo, lzo2 | `lzokay` | pure Rust LZO1X only; the compressed bytes may differ from liblzo2's |
| libdeflate | `libdeflater`, `flate2` | libdeflater binds libdeflate |
| maxminddb | `maxminddb` | pure Rust, reads .mmdb files |
| lmdb, liblmdb, lmdbxx | `heed` | binds LMDB, so existing databases stay readable |
| capnproto, capnp | `capnp` | pure Rust runtime; code generation still needs the capnp tool; check the RPC features you use |
| utf8proc | `unicode-normalization`, `unicode-segmentation`, `unicode-width` | widths and boundaries follow each crate's Unicode version, which can differ from utf8proc's |
| unibilium, terminfo | `terminfo` | pure Rust reader of the terminfo database |
| treesitter, tree-sitter | `tree-sitter` | the official crate compiles the C runtime; grammars are reused |
| wasmtime | `wasmtime` | written in Rust: use its native API instead of the C one |
| mujs, quickjs, duktape | `rquickjs`, `boa_engine` | rquickjs binds QuickJS; boa_engine is pure Rust; scripts that rely on engine-specific behaviour need retesting |
| v8 | `v8` | binds V8 and downloads a prebuilt library by default |
| sol2 | `mlua` |  |
| cmark | `pulldown-cmark`, `comrak` | pure Rust; comrak also does the GitHub extensions; compare the HTML |
| magic_enum | `strum` | derive macros on the enum |
| tl-expected, tl/expected | `std::result` | Result and the ? operator |
| gperf | `phf` | perfect hash tables built by a macro or build.rs |
| flex, lex | `logos` | the rules are written again as derive attributes |
| bison | `lalrpop` | LR(1) by default: a grammar with precedence declarations or GLR has to be reworked |
| sentry | `sentry` | official SDK |
| sparkle, winsparkle | `self_update` | not the same update feed or signature format as Sparkle: installed copies need a path to move over |
| qrencode, libqrencode | `qrcode` | pure Rust; the chosen version and mask may differ, so compare decoded text, not pixels |
| pango, pangocairo, pangoft2 | `pango`, `cosmic-text` | pango binds the C library; cosmic-text is pure Rust and lays text out differently |
| gdk-pixbuf, gdk-pixbuf-2.0 | `gdk-pixbuf`, `image` | gdk-pixbuf binds the C library |
| pixman, pixman-1 | `pixman`, `tiny-skia` | pixman binds the C library; tiny-skia is pure Rust with another API and other rounding |
| lcms2 | `lcms2`, `moxcms` | lcms2 binds Little CMS; moxcms is pure Rust |
| nanosvg | `usvg`, `resvg` | pure Rust; usvg parses, resvg renders |
| yoga | `taffy` | pure Rust flexbox and grid; check layouts, defaults differ from Yoga's |
| sixel, libsixel | `icy_sixel` | pure Rust |
| shaderc | `shaderc`, `naga` | shaderc binds the C++ library; naga is pure Rust and takes less GLSL |
| spirv-cross, spirv-cross-c-shared | `spirv-cross2`, `naga` | spirv-cross2 binds SPIRV-Cross |
| gstreamer, gstreamer-1.0, gstreamer-gl-1.0, gstreamer-sdp-1.0, gstreamer-webrtc-1.0, gstreamer-d3d11-1.0, gst | `gstreamer` | bindings to GStreamer; the gl, sdp and webrtc parts are separate crates (gstreamer-gl, ...) |
| va, libva, libva-drm, libva-x11, libva-wayland, libva-win32 | `cros-libva` | binds libva; still 0.0.x and made for ChromeOS |
| libdatachannel | `webrtc`, `str0m`, `datachannel` | webrtc and str0m are pure Rust; datachannel binds libdatachannel |
| opus, opusfile | `opus` | binds libopus; reading .opus files also needs the ogg crate |
| ogg, vorbis, vorbisfile, flac, mad | `symphonia`, `ogg` | pure Rust, decoding and demuxing only: encoders need another crate |
| mp3lame, lame | `mp3lame-encoder` | binds LAME |
| fdkaac, libfdk, fdk-aac | `fdk-aac` | binds libfdk-aac, with its licence terms |
| sndfile | `symphonia`, `hound` | symphonia reads many formats; hound reads and writes WAV only |
| taglib, id3tag | `lofty`, `id3` | pure Rust; how tags are written can differ, compare the files |
| rubberband | `rubberband` | binds Rubber Band, with its licence terms |
| soundtouch | `soundtouch` | binds SoundTouch |
| speexdsp, speex | `rubato` | resampling only, in pure Rust: no echo cancellation or noise suppression |
| ebur128 | `ebur128` | Rust port of libebur128 |
| chromaprint | `rusty-chromaprint` | pure Rust port: check fingerprints against those already stored |
| portmidi | `midir` |  |
| lilv | `lilv` | binds liblilv; little used |
| qhull | `qhull` | binds Qhull |
| clipper2, polyclipping | `i_overlay`, `geo` | pure Rust 2D boolean operations; offsetting and rounding differ from Clipper |
| manifold | `manifold3d` | binds the Manifold library |
| lib3mf | `threemf` | pure Rust, a small part of what lib3mf reads and writes |
| opencascade | `opencascade`, `truck-modeling` | opencascade binds part of the C++ kernel; truck is pure Rust and far less complete |
| wxwidgets, wx | `wxdragon` | binds wxWidgets; young |
| olm | `vodozemac` | pure Rust; it can import libolm's pickled sessions |
| mtxclient, matrixclient | `matrix-sdk` |  |
| blurhash | `blurhash` | pure Rust |
| aspell, enchant, enchant-2, hunspell | `spellbook`, `zspell` | pure Rust, Hunspell dictionaries only: aspell's are another format and suggestions differ |
| appindicator, ayatana-appindicator, appindicator3-0.1, ayatana-appindicator3-0.1, libappindicator | `tray-icon`, `ksni` | ksni is pure Rust and speaks StatusNotifierItem on Linux; tray-icon also covers Windows and macOS |
| bluez, libbluetooth, bluetooth | `bluer` | Linux only, talks to BlueZ |
| libv4l2, v4l2, linux/videodev2 | `v4l` | Video4Linux; libv4l2's format conversion needs the libv4l feature |
| cpuinfo | `raw-cpuid`, `std::arch` | raw-cpuid is x86 only; std::arch has feature detection macros, not cache or core topology |
| coreservices | `objc2-core-services` | bindings to the macOS framework |
| double-conversion, doubleconversion | `ryu` | shortest round-trip form only, and the text differs from double-conversion's: compare outputs |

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

