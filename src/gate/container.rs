//! `cargo riir gate --container IMAGE`: the whole gate in a container with no network.
//!
//! A port can ask a process that is already running, and nothing in its code says so. Here there is
//! no such process: the container has its own processes and no network, and nothing of this machine
//! is mounted in it, since a named pipe or a socket in a shared folder is a way out too, also when
//! the folder is read-only. So the project is copied in, with its history and the sources of its
//! crates, and built there from nothing.

use anyhow::{Context as _, Result, bail};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Output, Stdio};

/// Set in the container, to the image.
const NOTE_ENV: &str = "RIIR_GATE_CONTAINER";
/// What the gate leaves in the project, to bring back.
const LEFT: [&str; 3] = ["riir.migrate.toml", "riir.ported.toml", ".riir"];
/// The folder of what is not the project.
const OURS: &str = "riir-gate";

/// The image, in the run inside the container.
pub(super) fn image() -> Option<String> {
    std::env::var(NOTE_ENV).ok()
}

/// Is this the run inside the container? It says so itself, and it is looked at: with a way to the
/// network it is not.
pub fn inside() -> Result<bool> {
    if std::env::var_os(NOTE_ENV).is_none() {
        return Ok(false);
    }
    let routes = std::fs::read_to_string("/proc/net/route").unwrap_or_default();
    if routes.lines().count() != 1 {
        bail!("{NOTE_ENV} is set, and this is not a container without network: unset it");
    }
    Ok(true)
}

/// Runs this same command in a container of `image`, and gives its answer.
pub fn run(dir: &Path, base: &str, image: &str) -> Result<ExitCode> {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let code = run_with(dir, base, image, args, Stdio::inherit())?.0;
    Ok(ExitCode::from(code))
}

/// `args` is what `cargo-riir` is given there. The exit status, and what it printed if `out` is a pipe.
pub(crate) fn run_with(
    dir: &Path,
    base: &str,
    image: &str,
    args: Vec<OsString>,
    out: Stdio,
) -> Result<(u8, Vec<u8>)> {
    if cfg!(windows) {
        bail!("--container needs Linux or macOS: on Windows, run it in WSL");
    }
    if image.is_empty() || image.starts_with('-') {
        bail!("{image:?} is not the name of an image");
    }
    let dir = dir
        .canonicalize()
        .with_context(|| format!("there is no {}", dir.display()))?;
    let top = top_of(&dir)?;
    let cwd = std::env::current_dir()?;
    let cwd = cwd.canonicalize().unwrap_or(cwd);
    let args = same_arguments(args, &cwd, &top)?;
    stays_inside(&dir, &top)?;
    let engine = engine()?;
    let scratch = Scratch::new()?;
    let stage = scratch.0.join("root");
    let ours = stage.join(OURS);
    std::fs::create_dir_all(ours.join("cargo"))?;
    std::fs::create_dir_all(ours.join("home"))?;
    std::fs::create_dir_all(inside_of(&stage, &cwd))?;

    eprintln!("copying {} for {image}, without network…", top.display());
    let copied = inside_of(&stage, &top);
    std::fs::create_dir_all(&copied)?;
    let mut links = Vec::new();
    copy(&top, &copied, &mut links).with_context(|| format!("cannot copy {}", top.display()))?;
    // Those of git, such as its hooks, are of no program that is compared.
    links.retain(|l| !l.starts_with(top.join(".git")));
    lead_out(&links, &top)?;
    let place = dir.strip_prefix(&top)?;
    let old = scratch.0.join("base");
    let old = check_out(&copied, base, &old).then(|| old.join(place));
    vendor(&copied.join(place), old.as_deref(), &ours)?;
    let exe = std::env::current_exe().context("cannot find cargo-riir")?;
    std::fs::copy(exe, ours.join("cargo-riir")).context("cannot copy cargo-riir")?;
    // What it had when it was copied, to know later what the gate wrote.
    let before = scratch.0.join("before");
    std::fs::create_dir(&before)?;
    for name in LEFT {
        let from = copied.join(place).join(name);
        if from.exists() {
            keep(&from, &before.join(name))?;
        }
    }

    let user = owner(&stage)?;
    let container = Container::start(engine, image, &user, &scratch.0.join("said"))?;
    container.put(&stage)?;
    std::fs::remove_dir_all(&stage)?;
    let _ = std::fs::remove_dir_all(scratch.0.join("base"));
    let done = container.gate(&cwd, &args, out)?;
    let code = done.status.code().unwrap_or(-1);
    let Some(code) = u8::try_from(code).ok().filter(|c| *c <= 2) else {
        bail!("the container of {image} ended with {code}, and no verdict");
    };
    bring_back(&container, &dir, &before, &scratch.0.join("back"))?;
    Ok((code, done.stdout))
}

/// Where an absolute path is in the copy of the root.
fn inside_of(stage: &Path, path: &Path) -> PathBuf {
    stage.join(path.strip_prefix("/").unwrap_or(path))
}

/// What the name of the folder starts with. Then comes the process that made it.
const BOX: &str = "riir-gate-box-";

/// Did the gate that made this folder end without removing it?
pub(super) fn abandoned(name: &str) -> bool {
    let process = name.strip_prefix(BOX).and_then(|n| n.split('-').next());
    process
        .is_some_and(|p| Path::new("/proc/self").exists() && !Path::new("/proc").join(p).exists())
}

/// A folder that a later gate removes if this one is cut short.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Result<Self> {
        super::context::sweep();
        let home = std::env::temp_dir().canonicalize()?;
        let path = home.join(format!("{BOX}{}", unique()));
        std::fs::create_dir(&path).with_context(|| format!("cannot create {}", path.display()))?;
        Ok(Self(path))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn unique() -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    format!(
        "{}-{}",
        std::process::id(),
        now.map_or(0, |d| d.subsec_nanos())
    )
}

/// Who runs this, as `docker --user` takes it.
#[cfg(unix)]
fn owner(ours: &Path) -> Result<String> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::metadata(ours)?;
    Ok(format!("{}:{}", meta.uid(), meta.gid()))
}

#[cfg(not(unix))]
fn owner(_: &Path) -> Result<String> {
    bail!("--container needs Linux or macOS")
}

/// The arguments, without `--container`, and with every absolute path as it is in the copy. One that
/// names something out of the repository is refused: it is not there.
fn same_arguments(all: Vec<OsString>, cwd: &Path, top: &Path) -> Result<Vec<OsString>> {
    let mut kept = Vec::new();
    let mut value = false;
    for one in all {
        let text = one.to_string_lossy().into_owned();
        if std::mem::take(&mut value) || text.starts_with("--container=") {
            continue;
        }
        if text == "--container" {
            value = true;
            continue;
        }
        let (name, path) = match text.split_once('=') {
            Some((name, path)) if name.starts_with("--") => (format!("{name}="), path),
            _ => (String::new(), text.as_str()),
        };
        if let Some(out) = outside(path, cwd, top) {
            bail!(
                "{} is not in the repository, so it would not be in the container",
                out.display()
            );
        }
        match Path::new(path).canonicalize() {
            Ok(real) if path.starts_with('/') => {
                kept.push(format!("{name}{}", real.display()).into());
            }
            _ => kept.push(one),
        }
    }
    Ok(kept)
}

/// Folders of the system, which an image has too, with its own files.
const SYSTEM: [&str; 9] = [
    "/bin", "/dev", "/etc", "/lib", "/lib64", "/proc", "/sbin", "/sys", "/usr",
];

/// The folder for temporary files, not what is in it.
const TEMPORARY: [&str; 4] = ["/tmp", "/var/tmp", "/private/tmp", "/private/var/tmp"];

fn of_the_system(path: &Path) -> bool {
    TEMPORARY.iter().any(|t| path == Path::new(t)) || SYSTEM.iter().any(|s| path.starts_with(s))
}

/// The real place of `text`, if it is a path to something that exists, and out of the repository.
fn outside(text: &str, cwd: &Path, top: &Path) -> Option<PathBuf> {
    if !text.starts_with('/') && !text.split('/').any(|part| part == "..") {
        return None;
    }
    let real = cwd.join(text).canonicalize().ok()?;
    (!real.starts_with(top) && !top.starts_with(&real) && !of_the_system(&real)).then_some(real)
}

/// A case that reads a file out of the repository: neither program would find it in the container,
/// and both would give the same error, which is a match.
fn stays_inside(dir: &Path, top: &Path) -> Result<()> {
    let contract = dir.join(crate::contract::FILE);
    let text = std::fs::read_to_string(&contract)
        .with_context(|| format!("cannot read {}", contract.display()))?;
    // One that cannot be read is for the gate to say.
    let Ok(contract) = text.parse::<toml::Table>() else {
        return Ok(());
    };
    let mut texts = Vec::new();
    strings(&toml::Value::Table(contract), &mut texts);
    for name in texts.iter().flat_map(|t| names(t)) {
        if let Some(out) = outside(&name, dir, top) {
            bail!(
                "riir.toml names {}, which is not in the repository: it would not be in the container, and two programs that do not find a file look the same",
                out.display()
            );
        }
    }
    Ok(())
}

fn strings(value: &toml::Value, found: &mut Vec<String>) {
    match value {
        toml::Value::String(s) => found.push(s.clone()),
        toml::Value::Array(all) => all.iter().for_each(|v| strings(v, found)),
        toml::Value::Table(all) => all.values().for_each(|v| strings(v, found)),
        _ => {}
    }
}

/// What can be a path in a value or a command: all of it, each word as a shell reads it, and the
/// parts of `--file=a` and `a:b`. A word that had quotes can be a command too, as in `sh -c`.
fn names(text: &str) -> Vec<String> {
    let mut found = vec![text.to_string()];
    let (mut word, mut quote, mut any) = (String::new(), None, false);
    let mut words = Vec::new();
    let mut left = text.chars().peekable();
    while let Some(c) = left.next() {
        match (quote, c) {
            (Some(q), _) if c == q => quote = None,
            (None, '"' | '\'') => (quote, any) = (Some(c), true),
            (None | Some('"'), '\\') if left.peek().is_some() => word.extend(left.next()),
            (None, _) if c.is_whitespace() || ";|&<>()".contains(c) => {
                words.push(std::mem::take(&mut word));
            }
            _ => word.push(c),
        }
    }
    words.push(word);
    let split = any || words.len() > 1;
    for word in words.into_iter().filter(|w| !w.is_empty()) {
        found.extend(word.split(['=', ':', ',']).map(str::to_string));
        if split && word != text {
            found.extend(names(&word));
        }
    }
    found
}

/// The same for a link of the project. Those that git ignores, such as the interpreter of a virtual
/// environment, are only said.
fn lead_out(links: &[PathBuf], top: &Path) -> Result<()> {
    for link in links {
        let Ok(real) = link.canonicalize() else {
            continue;
        };
        if real.starts_with(top) || of_the_system(&real) {
            continue;
        }
        let ignored = Command::new("git")
            .args(["check-ignore", "--quiet"])
            .arg(link)
            .current_dir(top)
            .status()
            .is_ok_and(|s| s.success());
        let said = format!(
            "{} leads to {}, which is not in the repository",
            link.display(),
            real.display()
        );
        if !ignored {
            bail!("{said}: it would lead nowhere in the container");
        }
        eprintln!("note: {said}, nor in the container");
    }
    Ok(())
}

fn engine() -> Result<&'static str> {
    ["docker", "podman"]
        .into_iter()
        .find(|e| {
            let out = Command::new(e).arg("version").output();
            out.is_ok_and(|o| o.status.success())
        })
        .context("the gate runs in a container here, and neither docker nor podman answers")
}

/// The folder of the repository: the gate reads its history.
fn top_of(dir: &Path) -> Result<PathBuf> {
    let out = Command::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .current_dir(dir)
        .output()
        .context("cannot run git")?;
    if !out.status.success() {
        bail!("{} is not in a git repository", dir.display());
    }
    let top = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim_end());
    let top = top.canonicalize().unwrap_or(top);
    if !top.join(".git").is_dir() {
        bail!(
            "{} is a linked worktree or a submodule, and its history is somewhere else: run the gate with --container from a clone",
            top.display()
        );
    }
    Ok(top)
}

/// Files, folders and links, which are also listed. Not a pipe or a socket, nor what cargo built.
fn copy(from: &Path, to: &Path, links: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let (source, target) = (entry.path(), to.join(entry.file_name()));
        let meta = std::fs::symlink_metadata(&source)?;
        if meta.is_dir() {
            if source.join("CACHEDIR.TAG").is_file() {
                continue;
            }
            std::fs::create_dir_all(&target)?;
            copy(&source, &target, links)?;
            std::fs::set_permissions(&target, meta.permissions())?;
        } else if meta.is_symlink() {
            #[cfg(unix)]
            std::os::unix::fs::symlink(std::fs::read_link(&source)?, &target)?;
            links.push(source);
        } else if meta.is_file() {
            std::fs::copy(&source, &target)?;
            if let Ok(time) = meta.modified() {
                let file = std::fs::File::options().append(true).open(&target);
                // One that is read-only keeps the time of the copy.
                let _ = file.and_then(|f| f.set_modified(time));
            }
        }
    }
    Ok(())
}

/// The project as it was at the base, whose tests are counted too. The gate says it when there is no
/// such commit.
fn check_out(copied: &Path, base: &str, to: &Path) -> bool {
    let git = |args: &[&str], dir: &Path| {
        let mut command = Command::new("git");
        command.args(args).current_dir(dir).stdin(Stdio::null());
        command.output().is_ok_and(|o| o.status.success())
    };
    let to = to.to_string_lossy();
    git(&["clone", "--quiet", "--no-checkout", ".", &to], copied)
        && Command::new("git")
            .args(["rev-parse", "--verify", "--quiet"])
            .arg(format!("{base}^{{commit}}"))
            .current_dir(copied)
            .output()
            .is_ok_and(|o| {
                let commit = String::from_utf8_lossy(&o.stdout).trim().to_string();
                o.status.success()
                    && git(
                        &["checkout", "--quiet", "--detach", &commit],
                        Path::new(&*to),
                    )
            })
}

/// The sources of the crates, of now and of the base, which cargo could not download there.
fn vendor(project: &Path, base: Option<&Path>, ours: &Path) -> Result<()> {
    let config = ours.join("cargo/config.toml");
    if !project.join("Cargo.toml").is_file() {
        return Ok(std::fs::write(config, "")?);
    }
    let crates = ours.join("crates");
    let gather = |base: Option<PathBuf>| {
        let mut command = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
        command.args(["vendor", "--versioned-dirs"]);
        if let Some(base) = base {
            command.arg("--sync").arg(base);
        }
        command
            .arg(&crates)
            .current_dir(project)
            .stdin(Stdio::null())
            .output()
            .context("cannot run cargo")
    };
    let base = base.map(|b| b.join("Cargo.toml")).filter(|b| b.is_file());
    let mut out = gather(base.clone())?;
    // One that cannot be read is no reason to stop: the gate says that it could not count its tests.
    if !out.status.success() && base.is_some() {
        out = gather(None)?;
    }
    if !out.status.success() {
        bail!(
            "cannot gather the crates of the port: {}",
            String::from_utf8_lossy(&out.stderr).trim_end()
        );
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let there = format!("/{OURS}/crates");
    std::fs::write(config, text.replace(&*crates.to_string_lossy(), &there))?;
    Ok(())
}

/// It lives while its first process has something to read, which is this end of a pipe: however
/// this program ends, the container ends too, and is removed.
struct Container {
    engine: &'static str,
    name: String,
    image: String,
    first: Child,
}

impl Drop for Container {
    fn drop(&mut self) {
        let _ = Command::new(self.engine)
            .args(["rm", "--force", &self.name])
            .output();
        let _ = self.first.kill();
        let _ = self.first.wait();
    }
}

impl Container {
    fn start(engine: &'static str, image: &str, user: &str, said: &Path) -> Result<Self> {
        let name = format!("riir-gate-{}", unique());
        let first = Command::new(engine)
            .args(["run", "--rm", "--interactive", "--init", "--name", &name])
            .args(["--network", "none", "--cap-drop", "ALL"])
            .args(["--security-opt", "no-new-privileges"])
            // The copy keeps its owner, and git reads only a repository of who runs it.
            .args(["--user", user, "--label", "cargo-riir"])
            .args(["--env", &format!("CARGO_HOME=/{OURS}/cargo")])
            .args(["--env", "CARGO_NET_OFFLINE=true", "--env"])
            .arg(format!("HOME=/{OURS}/home"))
            .args(["--env", &format!("{NOTE_ENV}={image}")])
            .args(["--entrypoint", "cat", image])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(said)?)
            .spawn()
            .with_context(|| format!("cannot run {engine}"))?;
        let mut it = Self {
            engine,
            name,
            image: image.to_string(),
            first,
        };
        // It can be downloading the image.
        while !it.is_running() {
            if it.first.try_wait()?.is_some() {
                let why = std::fs::read(said).unwrap_or_default();
                bail!(
                    "{engine} cannot make a container of {image}: {}",
                    String::from_utf8_lossy(&why).trim_end()
                );
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        Ok(it)
    }

    fn is_running(&self) -> bool {
        Command::new(self.engine)
            .args(["container", "inspect", "--format", "{{.State.Running}}"])
            .arg(&self.name)
            .output()
            .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).trim() == "true")
    }

    fn gate(&self, cwd: &Path, args: &[OsString], out: Stdio) -> Result<Output> {
        // The one that made the copy, or the one of the image when it is for another system.
        let script = format!(
            "r=/{OURS}/cargo-riir; \"$r\" --version >/dev/null 2>&1 || r=$(command -v cargo-riir) || {{ \
             echo \"this cargo-riir does not run in the image, and the image has none: use the static build for Linux, or install it there\" >&2; exit 2; }}; \
             [ \"$(\"$r\" --version)\" = \"$0\" ] || {{ echo \"the image has $(\"$r\" --version), and this is $0\" >&2; exit 2; }}; \
             exec \"$r\" \"$@\""
        );
        let mut command = Command::new(self.engine);
        command.arg("exec");
        if std::env::var_os("NO_COLOR").is_some() {
            command.args(["--env", "NO_COLOR=1"]);
        }
        command
            .arg("--workdir")
            .arg(cwd)
            .args([&self.name, "sh", "-c", &script])
            .arg(concat!("cargo-riir ", env!("CARGO_PKG_VERSION")))
            .args(args)
            .stdin(Stdio::null())
            .stdout(out)
            .stderr(Stdio::inherit())
            .spawn()
            .and_then(Child::wait_with_output)
            .with_context(|| format!("cannot run the gate in {}", self.image))
    }

    fn copy(&self, from: &str, to: &str) -> Result<Output> {
        Command::new(self.engine)
            .args(["cp", from, to])
            .output()
            .with_context(|| format!("cannot run {}", self.engine))
    }

    fn has(&self, path: &Path) -> Result<bool> {
        let script = "if [ -e \"$0\" ]; then echo yes; else echo no; fi";
        let out = Command::new(self.engine)
            .args(["exec", &self.name, "sh", "-c", script])
            .arg(path)
            .output()?;
        match String::from_utf8_lossy(&out.stdout).trim() {
            "yes" => Ok(true),
            "no" => Ok(false),
            _ => bail!(
                "the container does not answer, so what the gate wrote is lost: {}",
                String::from_utf8_lossy(&out.stderr).trim_end()
            ),
        }
    }

    fn put(&self, stage: &Path) -> Result<()> {
        let from = format!("{}/.", stage.display());
        let out = self.copy(&from, &format!("{}:/", self.name))?;
        if !out.status.success() {
            bail!(
                "cannot copy the project into the container: {}",
                String::from_utf8_lossy(&out.stderr).trim_end()
            );
        }
        Ok(())
    }
}

/// What the gate wrote down: which unit passed, what is ported, the inputs that it found. Only what
/// it changed, and nothing over what somebody changed here meanwhile.
fn bring_back(container: &Container, dir: &Path, before: &Path, back: &Path) -> Result<()> {
    std::fs::create_dir(back)?;
    let mut lost = Vec::new();
    for name in LEFT {
        let from = format!("{}:{}", container.name, dir.join(name).display());
        let to = back.join(name);
        // It is not there when the gate had nothing to write. An engine that does not answer is
        // another thing.
        if container.has(&dir.join(name))? {
            let out = container.copy(&from, &to.to_string_lossy())?;
            if !out.status.success() {
                bail!(
                    "cannot bring {name} back from the container, so what the gate wrote in it is lost: {}",
                    String::from_utf8_lossy(&out.stderr).trim_end()
                );
            }
            merge(&to, &before.join(name), &dir.join(name), &mut lost)
                .with_context(|| format!("cannot write {}", dir.join(name).display()))?;
        }
    }
    if let Some(first) = lost.first() {
        bail!(
            "{} changed here while the gate ran, so what the gate wrote in it is lost: run it again",
            first.display()
        );
    }
    Ok(())
}

fn merge(new: &Path, old: &Path, to: &Path, lost: &mut Vec<PathBuf>) -> std::io::Result<()> {
    let meta = std::fs::symlink_metadata(new)?;
    if meta.is_dir() {
        if std::fs::symlink_metadata(to).is_ok_and(|m| !m.is_dir()) {
            lost.push(to.to_path_buf());
            return Ok(());
        }
        for entry in std::fs::read_dir(new)? {
            let name = entry?.file_name();
            merge(&new.join(&name), &old.join(&name), &to.join(&name), lost)?;
        }
    } else if meta.is_file() {
        let (now, was) = (std::fs::read(new)?, std::fs::read(old).ok());
        if was.as_ref() == Some(&now) {
            return Ok(());
        }
        let here = std::fs::symlink_metadata(to);
        let same = match &here {
            Ok(m) => m.is_file() && std::fs::read(to).ok() == was,
            Err(_) => was.is_none(),
        };
        if same {
            if let Some(parent) = to.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(to, now)?;
        } else if std::fs::read(to).ok().as_ref() != Some(&now) {
            lost.push(to.to_path_buf());
        }
    }
    Ok(())
}

/// A copy of the plain files.
fn keep(from: &Path, to: &Path) -> std::io::Result<()> {
    let meta = std::fs::symlink_metadata(from)?;
    if meta.is_dir() {
        std::fs::create_dir_all(to)?;
        for entry in std::fs::read_dir(from)? {
            let entry = entry?;
            keep(&entry.path(), &to.join(entry.file_name()))?;
        }
    } else if meta.is_file() {
        std::fs::copy(from, to)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn the_run_inside_has_the_same_arguments_and_nothing_from_outside() {
        let dir = Scratch::new().unwrap();
        let top = dir.0.join("top");
        std::fs::create_dir(&top).unwrap();
        std::fs::write(dir.0.join("out"), "").unwrap();
        std::os::unix::fs::symlink(&top, dir.0.join("link")).unwrap();
        let ask = |args: &[&str]| {
            let args = args.iter().map(OsString::from).collect();
            same_arguments(args, &top, &top)
        };
        let given = ["gate", "--container", "x", "--unit", "a", "--container=y"];
        assert_eq!(ask(&given).unwrap(), ["gate", "--unit", "a"]);
        let link = dir.0.join("link").display().to_string();
        assert_eq!(ask(&[&link]).unwrap(), [top.as_os_str()]);
        assert!(ask(&["../out"]).is_err());
        assert!(ask(&[&format!("--original={}/out", dir.0.display())]).is_err());

        let toml = |text: &str| {
            std::fs::write(top.join("riir.toml"), text).unwrap();
            stays_inside(&top, &top)
        };
        assert!(toml("args = \"--top 2 ../out\"").is_err());
        std::fs::create_dir(dir.0.join("a b")).unwrap();
        for bad in [
            r#"args = "'../a b'""#,
            r#"args = '../a\ b'"#,
            r#"stdin = "../a b""#,
            r#"old = "sh -c 'cat \"../a b\"'""#,
            r#"old = "x --file=../out""#,
        ] {
            assert!(toml(bad).is_err(), "{bad}");
        }
        for good in [
            "args = \"../nothing /usr/bin/env a/b\" # ../out",
            "old = \"env TMPDIR=/tmp python3 a\"",
        ] {
            assert!(toml(good).is_ok(), "{good}");
        }
        assert!(lead_out(&[top.join("riir.toml")], &top).is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn neither_a_pipe_nor_a_build_is_copied() {
        let dir = Scratch::new().unwrap();
        let (from, to) = (dir.0.join("from"), dir.0.join("to"));
        std::fs::create_dir_all(from.join("target")).unwrap();
        std::fs::create_dir_all(&to).unwrap();
        std::fs::write(from.join("target/CACHEDIR.TAG"), "").unwrap();
        std::fs::write(from.join("a"), "new").unwrap();
        let _socket = std::os::unix::net::UnixListener::bind(from.join("s")).unwrap();
        copy(&from, &to, &mut Vec::new()).unwrap();
        assert_eq!(std::fs::read_dir(&to).unwrap().count(), 1);
    }

    #[test]
    fn only_what_the_gate_changed_comes_back() {
        let dir = Scratch::new().unwrap();
        let [new, old, here] = ["new", "old", "here"].map(|n| dir.0.join(n));
        for (at, files) in [
            (
                &new,
                [("same", "1"), ("gate", "2"), ("both", "2"), ("added", "2")].as_slice(),
            ),
            (&old, &[("same", "1"), ("gate", "1"), ("both", "1")]),
            (&here, &[("same", "mine"), ("gate", "1"), ("both", "mine")]),
        ] {
            std::fs::create_dir(at).unwrap();
            for (name, text) in files {
                std::fs::write(at.join(name), text).unwrap();
            }
        }
        let mut lost = Vec::new();
        merge(&new, &old, &here, &mut lost).unwrap();
        let has = |name: &str| std::fs::read_to_string(here.join(name)).unwrap();
        assert_eq!(
            [has("same"), has("gate"), has("both"), has("added")],
            ["mine", "2", "mine", "2"]
        );
        assert_eq!(lost, [here.join("both")]);
    }
}
