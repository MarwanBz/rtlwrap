//! `rtlwrap install`: the wrapper takes the agents' own names, in a folder that
//! comes first on PATH. Shortcuts, scripts and tools that look for "claude"
//! keep working, and the wrapper then runs the real program.
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

const AGENTS: &[&str] = &["claude", "opencode", "codex", "gemini"];
const LINE: &str =
    "export PATH=\"$HOME/.rtlwrap/bin:$PATH\" # rtlwrap: readable Arabic in terminal apps";
const FISH: &str = "set -gx PATH $HOME/.rtlwrap/bin $PATH
";

fn home() -> PathBuf {
    PathBuf::from(env::var_os("HOME").expect("rtlwrap: HOME is not set"))
}
fn is_program(p: &Path) -> bool {
    p.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}
/// The real program behind a name, never one of our own copies.
pub fn find(name: &str) -> Option<PathBuf> {
    if name.contains('/') {
        return Some(name.into());
    }
    // Skip our own folder however we were reached, or we would run ourselves.
    let own = home().join(".rtlwrap/bin");
    let here = env::current_exe()
        .ok()
        .and_then(|p| fs::canonicalize(p.parent()?).ok());
    env::split_paths(&env::var_os("PATH")?)
        // A relative entry would run whatever sits in the current folder.
        .filter(|d| {
            d.is_absolute() && *d != own && (here.is_none() || fs::canonicalize(d).ok() != here)
        })
        .map(|d| d.join(name))
        .find(|p| is_program(p))
}

/// Startup files for the shell in use.
fn startup_files(shell: &str) -> Vec<PathBuf> {
    match shell.rsplit('/').next() {
        Some("bash") => {
            // Login shells read only the first of these that exists, and a new
            // .bash_profile would hide the others.
            let login = [".bash_profile", ".bash_login", ".profile"].map(|f| home().join(f));
            let mut files = vec![home().join(".bashrc")];
            match login.iter().find(|p| p.exists()) {
                Some(p) => files.push(p.clone()),
                None if cfg!(target_os = "macos") => files.push(login[0].clone()),
                None => {}
            }
            files
        }
        _ => vec![env::var_os("ZDOTDIR")
            .map_or_else(home, PathBuf::from)
            .join(".zshrc")],
    }
}
fn fish_file() -> PathBuf {
    home().join(".config/fish/conf.d/rtlwrap.fish")
}

fn add_line(rc: &Path) -> io::Result<()> {
    use io::Write;
    let text = match fs::read_to_string(rc) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        r => r?,
    };
    if text.lines().any(|l| l == LINE) {
        return Ok(());
    }
    let gap = if text.is_empty() || text.ends_with('\n') {
        ""
    } else {
        "\n"
    };
    let mut f = fs::OpenOptions::new().append(true).create(true).open(rc)?;
    writeln!(f, "{gap}{LINE}")
}
fn remove_line(rc: &Path) -> io::Result<()> {
    // Follow links, so a dotfiles setup keeps its link.
    let Ok(rc) = fs::canonicalize(rc) else {
        return Ok(());
    };
    let text = fs::read_to_string(&rc)?;
    let kept: String = text
        .split_inclusive('\n')
        .filter(|l| l.trim_end() != LINE)
        .collect();
    if kept != text {
        fs::write(&rc, kept)?;
    }
    Ok(())
}

/// Wrap the known agents found on PATH, plus any other program named.
pub fn install(extra: &[String]) -> io::Result<()> {
    let bin = home().join(".rtlwrap/bin");
    let me = env::current_exe()?;
    if let Some(bad) = extra.iter().find(|n| n.contains('/') || find(n).is_none()) {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("{bad}: command not found"),
        ));
    }
    fs::create_dir_all(&bin)?;
    let mut names: Vec<&str> = AGENTS
        .iter()
        .copied()
        .filter(|n| find(n).is_some())
        .collect();
    names.extend(
        extra
            .iter()
            .map(String::as_str)
            .filter(|n| !AGENTS.contains(n)),
    );
    for name in names.iter().chain([&"rtlwrap"]) {
        // Replace by rename, so copies that are running stay intact.
        let tmp = bin.join(format!(".{name}.new"));
        fs::copy(&me, &tmp)?;
        fs::rename(&tmp, bin.join(name))?;
    }
    let shell = env::var("SHELL").unwrap_or_default();
    if shell.ends_with("/fish") {
        fs::create_dir_all(fish_file().parent().unwrap())?;
        fs::write(fish_file(), FISH)?;
    } else {
        for rc in startup_files(&shell) {
            add_line(&rc)?;
        }
    }
    println!("Done: {}. Open a new tab to use it.", names.join(", "));
    println!("Undo with: rtlwrap uninstall");
    Ok(())
}

pub fn uninstall() -> io::Result<()> {
    for shell in ["zsh", "bash"] {
        for rc in startup_files(shell) {
            remove_line(&rc)?;
        }
    }
    let _ = fs::remove_file(fish_file());
    match fs::remove_dir_all(home().join(".rtlwrap")) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => println!("Removed. Open a new tab."),
    }
    Ok(())
}
