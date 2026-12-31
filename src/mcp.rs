//! `cargo riir mcp`: a [Model Context Protocol](https://modelcontextprotocol.io) server on stdio.
//!
//! Agents call `scan`, `plan`, `crates`, `status` and `audit` as tools and get JSON (or the plan's
//! Markdown) back. `diff` always runs the `./riir.toml` contract, is only offered when the server
//! starts with `--allow-diff`, and takes no commands or inputs from the agent. Nothing here opens
//! a socket: one JSON-RPC message per line on stdin, one reply per line on stdout, logs on stderr.
//!
//! Long results come in pages: past `--max-output` bytes the text ends with a note giving the
//! `offset` to ask for next.
//!
//! Both eras of the protocol are served: clients that open with `initialize`, and those of revision
//! 2026-07-28, which has no handshake and names its version in the `_meta` of every request.

use crate::contract::{self, Overrides};
use crate::cratemap::{self, ECOSYSTEMS};
use crate::plan::{self, PlanOptions};
use crate::scan::{self, ScanOptions};
use crate::{audit, diff, status};
use anyhow::{Context, Result, bail};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};
use std::collections::VecDeque;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

/// The revision without a handshake: every request says which version it speaks.
pub const STATELESS_VERSION: &str = "2026-07-28";

/// Protocol revisions this server speaks after `initialize`, newest first.
pub const PROTOCOL_VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// Default cap on the text of one tool result, in bytes (about 12k tokens).
pub const DEFAULT_MAX_OUTPUT: usize = 40_000;

/// The smallest page `--max-output` allows, so a page always makes progress.
pub const MIN_MAX_OUTPUT: usize = 1_000;

/// Paged outputs kept so a later `offset` request can be served without running the tool again.
const CACHE_ENTRIES: usize = 8;

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;
const UNSUPPORTED_VERSION: i64 = -32022;

const META_VERSION: &str = "io.modelcontextprotocol/protocolVersion";
const META_CAPABILITIES: &str = "io.modelcontextprotocol/clientCapabilities";

const INSTRUCTIONS: &str = "cargo riir helps decide whether and how to migrate a codebase to Rust. \
Start with `scan` (verdict, languages, dependencies, leaf-first targets), then `plan` for the \
migration waves and `crates` for Rust equivalents of libraries. On a Rust port, `audit` grades \
unsafe/unwrap/clone smells and `status` shows parity over time. Paths are relative to the \
server's working directory. Everything runs locally, without network access.";

#[derive(Debug, Clone)]
pub struct ServerOptions {
    /// Offer the `diff` tool, which runs the commands of the parity contract.
    pub allow_diff: bool,
    /// Bytes of text per tool result before it is split into pages.
    pub max_output: usize,
}

impl Default for ServerOptions {
    fn default() -> Self {
        ServerOptions {
            allow_diff: false,
            max_output: DEFAULT_MAX_OUTPUT,
        }
    }
}

/// Serve until stdin closes.
pub fn serve(opts: ServerOptions, mut input: impl BufRead, mut output: impl Write) -> Result<()> {
    let mut server = Server::new(opts);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        if input
            .read_until(b'\n', &mut buf)
            .context("cannot read stdin")?
            == 0
        {
            return Ok(());
        }
        let reply = match std::str::from_utf8(&buf) {
            Ok(line) if line.trim().is_empty() => continue,
            Ok(line) => server.handle_line(line),
            Err(_) => Some(error(Value::Null, PARSE_ERROR, "the message is not UTF-8").to_string()),
        };
        if let Some(reply) = reply {
            writeln!(output, "{reply}")?;
            output.flush()?;
        }
    }
}

struct RpcError {
    code: i64,
    message: String,
}

impl RpcError {
    fn new(code: i64, message: impl Into<String>) -> Self {
        RpcError {
            code,
            message: message.into(),
        }
    }
}

fn error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

#[derive(Clone)]
/// What a tool produced, before it is turned into an MCP result.
enum Output {
    Json(Value),
    Text(String),
}

struct CachedOutput {
    name: String,
    args: Value,
    out: Output,
}

pub struct Server {
    opts: ServerOptions,
    /// Negotiated in `initialize`. Structured results need 2025-06-18 or later.
    protocol: &'static str,
    /// Large outputs whose later pages must not re-run the tool (especially `diff --record`).
    cache: VecDeque<CachedOutput>,
}

impl Server {
    pub fn new(opts: ServerOptions) -> Self {
        Server {
            opts,
            protocol: PROTOCOL_VERSIONS[0],
            cache: VecDeque::new(),
        }
    }

    /// Answer one line: a message or a batch. `None` when there is nothing to send back.
    pub fn handle_line(&mut self, line: &str) -> Option<String> {
        let msg: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(e) => return Some(error(Value::Null, PARSE_ERROR, &e.to_string()).to_string()),
        };
        let reply = match msg {
            Value::Array(batch) if batch.is_empty() => {
                Some(error(Value::Null, INVALID_REQUEST, "empty batch"))
            }
            Value::Array(batch) => {
                let replies: Vec<Value> =
                    batch.into_iter().filter_map(|m| self.handle(m)).collect();
                (!replies.is_empty()).then_some(Value::Array(replies))
            }
            m => self.handle(m),
        };
        reply.map(|r| r.to_string())
    }

    fn handle(&mut self, msg: Value) -> Option<Value> {
        let Value::Object(obj) = msg else {
            return Some(error(
                Value::Null,
                INVALID_REQUEST,
                "expected a JSON-RPC object",
            ));
        };
        let id = obj.get("id").cloned();
        let Some(method) = obj.get("method").and_then(Value::as_str) else {
            // A response: this server sends no requests, so there is nothing to match it to.
            if obj.contains_key("result") || obj.contains_key("error") {
                return None;
            }
            return Some(error(
                id.unwrap_or(Value::Null),
                INVALID_REQUEST,
                "no method",
            ));
        };
        // Notifications (initialized, cancelled, roots changed…) need no answer.
        let id = id?;
        if !(id.is_string() || id.is_number()) {
            return Some(error(
                Value::Null,
                INVALID_REQUEST,
                "id must be a string or a number",
            ));
        }
        if obj.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
            return Some(error(id, INVALID_REQUEST, "jsonrpc must be \"2.0\""));
        }
        let params = obj.get("params").cloned().unwrap_or(Value::Null);
        let meta = params.get("_meta");
        let reply = match meta.and_then(|m| m.get(META_VERSION)) {
            // A version of the handshake era in `_meta` changes nothing: it is served as before.
            Some(v) if !PROTOCOL_VERSIONS.iter().any(|p| v == p) => {
                if v != STATELESS_VERSION {
                    return Some(unsupported_version(id, v));
                }
                if !meta.is_some_and(|m| m[META_CAPABILITIES].is_object()) {
                    return Some(error(
                        id,
                        INVALID_PARAMS,
                        &format!("_meta needs the object {META_CAPABILITIES}"),
                    ));
                }
                self.stateless(method, params)
            }
            _ if method == "server/discover" => Err(RpcError::new(
                INVALID_PARAMS,
                format!("server/discover needs _meta with {META_VERSION} and {META_CAPABILITIES}"),
            )),
            _ => self.dispatch(method, params),
        };
        Some(match reply {
            Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
            Err(e) => error(id, e.code, &e.message),
        })
    }

    /// A request of the revision without a handshake. It neither needs nor changes what an
    /// `initialize` negotiated.
    fn stateless(&mut self, method: &str, params: Value) -> Result<Value, RpcError> {
        let negotiated = std::mem::replace(&mut self.protocol, STATELESS_VERSION);
        let result = match method {
            "server/discover" => Ok(json!({
                "supportedVersions": supported_versions(),
                "capabilities": { "tools": {} },
                "instructions": INSTRUCTIONS,
            })),
            "tools/list" | "tools/call" => self.dispatch(method, params),
            // `initialize` and `ping` are gone in this revision.
            _ => Err(method_not_found(method)),
        };
        self.protocol = negotiated;
        let mut result = result?;
        result["resultType"] = json!("complete");
        result["_meta"] = json!({ "io.modelcontextprotocol/serverInfo": server_info() });
        if method != "tools/call" {
            // The next start of the server may offer other tools, so nothing is promised.
            result["ttlMs"] = json!(0);
            result["cacheScope"] = json!("private");
        }
        Ok(result)
    }

    fn dispatch(&mut self, method: &str, params: Value) -> Result<Value, RpcError> {
        match method {
            "initialize" => Ok(self.initialize(&params)),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": self.tools() })),
            "tools/call" => self.call(params),
            _ => Err(method_not_found(method)),
        }
    }

    fn initialize(&mut self, params: &Value) -> Value {
        let asked = params.get("protocolVersion").and_then(Value::as_str);
        self.protocol = PROTOCOL_VERSIONS
            .iter()
            .find(|v| Some(**v) == asked)
            .copied()
            .unwrap_or(PROTOCOL_VERSIONS[0]);
        json!({
            "protocolVersion": self.protocol,
            "capabilities": { "tools": { "listChanged": false } },
            "serverInfo": server_info(),
            "instructions": INSTRUCTIONS,
        })
    }

    /// `structuredContent` arrived in the 2025-06-18 revision; older clients get text only.
    fn structured(&self) -> bool {
        self.protocol >= "2025-06-18"
    }

    fn tools(&self) -> Vec<Value> {
        let path = |what: &str| {
            json!({
                "type": "string",
                "default": ".",
                "description": format!("{what} Relative paths start at the server's working directory."),
            })
        };
        let all_dirs = json!({
            "type": "boolean",
            "default": false,
            "description": "Also count vendored and generated code (node_modules, vendor, build, dist…), copied libraries in deps/, documentation, examples and the scripts and tests that only serve the crates of a port in progress.",
        });
        let ecosystems: Vec<&str> = ECOSYSTEMS.iter().map(|(e, _)| *e).collect();
        let mut tools = vec![
            tool(
                "scan",
                "Scan a codebase",
                "Inventory a codebase: languages, dependencies with their Rust equivalents, \
                 leaf-first units and a go/no-go verdict with a crab score. A unit with certain=false has \
                 imports nobody could follow (listed in unresolved): check it before you port it. Start here.",
                json!({
                    "path": path("Project root."),
                    "profile": { "type": "string",
                                 "description": "A profile of the original (`file,function,seconds` rows, or collapsed stacks): adds where the time goes and the most a port of each module could speed the program up." },
                    "all_dirs": all_dirs,
                    "top": { "type": "integer", "minimum": 0, "default": 8,
                             "description": "How many first targets (unit ids, plan order) to list." },
                    "max_units": { "type": "integer", "minimum": 0,
                                   "description": "Units to include, in plan order (0 = all). The default is 100, or fewer when the report would not fit one result. The rest are counted in units_omitted." },
                }),
                &[],
            ),
            tool(
                "plan",
                "Write a migration plan",
                "A leaf-first migration plan in Markdown: waves, boundaries, crate map and checklist.",
                json!({
                    "path": path("Project root."),
                    "per_wave": { "type": "integer", "minimum": 0, "default": 15,
                                  "description": "Max modules listed per wave (0 = all)." },
                    "all_dirs": all_dirs,
                    "profile": { "type": "string",
                                 "description": "A profile of the original (`file,function,seconds` rows, or collapsed stacks): adds where the time goes and the most a port of each module could speed the program up." },
                }),
                &[],
            ),
            tool(
                "crates",
                "Find Rust crate equivalents",
                "Rust equivalents for libraries or concepts (requests, express, libcurl, fuzzing…), \
                 from a curated offline map. Misses come with similar names.",
                json!({
                    "names": { "type": "array", "items": { "type": "string" },
                               "description": "Library or concept names." },
                    "from": { "type": "string", "enum": ecosystems,
                              "description": "Restrict to one ecosystem." },
                    "all": { "type": "boolean", "default": false,
                             "description": "Return the whole map (or one ecosystem's, with `from`)." },
                }),
                &[],
            ),
            tool(
                "status",
                "Show parity over time",
                "Parity over time, from the runs `cargo riir diff --record` saved in \
                 .riir/history.jsonl: the latest run, recent runs and the first failing run \
                 since parity last held. A run with `unverified` reasons did not compare everything: \
                 it is no parity, even if nothing differs.",
                json!({
                    "path": path("Project directory (with .riir/history.jsonl) or a history file."),
                    "last": { "type": "integer", "minimum": 0, "default": 10,
                              "description": "How many recent runs to include." },
                }),
                &[],
            ),
            tool(
                "audit",
                "Audit a Rust port",
                "Grade Rust code for unsafe, unwrap, clone, casts and transliterated-C smells: a \
                 0–100 score, counts and the worst files. It also lists what could run the original \
                 instead of replacing it: processes, interpreters and, with `original`, pieces of \
                 the original's code inside the port (kind `code`; `text` and `data` are usually \
                 the same on purpose).",
                json!({
                    "path": path("Rust project or directory."),
                    "original": { "type": "string",
                                  "description": "The program the port replaces: a file or directory." },
                    "corpus": { "type": "array", "items": { "type": "string" },
                                "description": "Expected outputs to look for in the port, on top of the inputs of its riir.toml." },
                }),
                &[],
            ),
        ];
        if self.opts.allow_diff {
            let mut t = tool(
                "diff",
                "Run the parity contract",
                "Run the old and the new program on every case of the ./riir.toml parity \
                 contract and compare exit codes, outputs and the files the contract names. This runs the contract's commands \
                 with the user's permissions; it takes no commands, inputs or contract path from \
                 the agent. Matching cases are left out of `cases`. `passed` is true only when \
                 every case ran and none differs; `partial` says what a run left out. `known` counts the \
                 cases that riir-known.toml lists as failing for now: they are not in `failed`, and \
                 with any of them it is not parity yet.",
                json!({
                    "compare_stderr": { "type": "boolean", "default": false,
                                        "description": "Also require identical stderr." },
                    "ignore_trailing_whitespace": { "type": "boolean", "default": false },
                    "ignore_crlf": { "type": "boolean", "default": false,
                                     "description": "Treat CRLF and LF as the same line ending." },
                    "timeout": { "type": "number", "exclusiveMinimum": 0,
                                 "description": "Per-run timeout in seconds (default: the contract's, or 10)." },
                    "runs": { "type": "integer", "minimum": 1,
                              "description": "Runs per case, to measure speed and catch programs that change their answer (1 = neither)." },
                    "cases": { "type": "array", "items": { "type": "string" },
                               "description": "Run only the cases with these names (`*` is any text, `?` one character)." },
                    "failed": { "type": "boolean", "default": false,
                                "description": "Run only the cases that failed last time, or all of them if none did." },
                    "fail_fast": { "type": "boolean", "default": false,
                                   "description": "Stop at the first difference." },
                    "record": { "type": "boolean", "default": false,
                                "description": "Append the result to .riir/history.jsonl, for `status`." },
                    "show": { "type": "integer", "minimum": 0, "default": 20,
                              "description": "How many differing cases to include." },
                    "fuzz": { "type": "integer", "minimum": 0, "default": 0,
                              "description": "Also run this many inputs made by mutating the corpus. For each kind of failure an example is shrunk (up to a minute in all) and saved in .riir/findings. The report gives the seed." },
                    "seed": { "type": "integer", "minimum": 0,
                              "description": "Seed for fuzz, to replay the same inputs." },
                    "no_shrink": { "type": "boolean", "default": false,
                                   "description": "Save every failing input of fuzz as it was generated." },
                    "jobs": { "type": "integer", "minimum": 1,
                              "description": "Cases to run at the same time (default 1). Results come in order; times are not measured for cases that ran together." },
                }),
                &[],
            );
            t["annotations"] = json!({
                "title": "Run the parity contract",
                "readOnlyHint": false,
                "destructiveHint": true,
                "idempotentHint": false,
                "openWorldHint": true,
            });
            tools.push(t);
            tools.push(gate_definition());
        }
        tools
    }

    fn call(&mut self, params: Value) -> Result<Value, RpcError> {
        #[derive(Deserialize)]
        struct Call {
            name: String,
            #[serde(default)]
            arguments: Option<Map<String, Value>>,
        }
        let call: Call = serde_json::from_value(params)
            .map_err(|e| RpcError::new(INVALID_PARAMS, format!("tools/call: {e}")))?;
        let mut args = call.arguments.unwrap_or_default();
        let offset = match args.remove("offset") {
            None => 0,
            Some(v) => match v.as_u64().and_then(|n| usize::try_from(n).ok()) {
                Some(n) => n,
                None => return Ok(tool_error("offset must be a non-negative integer")),
            },
        };
        let args = Value::Object(args);
        if offset > 0 {
            if let Some(out) = self.cached(&call.name, &args) {
                return Ok(self.result(&call.name, out, offset));
            }
            return Ok(match call.name.as_str() {
                "scan" | "plan" | "crates" | "status" | "audit" => {
                    tool_error("no cached result for this call; request it without `offset` first")
                }
                "diff" | "gate" if self.opts.allow_diff => {
                    tool_error("no cached result for this call; request it without `offset` first")
                }
                "diff" | "gate" => tool_error(
                    "diff and gate run the commands of the parity contract, so this server does \
                     not offer them. Run `cargo riir diff` or `cargo riir gate` in a shell, or \
                     start the server with `cargo riir mcp --allow-diff`.",
                ),
                other => {
                    return Err(RpcError::new(
                        INVALID_PARAMS,
                        format!("unknown tool: {other}"),
                    ));
                }
            });
        }
        let out = match call.name.as_str() {
            "scan" => parse(args.clone()).and_then(|a| scan_tool(a, self.max_output())),
            "plan" => parse(args.clone()).and_then(plan_tool),
            "crates" => parse(args.clone()).and_then(crates_tool),
            "status" => parse(args.clone()).and_then(status_tool),
            "audit" => parse(args.clone()).and_then(audit_tool),
            "diff" if self.opts.allow_diff => parse(args.clone()).and_then(diff_tool),
            "gate" if self.opts.allow_diff => parse(args.clone()).and_then(gate_tool),
            "diff" | "gate" => {
                return Ok(tool_error(
                    "diff and gate run the commands of the parity contract, so this server does \
                     not offer them. Run `cargo riir diff` or `cargo riir gate` in a shell, or \
                     start the server with `cargo riir mcp --allow-diff`.",
                ));
            }
            other => {
                return Err(RpcError::new(
                    INVALID_PARAMS,
                    format!("unknown tool: {other}"),
                ));
            }
        };
        Ok(match out {
            Ok(out) => {
                self.remember(&call.name, args, &out);
                self.result(&call.name, &out, 0)
            }
            Err(e) => tool_error(&format!("{e:#}")),
        })
    }

    fn max_output(&self) -> usize {
        self.opts.max_output.max(MIN_MAX_OUTPUT)
    }

    fn cached(&self, name: &str, args: &Value) -> Option<&Output> {
        self.cache
            .iter()
            .rev()
            .find(|c| c.name == name && &c.args == args)
            .map(|c| &c.out)
    }

    fn remember(&mut self, name: &str, args: Value, out: &Output) {
        let max = self.max_output();
        let len = match out {
            Output::Json(v) => v.to_string().len(),
            Output::Text(t) => t.len(),
        };
        if len <= max {
            return;
        }
        if self.cache.len() >= CACHE_ENTRIES {
            self.cache.pop_front();
        }
        self.cache.push_back(CachedOutput {
            name: name.to_string(),
            args,
            out: out.clone(),
        });
    }

    /// Turn a tool's output into an MCP result, one page at a time.
    fn result(&self, name: &str, out: &Output, offset: usize) -> Value {
        let (text, structured) = match out {
            Output::Json(v) => (v.to_string(), Some(v)),
            Output::Text(t) => (t.clone(), None),
        };
        let max = self.max_output();
        if offset == 0 && text.len() <= max {
            let mut r = json!({ "content": [{ "type": "text", "text": text }], "isError": false });
            if let Some(v) = structured.filter(|v| v.is_object() && self.structured()) {
                r["structuredContent"] = (*v).clone();
            }
            return r;
        }
        if offset >= text.len() {
            return tool_error(&format!(
                "offset {offset} is past the end: the output has {} bytes",
                text.len()
            ));
        }
        let start = floor_char_boundary(&text, offset);
        let end = floor_char_boundary(&text, start + max);
        let mut page = text[start..end].to_string();
        if end < text.len() {
            page.push_str(&format!(
                "\n\n[cargo riir: bytes {start}–{end} of {}. Call `{name}` again with the same \
                 arguments and \"offset\": {end} for the rest.]",
                text.len()
            ));
        } else {
            page.push_str(&format!(
                "\n\n[cargo riir: bytes {start}–{end} of {}, the end.]",
                text.len()
            ));
        }
        json!({ "content": [{ "type": "text", "text": page }], "isError": false })
    }
}

fn method_not_found(method: &str) -> RpcError {
    RpcError::new(METHOD_NOT_FOUND, format!("method not found: {method}"))
}

fn server_info() -> Value {
    json!({ "name": "cargo-riir", "title": "cargo riir", "version": env!("CARGO_PKG_VERSION") })
}

fn supported_versions() -> Vec<&'static str> {
    [STATELESS_VERSION]
        .into_iter()
        .chain(PROTOCOL_VERSIONS)
        .collect()
}

fn unsupported_version(id: Value, requested: &Value) -> Value {
    let mut e = error(id, UNSUPPORTED_VERSION, "Unsupported protocol version");
    e["error"]["data"] = json!({ "supported": supported_versions(), "requested": requested });
    e
}

fn tool(name: &str, title: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    let mut properties = properties;
    properties["offset"] = json!({
        "type": "integer",
        "minimum": 0,
        "default": 0,
        "description": "Byte offset of the page to return, for results split into pages.",
    });
    json!({
        "name": name,
        "title": title,
        "description": description,
        "inputSchema": {
            "type": "object",
            "properties": properties,
            "required": required,
            "additionalProperties": false,
        },
        "annotations": {
            "title": title,
            "readOnlyHint": true,
            "destructiveHint": false,
            "idempotentHint": true,
            "openWorldHint": false,
        },
    })
}

fn tool_error(message: &str) -> Value {
    json!({ "content": [{ "type": "text", "text": message }], "isError": true })
}

/// The largest char boundary at or before `i` (`str::floor_char_boundary` needs Rust 1.91).
fn floor_char_boundary(s: &str, i: usize) -> usize {
    let mut i = i.min(s.len());
    while !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

fn parse<T: DeserializeOwned>(args: Value) -> Result<T> {
    serde_json::from_value(args).context("invalid arguments")
}

fn dot() -> PathBuf {
    PathBuf::from(".")
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScanArgs {
    #[serde(default = "dot")]
    path: PathBuf,
    #[serde(default)]
    all_dirs: bool,
    #[serde(default = "ScanArgs::top")]
    top: usize,
    max_units: Option<usize>,
    profile: Option<PathBuf>,
}

impl ScanArgs {
    fn top() -> usize {
        8
    }
}

/// Units `scan` lists when the call does not say how many.
const MAX_UNITS: usize = 100;

fn scan_tool(a: ScanArgs, max_output: usize) -> Result<Output> {
    let mut report = scan::scan(
        &a.path,
        &ScanOptions {
            all_dirs: a.all_dirs,
        },
    )?;
    if let Some(file) = &a.profile {
        crate::profile::attach(&mut report, file)?;
    }
    let first: Vec<&str> = report
        .first_targets(a.top)
        .iter()
        .map(|u| u.id.as_str())
        .collect();
    let mut v = serde_json::to_value(&report)?;
    v["first_targets"] = json!(first);
    let max_units = a.max_units.unwrap_or(MAX_UNITS);
    if max_units > 0 {
        keep_units(&mut v, max_units);
    }
    if a.max_units.is_none() {
        fit_units(&mut v, max_output);
    }
    Ok(Output::Json(v))
}

/// Keep the first `keep` units of a report and count the others in `units_omitted`.
fn keep_units(report: &mut Value, keep: usize) {
    let omitted = report["units_omitted"].as_u64().unwrap_or(0);
    let Some(units) = report["units"].as_array_mut() else {
        return;
    };
    if units.len() > keep {
        let cut = (units.len() - keep) as u64;
        units.truncate(keep);
        report["units_omitted"] = json!(omitted + cut);
    }
}

/// A report cut into pages is broken JSON and has no `structuredContent`: list fewer units instead,
/// if that is enough to make it fit.
fn fit_units(report: &mut Value, max: usize) {
    let len = report.to_string().len();
    if len <= max {
        return;
    }
    let sizes: Vec<usize> = match report["units"].as_array() {
        // With the comma before the next one.
        Some(units) => units.iter().map(|u| u.to_string().len() + 1).collect(),
        None => return,
    };
    // The count of omitted units takes room too.
    let mut size = len + r#","units_omitted":"#.len() + 20;
    let mut keep = sizes.len();
    while keep > 0 && size > max {
        keep -= 1;
        size -= sizes[keep];
    }
    if size <= max {
        keep_units(report, keep);
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PlanArgs {
    #[serde(default = "dot")]
    path: PathBuf,
    #[serde(default = "PlanArgs::per_wave")]
    per_wave: usize,
    #[serde(default)]
    all_dirs: bool,
    profile: Option<PathBuf>,
}

impl PlanArgs {
    fn per_wave() -> usize {
        15
    }
}

fn plan_tool(a: PlanArgs) -> Result<Output> {
    let mut report = scan::scan(
        &a.path,
        &ScanOptions {
            all_dirs: a.all_dirs,
        },
    )?;
    if let Some(file) = &a.profile {
        crate::profile::attach(&mut report, file)?;
    }
    Ok(Output::Text(plan::render(
        &report,
        &PlanOptions {
            per_wave: a.per_wave,
            path: &a.path,
            all_dirs: a.all_dirs,
        },
    )))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CratesArgs {
    #[serde(default)]
    names: Vec<String>,
    from: Option<String>,
    #[serde(default)]
    all: bool,
}

fn crates_tool(a: CratesArgs) -> Result<Output> {
    let map = cratemap::map();
    if let Some(eco) = &a.from
        && !ECOSYSTEMS.iter().any(|(e, _)| *e == eco.as_str())
    {
        let valid: Vec<&str> = ECOSYSTEMS.iter().map(|(e, _)| *e).collect();
        bail!(
            "unknown ecosystem '{eco}'. Use one of: {}",
            valid.join(", ")
        );
    }
    if a.all {
        let entries: Vec<&cratemap::Entry> = map
            .entries()
            .iter()
            .filter(|e| a.from.as_ref().is_none_or(|f| *f == e.from))
            .collect();
        return Ok(Output::Json(json!({ "entries": entries })));
    }
    if a.names.is_empty() {
        bail!("give one or more names (e.g. [\"requests\", \"express\"]) or set all: true");
    }
    let results: Vec<Value> = a
        .names
        .iter()
        .map(|name| {
            let found: Vec<&cratemap::Entry> = match &a.from {
                Some(eco) => map.lookup(eco, name).into_iter().collect(),
                None => map.lookup_any(name),
            };
            let similar: Vec<&str> = if found.is_empty() {
                map.search(name)
                    .iter()
                    .map(|e| e.names[0].as_str())
                    .collect()
            } else {
                Vec::new()
            };
            json!({ "query": name, "matches": found, "similar": similar })
        })
        .collect();
    Ok(Output::Json(json!({ "results": results })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StatusArgs {
    #[serde(default = "dot")]
    path: PathBuf,
    #[serde(default = "StatusArgs::last")]
    last: usize,
}

impl StatusArgs {
    fn last() -> usize {
        10
    }
}

fn status_tool(a: StatusArgs) -> Result<Output> {
    let records = status::load(&status::history_path(&a.path))?;
    let recent = &records[records.len().saturating_sub(a.last)..];
    Ok(Output::Json(json!({
        "runs_recorded": records.len(),
        // A run with another port or looser rules is among `recent`, and says so there.
        "latest": status::of_the_contract(&records).last(),
        "broken_since": status::broken_since(&records),
        "recent": recent,
    })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AuditArgs {
    #[serde(default = "dot")]
    path: PathBuf,
    original: Option<PathBuf>,
    #[serde(default)]
    corpus: Vec<PathBuf>,
}

fn audit_tool(a: AuditArgs) -> Result<Output> {
    let options = audit::Options {
        original: a.original,
        corpus: a.corpus,
        ..audit::Options::default()
    };
    let report = audit::audit_with(&a.path, &options)?;
    Ok(Output::Json(serde_json::to_value(report)?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DiffArgs {
    #[serde(default)]
    compare_stderr: bool,
    #[serde(default)]
    ignore_trailing_whitespace: bool,
    #[serde(default)]
    ignore_crlf: bool,
    timeout: Option<f64>,
    runs: Option<usize>,
    #[serde(default)]
    cases: Vec<String>,
    #[serde(default)]
    failed: bool,
    #[serde(default)]
    fail_fast: bool,
    #[serde(default)]
    record: bool,
    #[serde(default = "DiffArgs::show")]
    show: usize,
    #[serde(default)]
    fuzz: usize,
    seed: Option<u64>,
    #[serde(default)]
    no_shrink: bool,
    jobs: Option<usize>,
}

impl DiffArgs {
    fn show() -> usize {
        20
    }
}

fn gate_definition() -> Value {
    let mut t = tool(
        "gate",
        "Judge a ported unit",
        "One verdict on whether the port of ./riir.toml is good: the contract's full diff with fuzz, \
         the contract and the original unchanged since `base`, the audit, gaps (todo!, empty bodies), build, clippy, tests and the text of their assertions. \
         `base` is the commit where the cases were pinned, before the port. Every check runs; each \
         is pass, fail, not_checked (which fails) or n/a. `fingerprint` is the same for the same \
         problem: if it did not change between two attempts, change the approach. This runs the \
         contract's commands and cargo with the user's permissions.",
        json!({
            "base": { "type": "string", "description": "The commit where the cases were pinned." },
            "fuzz": { "type": "integer", "minimum": 1, "default": 200,
                      "description": "Generated inputs to add. The report gives the seed." },
            "seed": { "type": "integer", "minimum": 0, "description": "Replay the inputs of a previous run." },
            "original": { "type": "string",
                          "description": "The original program, for the audit. Default: `original` in [gate] of riir.toml." },
            "jobs": { "type": "integer", "minimum": 1,
                      "description": "Cases to run at once. Default: what the diff of the contract uses." },
        }),
        &["base"],
    );
    t["annotations"] = json!({
        "title": "Judge a ported unit",
        "readOnlyHint": false,
        "destructiveHint": true,
        "idempotentHint": false,
        "openWorldHint": true,
    });
    t
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GateArgs {
    base: String,
    fuzz: Option<usize>,
    seed: Option<u64>,
    original: Option<PathBuf>,
    jobs: Option<usize>,
}

fn gate_tool(a: GateArgs) -> Result<Output> {
    if a.jobs == Some(0) {
        bail!("jobs: give 1 or more");
    }
    if let Some(image) = contract::container(Path::new(".")) {
        return gate_in_container(&a, &image);
    }
    let report = crate::gate::judge(&crate::gate::Request {
        dir: PathBuf::from("."),
        base: a.base,
        fuzz: a.fuzz.filter(|n| *n > 0).unwrap_or(200),
        seed: a.seed,
        jobs: a.jobs,
        original: a.original.map(|p| std::path::absolute(&p).unwrap_or(p)),
        corpus: Vec::new(),
        record: None,
    })?;
    Ok(Output::Json(serde_json::to_value(&report)?))
}

/// The contract says where the gate runs: there, and the same report.
fn gate_in_container(a: &GateArgs, image: &str) -> Result<Output> {
    let mut args: Vec<std::ffi::OsString> = vec!["gate".into(), "--json".into()];
    let mut add = |name: &str, value: Option<String>| {
        if let Some(value) = value {
            args.push(format!("--{name}={value}").into());
        }
    };
    add("base", Some(a.base.clone()));
    let fuzz = a.fuzz.filter(|n| *n > 0);
    add("fuzz", fuzz.map(|n| n.to_string()));
    add("seed", a.seed.map(|n| n.to_string()));
    add("jobs", a.jobs.map(|n| n.to_string()));
    add(
        "original",
        a.original.as_ref().map(|p| p.display().to_string()),
    );
    let pipe = std::process::Stdio::piped();
    let (code, said) =
        crate::gate::container::run_with(Path::new("."), &a.base, image, args, pipe)?;
    if code == 2 {
        bail!(
            "the gate could not judge in {image}: `cargo riir gate --base {}` says why",
            a.base
        );
    }
    Ok(Output::Json(serde_json::from_slice(&said)?))
}

fn diff_tool(a: DiffArgs) -> Result<Output> {
    let contract_path = PathBuf::from(contract::FILE);
    if !contract_path.is_file() {
        bail!(
            "no parity contract at {}: write one first (see the rust-parity-testing skill)",
            contract_path.display()
        );
    }
    let opts = contract::resolve(Overrides {
        config: Some(contract_path),
        compare_stderr: a.compare_stderr,
        ignore_trailing_whitespace: a.ignore_trailing_whitespace,
        ignore_crlf: a.ignore_crlf,
        timeout: a.timeout,
        runs: a.runs,
        fuzz: a.fuzz,
        seed: a.seed,
        no_shrink: a.no_shrink,
        jobs: a.jobs,
        select: diff::Selection {
            cases: a.cases,
            failed: a.failed,
            fail_fast: a.fail_fast,
        },
        ..Overrides::default()
    })?;
    if a.record {
        status::check_recordable(&opts)?;
    }
    let report = diff::run(&opts)?;
    let remembered = diff::remember(&opts, &report);
    // The ones that say something new first, and what the contract accepts last.
    let mut differing = report.failing();
    differing.extend(report.cases.iter().filter(|c| c.known.is_some()));
    differing.extend(report.cases.iter().filter(|c| c.accepted.is_some()));
    let shown = &differing[..differing.len().min(a.show)];
    let mut v = serde_json::to_value(&report)?;
    v["passed"] = json!(report.passed());
    if let Err(e) = remembered {
        v["warning"] = json!(format!("{e:#}"));
    }
    v["cases"] = json!(shown);
    v["differing_cases_omitted"] = json!(differing.len() - shown.len());
    if a.record {
        let home = opts.dir.as_deref().unwrap_or(Path::new("."));
        v["recorded"] = json!(status::record(home, &report)?.display().to_string());
    }
    Ok(Output::Json(v))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server(allow_diff: bool) -> Server {
        Server::new(ServerOptions {
            allow_diff,
            max_output: DEFAULT_MAX_OUTPUT,
        })
    }

    fn ask(s: &mut Server, msg: Value) -> Value {
        let reply = s.handle_line(&msg.to_string()).expect("a reply");
        serde_json::from_str(&reply).unwrap()
    }

    fn call(s: &mut Server, name: &str, arguments: Value) -> Value {
        let r = ask(
            s,
            json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call",
                    "params": { "name": name, "arguments": arguments } }),
        );
        r["result"].clone()
    }

    fn text(result: &Value) -> &str {
        result["content"][0]["text"].as_str().unwrap()
    }

    #[test]
    fn initialize_negotiates_the_version() {
        let mut s = server(false);
        let r = ask(
            &mut s,
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize",
                    "params": { "protocolVersion": "2025-03-26", "capabilities": {},
                                "clientInfo": { "name": "t", "version": "0" } } }),
        );
        assert_eq!(r["id"], 1);
        assert_eq!(r["result"]["protocolVersion"], "2025-03-26");
        assert_eq!(r["result"]["serverInfo"]["name"], "cargo-riir");
        assert!(r["result"]["capabilities"]["tools"].is_object());

        let r = ask(
            &mut s,
            json!({ "jsonrpc": "2.0", "id": "a", "method": "initialize",
                    "params": { "protocolVersion": "1999-01-01" } }),
        );
        assert_eq!(r["id"], "a");
        assert_eq!(r["result"]["protocolVersion"], PROTOCOL_VERSIONS[0]);
    }

    #[test]
    fn notifications_and_responses_get_no_reply() {
        let mut s = server(false);
        let note = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
        assert_eq!(s.handle_line(&note.to_string()), None);
        let response = json!({ "jsonrpc": "2.0", "id": 3, "result": {} });
        assert_eq!(s.handle_line(&response.to_string()), None);
    }

    #[test]
    fn protocol_errors() {
        let mut s = server(false);
        let r: Value = serde_json::from_str(&s.handle_line("{not json").unwrap()).unwrap();
        assert_eq!(r["error"]["code"], PARSE_ERROR);
        assert_eq!(r["id"], Value::Null);

        let r = ask(
            &mut s,
            json!({ "jsonrpc": "2.0", "id": 2, "method": "resources/list" }),
        );
        assert_eq!(r["error"]["code"], METHOD_NOT_FOUND);

        let r = ask(
            &mut s,
            json!({ "jsonrpc": "1.0", "id": 2, "method": "ping" }),
        );
        assert_eq!(r["error"]["code"], INVALID_REQUEST);

        let r = call(&mut s, "nope", json!({}));
        assert_eq!(r, Value::Null);
        let r = ask(
            &mut s,
            json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": { "name": "nope" } }),
        );
        assert_eq!(r["error"]["code"], INVALID_PARAMS);

        let r = ask(
            &mut s,
            json!({ "jsonrpc": "2.0", "id": 2, "method": "ping" }),
        );
        assert_eq!(r["result"], json!({}));
    }

    #[test]
    fn batches_answer_each_request() {
        let mut s = server(false);
        let batch = json!([
            { "jsonrpc": "2.0", "id": 1, "method": "ping" },
            { "jsonrpc": "2.0", "method": "notifications/initialized" },
            { "jsonrpc": "2.0", "id": 2, "method": "ping" },
        ]);
        let r = ask(&mut s, batch);
        assert_eq!(r.as_array().unwrap().len(), 2);
    }

    #[test]
    fn diff_is_opt_in() {
        let names = |s: &mut Server| -> Vec<String> {
            let r = ask(
                s,
                json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
            );
            r["result"]["tools"]
                .as_array()
                .unwrap()
                .iter()
                .map(|t| t["name"].as_str().unwrap().to_string())
                .collect()
        };
        let mut s = server(false);
        assert_eq!(names(&mut s), ["scan", "plan", "crates", "status", "audit"]);
        let r = call(&mut s, "diff", json!({}));
        assert_eq!(r["isError"], true);
        assert!(text(&r).contains("--allow-diff"));
        let r = call(&mut s, "gate", json!({ "base": "main" }));
        assert_eq!(r["isError"], true);
        assert!(text(&r).contains("--allow-diff"));

        let mut s = server(true);
        assert!(names(&mut s).contains(&"diff".to_string()));
        assert!(names(&mut s).contains(&"gate".to_string()));
        let r = call(&mut s, "gate", json!({ "base": "main" }));
        assert_eq!(r["isError"], true);
        assert!(text(&r).contains("riir.toml"), "{r}");
        let r = call(&mut s, "diff", json!({}));
        assert_eq!(r["isError"], true);
        assert!(text(&r).contains("no parity contract"), "{r}");
    }

    #[test]
    fn every_tool_schema_takes_offset_and_rejects_extras() {
        let mut s = server(true);
        let r = ask(
            &mut s,
            json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
        );
        for t in r["result"]["tools"].as_array().unwrap() {
            let schema = &t["inputSchema"];
            assert_eq!(schema["type"], "object");
            assert_eq!(schema["additionalProperties"], false);
            assert!(schema["properties"]["offset"].is_object(), "{}", t["name"]);
            assert!(t["description"].as_str().unwrap().len() > 20);
        }
        let r = call(&mut s, "audit", json!({ "path": ".", "bogus": 1 }));
        assert_eq!(r["isError"], true);
        assert!(text(&r).contains("bogus"), "{r}");

        let r = ask(
            &mut s,
            json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
        );
        let diff = r["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == "diff")
            .unwrap();
        assert!(diff["inputSchema"]["properties"].get("config").is_none());
    }

    #[test]
    fn pages_need_their_first_call() {
        let mut s = server(false);
        let r = call(&mut s, "crates", json!({ "all": true, "offset": 1 }));
        assert_eq!(r["isError"], true);
        assert!(text(&r).contains("without `offset` first"), "{r}");
    }

    #[test]
    fn crates_finds_and_suggests() {
        let mut s = server(false);
        let r = call(
            &mut s,
            "crates",
            json!({ "names": ["requests", "zzzz-not-a-lib"] }),
        );
        assert_eq!(r["isError"], false);
        let results = &r["structuredContent"]["results"];
        assert_eq!(results[0]["query"], "requests");
        assert!(
            results[0]["matches"][0]["crates"]
                .to_string()
                .contains("reqwest")
        );
        assert_eq!(results[1]["matches"], json!([]));

        let r = call(
            &mut s,
            "crates",
            json!({ "names": ["x"], "from": "cobol-ish" }),
        );
        assert_eq!(r["isError"], true);
        assert!(text(&r).contains("unknown ecosystem"));

        let r = call(&mut s, "crates", json!({}));
        assert_eq!(r["isError"], true);
    }

    #[test]
    fn old_clients_get_text_only() {
        let mut s = server(false);
        ask(
            &mut s,
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize",
                    "params": { "protocolVersion": "2025-03-26" } }),
        );
        let r = call(&mut s, "crates", json!({ "names": ["requests"] }));
        assert!(r.get("structuredContent").is_none());
        let parsed: Value = serde_json::from_str(text(&r)).unwrap();
        assert_eq!(parsed["results"][0]["query"], "requests");
    }

    #[test]
    fn long_results_come_in_pages() {
        let mut s = Server::new(ServerOptions {
            allow_diff: false,
            max_output: MIN_MAX_OUTPUT,
        });
        let first = call(&mut s, "crates", json!({ "all": true }));
        assert!(first.get("structuredContent").is_none());
        let page = text(&first);
        assert!(
            page.contains("\"offset\": 1000"),
            "{}",
            &page[page.len() - 200..]
        );

        let mut whole = String::new();
        let mut offset = 0;
        loop {
            let r = call(&mut s, "crates", json!({ "all": true, "offset": offset }));
            assert_eq!(r["isError"], false);
            let t = text(&r);
            let (body, note) = t.rsplit_once("\n\n[cargo riir: ").unwrap();
            whole.push_str(body);
            if note.contains("the end") {
                break;
            }
            offset = note
                .rsplit_once("\"offset\": ")
                .unwrap()
                .1
                .trim_end_matches(" for the rest.]")
                .parse()
                .unwrap();
        }
        let v: Value = serde_json::from_str(&whole).unwrap();
        assert!(v["entries"].as_array().unwrap().len() > 100);

        let r = call(
            &mut s,
            "crates",
            json!({ "all": true, "offset": 99_999_999 }),
        );
        assert_eq!(r["isError"], true);
        let r = call(&mut s, "crates", json!({ "all": true, "offset": -1 }));
        assert_eq!(r["isError"], true);
    }

    #[test]
    fn requests_without_a_handshake() {
        let mut s = server(false);
        let meta = |version: &str| json!({ META_VERSION: version, META_CAPABILITIES: {} });
        let request = |method: &str, meta: Value| json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": { "_meta": meta } });
        let r = ask(&mut s, request("server/discover", meta(STATELESS_VERSION)));
        let result = &r["result"];
        assert_eq!(result["supportedVersions"][0], STATELESS_VERSION);
        assert_eq!(result["resultType"], "complete");
        assert_eq!(
            (&result["ttlMs"], &result["cacheScope"]),
            (&json!(0), &json!("private"))
        );
        assert_eq!(
            result["_meta"]["io.modelcontextprotocol/serverInfo"]["name"],
            "cargo-riir"
        );

        let r = ask(&mut s, request("tools/list", meta(STATELESS_VERSION)));
        assert_eq!(r["result"]["resultType"], "complete");
        assert_eq!(r["result"]["ttlMs"], 0);

        // An older handshake does not take `structuredContent` away from these requests.
        ask(
            &mut s,
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize",
                    "params": { "protocolVersion": "2025-03-26" } }),
        );
        let r = ask(
            &mut s,
            json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call",
                    "params": { "name": "crates", "arguments": { "names": ["requests"] },
                                "_meta": meta(STATELESS_VERSION) } }),
        );
        assert_eq!(r["result"]["resultType"], "complete");
        assert!(r["result"]["structuredContent"].is_object(), "{r}");
        assert!(r["result"].get("ttlMs").is_none());
        let r = call(&mut s, "crates", json!({ "names": ["requests"] }));
        assert!(r.get("structuredContent").is_none() && r.get("resultType").is_none());

        let r = ask(&mut s, request("tools/list", meta("1900-01-01")));
        assert_eq!(r["error"]["code"], UNSUPPORTED_VERSION);
        assert_eq!(r["error"]["data"]["requested"], "1900-01-01");
        assert_eq!(r["error"]["data"]["supported"][0], STATELESS_VERSION);

        let r = ask(
            &mut s,
            request("tools/list", json!({ META_VERSION: STATELESS_VERSION })),
        );
        assert_eq!(r["error"]["code"], INVALID_PARAMS);
        let r = ask(&mut s, request("server/discover", json!({})));
        assert_eq!(r["error"]["code"], INVALID_PARAMS);
        for gone in ["initialize", "ping"] {
            let r = ask(&mut s, request(gone, meta(STATELESS_VERSION)));
            assert_eq!(r["error"]["code"], METHOD_NOT_FOUND, "{gone}");
        }
    }

    #[test]
    fn floor_char_boundary_never_splits_a_char() {
        let s = "añb🦀c";
        for i in 0..=s.len() + 2 {
            let b = floor_char_boundary(s, i);
            assert!(s.is_char_boundary(b) && b <= i.min(s.len()));
        }
    }

    #[test]
    fn serve_reads_lines_until_eof() {
        let input = b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\n\n\xff\xfe\n";
        let mut out = Vec::new();
        serve(ServerOptions::default(), &input[..], &mut out).unwrap();
        let out = String::from_utf8(out).unwrap();
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 2, "{out}");
        assert!(lines[0].contains("\"result\":{}"));
        assert!(lines[1].contains(&PARSE_ERROR.to_string()));
    }
}
