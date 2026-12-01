//! `jcode clean` — delete generated state to reclaim disk space.
//!
//! Sessions, their metadata index, caches and logs all live under the jcode
//! home (`$JCODE_HOME` or `~/.jcode`). None of it is source of truth: sessions
//! are transcripts, the metadata database is an index, caches are refetched and
//! logs are diagnostics. Credentials and config are never touched.
//!
//! The command reports what it will remove, prints the total, and only deletes
//! after an explicit confirmation (or `--yes`). `--dry-run` stops after the
//! report.

use anyhow::Result;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// One logical group of generated state.
struct Group {
    label: &'static str,
    /// Files and directories owned by this group. Directories are removed with
    /// their contents, but the group's own parent directory is kept.
    paths: Vec<PathBuf>,
}

fn jcode_home() -> Option<PathBuf> {
    std::env::var_os("JCODE_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .or_else(|| std::env::var_os("USERPROFILE"))
                .map(|home| PathBuf::from(home).join(".jcode"))
        })
}

fn size_of(path: &Path) -> u64 {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return 0;
    };
    if meta.is_file() {
        return meta.len();
    }
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    entries.flatten().map(|entry| size_of(&entry.path())).sum()
}

fn human(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "K", "M", "G"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// Every regular file directly inside `dir` (no recursion into subdirectories).
fn files_in(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .collect()
}

fn groups(home: &Path, sessions: bool, cache: bool, logs: bool) -> Vec<Group> {
    let mut groups = Vec::new();

    if sessions {
        let sessions_dir = home.join("sessions");
        let mut paths = files_in(&sessions_dir);
        // Per-session edit counters and any nested journals.
        let edit_stats = sessions_dir.join("edit-stats");
        if edit_stats.exists() {
            paths.push(edit_stats);
        }
        for entry in [
            "session-metadata-v1.sqlite3",
            "session-metadata-v1.sqlite3-wal",
            "session-metadata-v1.sqlite3-shm",
        ] {
            let path = home.join(entry);
            if path.exists() {
                paths.push(path);
            }
        }
        paths.extend(files_in(&home.join("active_pids")));
        groups.push(Group {
            label: "sessions",
            paths,
        });
    }

    if cache {
        let cache_dir = home.join("cache");
        let mut paths = files_in(&cache_dir);
        paths.retain(|path| path.is_file());
        groups.push(Group {
            label: "cache",
            paths,
        });
    }

    if logs {
        let logs_dir = home.join("logs");
        let mut paths = files_in(&logs_dir);
        let memory = logs_dir.join("memory");
        if memory.exists() {
            paths.push(memory);
        }
        groups.push(Group {
            label: "logs",
            paths,
        });
    }

    groups
}

fn remove(path: &Path) -> io::Result<()> {
    if path.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

pub(crate) fn run(
    sessions: bool,
    cache: bool,
    logs: bool,
    all: bool,
    dry_run: bool,
    yes: bool,
) -> Result<()> {
    let Some(home) = jcode_home() else {
        anyhow::bail!("cannot locate the jcode home directory");
    };
    if !home.exists() {
        println!("nothing to clean: {} does not exist", home.display());
        return Ok(());
    }

    // With no explicit selection, clean everything: that is what a bare
    // `jcode clean` is expected to do.
    let explicit = sessions || cache || logs;
    let (sessions, cache, logs) = if all || !explicit {
        (true, true, true)
    } else {
        (sessions, cache, logs)
    };

    let groups = groups(&home, sessions, cache, logs);
    let mut total = 0u64;
    let mut plan: Vec<(&'static str, Vec<PathBuf>, u64)> = Vec::new();
    for group in groups {
        let mut bytes = 0u64;
        let mut kept = Vec::new();
        for path in group.paths {
            let size = size_of(&path);
            if size == 0 && !path.exists() {
                continue;
            }
            bytes += size;
            kept.push(path);
        }
        if kept.is_empty() {
            continue;
        }
        total += bytes;
        plan.push((group.label, kept, bytes));
    }

    if plan.is_empty() {
        println!("nothing to clean under {}", home.display());
        return Ok(());
    }

    println!("jcode home: {}", home.display());
    for (label, paths, bytes) in &plan {
        println!("  {label:<9} {:>8}  ({} item(s))", human(*bytes), paths.len());
    }
    println!("  total     {:>8}", human(total));

    if dry_run {
        println!("\n--dry-run: nothing deleted");
        return Ok(());
    }

    if !yes {
        print!("\nDelete the items above? Running sessions keep their state in memory but will not survive a restart. Type \"clean\" to confirm: ");
        io::stdout().flush()?;
        let mut answer = String::new();
        io::stdin().read_line(&mut answer)?;
        if answer.trim() != "clean" {
            println!("aborted");
            return Ok(());
        }
    }

    let mut removed = 0u64;
    let mut failures = 0usize;
    for (_, paths, _) in &plan {
        for path in paths {
            match remove(path) {
                Ok(()) => removed += 1,
                Err(error) => {
                    failures += 1;
                    eprintln!("could not remove {}: {error}", path.display());
                }
            }
        }
    }

    println!("\nremoved {removed} item(s)");
    if failures > 0 {
        eprintln!("{failures} item(s) could not be removed");
    }
    Ok(())
}
