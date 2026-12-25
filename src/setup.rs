//! `rtlwrap install`: the wrapper takes the agents' own names, in a folder that
//! comes first on PATH. Shortcuts, scripts and tools that look for "claude"
//! keep working, and the wrapper then runs the real program.
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

const AGENTS: &[&str] = &["claude", "opencode", "codex", "gemini"];
const LINE: &str =
    "export PATH=\"$HOME/.rtlwrap/bin:$PATH\" # rtlwrap: readable Arabic in terminal apps";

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
        .filter(|d| *d != own && (here.is_none() || fs::canonicalize(d).ok() != here))
        .map(|d| d.join(name))
        .find(|p| is_program(p))
}

pub fn install() -> io::Result<()> {
    let bin = home().join(".rtlwrap/bin");
    let me = env::current_exe()?;
    fs::create_dir_all(&bin)?;
    let mut done = vec![];
    for name in AGENTS
        .iter()
        .filter(|n| find(n).is_some())
        .chain([&"rtlwrap"])
    {
        // Replace by rename, so copies that are running stay intact.
        let tmp = bin.join(format!(".{name}.new"));
        fs::copy(&me, &tmp)?;
        fs::rename(&tmp, bin.join(name))?;
        if *name != "rtlwrap" {
            done.push(*name);
        }
    }
    let rc = home().join(".zshrc");
    let text = match fs::read_to_string(&rc) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        r => r?,
    };
    if !text.lines().any(|l| l == LINE) {
        use io::Write;
        let gap = if text.is_empty() || text.ends_with('\n') {
            ""
        } else {
            "\n"
        };
        let mut f = fs::OpenOptions::new().append(true).create(true).open(&rc)?;
        writeln!(f, "{gap}{LINE}")?;
    }
    println!(
        "Done: {}. Open a new tab to use it. Undo with: rtlwrap uninstall",
        done.join(", ")
    );
    Ok(())
}

pub fn uninstall() -> io::Result<()> {
    let rc = fs::canonicalize(home().join(".zshrc"))?;
    let text = fs::read_to_string(&rc)?;
    let kept: String = text
        .split_inclusive('\n')
        .filter(|l| l.trim_end() != LINE)
        .collect();
    if kept != text {
        fs::write(&rc, kept)?;
    }
    let bin = home().join(".rtlwrap/bin");
    for name in AGENTS.iter().chain(&["rtlwrap"]) {
        let _ = fs::remove_file(bin.join(name));
    }
    let _ = fs::remove_dir(&bin);
    let _ = fs::remove_dir(home().join(".rtlwrap"));
    println!("Removed. Open a new tab.");
    Ok(())
}
