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
use std::process::{Command, ExitCode, Stdio};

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
    if cfg!(windows) {
        bail!("--container needs Linux or macOS: on Windows, run it in WSL");
    }
    if image.is_empty() || image.starts_with('-') {
        bail!("{image:?} is not the name of an image");
    }
    let engine = engine()?;
    let dir = dir
        .canonicalize()
        .with_context(|| format!("there is no {}", dir.display()))?;
    let top = top_of(&dir)?;
    let scratch = crate::diff::fresh_temp_dir()?;
    let stage = scratch.0.join("root");
    let ours = stage.join(OURS);
    std::fs::create_dir_all(ours.join("cargo"))?;
    std::fs::create_dir_all(ours.join("home"))?;

    eprintln!("copying {} for {image}, without network…", top.display());
    let copied = stage.join(top.strip_prefix("/").unwrap_or(&top));
    std::fs::create_dir_all(&copied)?;
    copy(&top, &copied).with_context(|| format!("cannot copy {}", top.display()))?;
    let place = dir.strip_prefix(&top)?;
    let old = scratch.0.join("base");
    let old = check_out(&copied, base, &old).then(|| old.join(place));
    vendor(&copied.join(place), old.as_deref(), &ours)?;
    let exe = std::env::current_exe().context("cannot find cargo-riir")?;
    std::fs::copy(exe, ours.join("cargo-riir")).context("cannot copy cargo-riir")?;

    let cwd = std::env::current_dir()?;
    let cwd = cwd.canonicalize().unwrap_or(cwd);
    let container = Container::create(engine, image, &cwd, &owner(&stage)?)?;
    container.put(&stage)?;
    let status = Command::new(engine)
        .args(["start", "--attach", &container.id])
        .stdin(Stdio::null())
        .status()
        .with_context(|| format!("cannot run {engine}"))?;
    let code = status.code().unwrap_or(2);
    if !(0..=2).contains(&code) {
        bail!("the container of {image} ended with {code}, and no verdict");
    }
    bring_back(&container, &dir, &scratch.0.join("back"))?;
    Ok(ExitCode::from(u8::try_from(code).unwrap_or(2)))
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

/// The arguments of this run, without `--container`.
fn same_arguments(all: impl Iterator<Item = OsString>) -> Vec<OsString> {
    let mut kept = Vec::new();
    let mut value = false;
    for one in all {
        let text = one.to_string_lossy();
        if std::mem::take(&mut value) || text.starts_with("--container=") {
            continue;
        }
        if text == "--container" {
            value = true;
            continue;
        }
        kept.push(one);
    }
    kept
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

/// Files, folders and links. Not a pipe or a socket, nor what cargo built.
fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let (source, target) = (entry.path(), to.join(entry.file_name()));
        let meta = std::fs::symlink_metadata(&source)?;
        if meta.is_dir() {
            if source.join("CACHEDIR.TAG").is_file() {
                continue;
            }
            std::fs::create_dir_all(&target)?;
            copy(&source, &target)?;
            std::fs::set_permissions(&target, meta.permissions())?;
        } else if meta.is_symlink() {
            #[cfg(unix)]
            std::os::unix::fs::symlink(std::fs::read_link(&source)?, &target)?;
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

struct Container {
    engine: &'static str,
    id: String,
}

impl Drop for Container {
    fn drop(&mut self) {
        let _ = Command::new(self.engine)
            .args(["rm", "--force", &self.id])
            .output();
    }
}

impl Container {
    fn create(engine: &'static str, image: &str, cwd: &Path, user: &str) -> Result<Self> {
        // The one that made the copy, or the one of the image when it is for another system.
        let script = format!(
            "r=/{OURS}/cargo-riir; \"$r\" --version >/dev/null 2>&1 || r=$(command -v cargo-riir) || {{ \
             echo \"this cargo-riir does not run in the image, and the image has none: use the static build for Linux, or install it there\" >&2; exit 2; }}; \
             [ \"$(\"$r\" --version)\" = \"$0\" ] || {{ echo \"the image has $(\"$r\" --version), and this is $0\" >&2; exit 2; }}; \
             exec \"$r\" \"$@\""
        );
        let mut command = Command::new(engine);
        command
            .args(["create", "--network", "none", "--init"])
            .args(["--cap-drop", "ALL", "--security-opt", "no-new-privileges"])
            // The copy keeps its owner, and git reads only a repository of who runs it.
            .args(["--user", user, "--label", "cargo-riir"])
            .args(["--env", &format!("CARGO_HOME=/{OURS}/cargo")])
            .args(["--env", "CARGO_NET_OFFLINE=true", "--env"])
            .arg(format!("HOME=/{OURS}/home"))
            .args(["--env", &format!("{NOTE_ENV}={image}")]);
        if std::env::var_os("NO_COLOR").is_some() {
            command.args(["--env", "NO_COLOR=1"]);
        }
        let out = command
            .arg("--workdir")
            .arg(cwd)
            .args(["--entrypoint", "sh", image, "-c", &script])
            .arg(concat!("cargo-riir ", env!("CARGO_PKG_VERSION")))
            .args(same_arguments(std::env::args_os().skip(1)))
            .output()
            .with_context(|| format!("cannot run {engine}"))?;
        if !out.status.success() {
            bail!(
                "{engine} cannot make a container of {image}: {}",
                String::from_utf8_lossy(&out.stderr).trim_end()
            );
        }
        let id = String::from_utf8_lossy(&out.stdout);
        let id = id.lines().last().unwrap_or_default().trim().to_string();
        Ok(Self { engine, id })
    }

    fn copy(&self, from: &str, to: &str) -> Result<std::process::Output> {
        Command::new(self.engine)
            .args(["cp", from, to])
            .output()
            .with_context(|| format!("cannot run {}", self.engine))
    }

    fn put(&self, stage: &Path) -> Result<()> {
        let from = format!("{}/.", stage.display());
        let out = self.copy(&from, &format!("{}:/", self.id))?;
        if !out.status.success() {
            bail!(
                "cannot copy the project into the container: {}",
                String::from_utf8_lossy(&out.stderr).trim_end()
            );
        }
        Ok(())
    }
}

/// What the gate wrote down: which unit passed, what is ported, the inputs that it found.
fn bring_back(container: &Container, dir: &Path, back: &Path) -> Result<()> {
    std::fs::create_dir_all(back)?;
    for name in LEFT {
        let from = format!("{}:{}", container.id, dir.join(name).display());
        let to = back.join(name);
        // It is not there when the gate had nothing to write.
        if container
            .copy(&from, &to.to_string_lossy())?
            .status
            .success()
        {
            replace(&to, &dir.join(name))
                .with_context(|| format!("cannot write {}", dir.join(name).display()))?;
        }
    }
    Ok(())
}

/// Only plain files, and never through a link: the port could have left one there.
fn replace(from: &Path, to: &Path) -> std::io::Result<()> {
    let meta = std::fs::symlink_metadata(from)?;
    let now = std::fs::symlink_metadata(to);
    if meta.is_dir() {
        if now.is_ok_and(|m| !m.is_dir()) {
            return Ok(());
        }
        std::fs::create_dir_all(to)?;
        for entry in std::fs::read_dir(from)? {
            let entry = entry?;
            replace(&entry.path(), &to.join(entry.file_name()))?;
        }
    } else if meta.is_file() && now.map_or(true, |m| m.is_file()) {
        let text = std::fs::read(from)?;
        if std::fs::read(to).ok().as_deref() != Some(&text) {
            std::fs::write(to, text)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_run_inside_has_the_same_arguments() {
        let given = [
            "riir",
            "gate",
            "--container",
            "x",
            "--unit",
            "a",
            "--container=y",
        ];
        let kept = same_arguments(given.iter().map(OsString::from));
        assert_eq!(kept, ["riir", "gate", "--unit", "a"]);
    }

    #[cfg(unix)]
    #[test]
    fn neither_a_pipe_nor_a_build_is_copied_and_no_link_is_followed() {
        use std::os::unix::net::UnixListener;
        let dir = crate::diff::fresh_temp_dir().unwrap();
        let (from, to) = (dir.0.join("from"), dir.0.join("to"));
        std::fs::create_dir_all(from.join("target")).unwrap();
        std::fs::create_dir_all(&to).unwrap();
        std::fs::write(from.join("target/CACHEDIR.TAG"), "").unwrap();
        std::fs::write(from.join("a"), "new").unwrap();
        let _socket = UnixListener::bind(from.join("s")).unwrap();
        copy(&from, &to).unwrap();
        let names: Vec<_> = std::fs::read_dir(&to).unwrap().flatten().collect();
        assert_eq!(names.len(), 1);

        let other = dir.0.join("other");
        std::fs::write(&other, "mine").unwrap();
        std::fs::remove_file(to.join("a")).unwrap();
        std::os::unix::fs::symlink(&other, to.join("a")).unwrap();
        replace(&from.join("a"), &to.join("a")).unwrap();
        assert_eq!(std::fs::read_to_string(&other).unwrap(), "mine");
    }
}
