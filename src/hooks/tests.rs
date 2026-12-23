use super::guarded::{Protected, normalize};
use super::shell;
use std::path::{Path, PathBuf};

fn protected() -> Protected {
    Protected {
        frozen: vec![PathBuf::from("/p/riir.toml")],
        append_only: vec![PathBuf::from("/p/corpus")],
    }
}

#[test]
fn normalizes_without_the_disk() {
    assert_eq!(
        normalize(Path::new("/p/./a/../riir.toml")),
        Path::new("/p/riir.toml")
    );
}

#[test]
fn a_quoted_word_is_still_a_word() {
    let p = protected();
    let v = shell::verdict("echo \"x\" > '/p/riir.toml'", Path::new("/p"), &p);
    assert!(v.is_some());
    assert!(shell::verdict("echo stash > /p/notes.txt", Path::new("/p"), &p).is_none());
}

#[test]
fn options_before_the_git_subcommand_do_not_hide_it() {
    let p = protected();
    assert!(shell::verdict("git -c core.x=1 -C /p stash", Path::new("/p"), &p).is_some());
}
