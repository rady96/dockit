//! Browses shared storage and copies files both ways. Nothing is overwritten on either side.

use crate::{
    backup::{Job, Phone, Progress},
    wireless::command,
};
use serde::Serialize;
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
    time::Duration,
};

pub const HOME: &str = "/sdcard";

#[derive(Clone, Serialize, PartialEq, Debug)]
pub struct Entry {
    name: String,
    folder: bool,
    bytes: f64,
    /// Seconds since 1970.
    changed: f64,
}

/// One word for the phone's shell, whatever the name contains.
pub fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// Only paths inside shared storage, and only names that fit on one line.
pub fn allowed(path: &str) -> bool {
    path.strip_prefix(HOME)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        && !path.split('/').any(|part| part == "..")
        && !path.contains(char::is_control)
}

pub fn list_script(path: &str) -> String {
    format!(
        "cd {} && find . -mindepth 1 -maxdepth 1 -exec stat -c '%F/%s/%Y/%n' {{}} + ; echo DOCKIT-DONE",
        quote(path)
    )
}

/// Folders first, then by name. None if the phone did not finish the answer.
pub fn parse_list(out: &str) -> Option<Vec<Entry>> {
    let body = out.trim_end().strip_suffix("DOCKIT-DONE")?;
    let mut entries: Vec<Entry> = body
        .lines()
        .filter_map(|line| {
            let mut parts = line.splitn(4, '/');
            let (kind, size, changed) = (parts.next()?, parts.next()?, parts.next()?);
            Some(Entry {
                folder: kind == "directory",
                bytes: size.parse().ok()?,
                changed: changed.parse().ok()?,
                name: parts.next()?.strip_prefix("./")?.into(),
            })
        })
        .collect();
    entries.sort_by_key(|e| (!e.folder, e.name.to_lowercase()));
    Some(entries)
}

/// Runs a script on the phone and returns everything it printed, once it printed all of it.
pub fn shell(phone: &Phone, job: &Job, script: &str) -> Result<String, String> {
    let mut child = command(&phone.adb)
        .args(["-s", &phone.serial, "shell"])
        .arg(format!("{script}\necho DOCKIT-DONE"))
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("adb did not start: {e}"))?;
    let mut out = child.stdout.take().expect("piped");
    job.hold(child)?;
    let mut bytes = vec![];
    let read = out.read_to_end(&mut bytes);
    job.release();
    job.check()?;
    read.ok()
        .and_then(|_| {
            let text = String::from_utf8_lossy(&bytes).replace("\r\n", "\n");
            Some(text.trim_end().strip_suffix("DOCKIT-DONE")?.to_string())
        })
        .ok_or("Lost contact with the phone".into())
}

/// Windows refuses some characters that Android allows in names.
fn windows_name(name: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| {
            if "<>:\"/\\|?*".contains(c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let clean = clean.trim_end_matches(['.', ' ']);
    if clean.is_empty() {
        "_".into()
    } else {
        clean.into()
    }
}

/// "photo.jpg", or "photo (2).jpg" when that is taken.
fn free_name(folder: &Path, name: &str) -> PathBuf {
    let (stem, end) = match name.rfind('.') {
        Some(dot) if dot > 0 => name.split_at(dot),
        _ => (name, ""),
    };
    std::iter::once(folder.join(name))
        .chain((2..).map(|n| folder.join(format!("{stem} ({n}){end}"))))
        .find(|path| path.symlink_metadata().is_err())
        .expect("endless names")
}

fn bytes_in(path: &Path) -> u64 {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => fs::read_dir(path)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| bytes_in(&e.path()))
            .sum(),
        Ok(m) => m.len(),
        Err(_) => 0,
    }
}

/// Runs one adb copy to its end. `look` is called now and then while it works.
fn copy(phone: &Phone, job: &Job, args: &[&str], mut look: impl FnMut()) -> Result<(), String> {
    let mut child = command(&phone.adb)
        .args(["-s", &phone.serial])
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("adb did not start: {e}"))?;
    let mut err = child.stderr.take().expect("piped");
    let problem = std::thread::spawn(move || {
        let mut text = vec![];
        let _ = err.read_to_end(&mut text);
        String::from_utf8_lossy(&text).into_owned()
    });
    job.hold(child)?;
    let ok = loop {
        if let Some(done) = job.finished() {
            break done;
        }
        std::thread::sleep(Duration::from_millis(300));
        look();
    };
    job.release();
    let problem = problem.join().unwrap_or_default();
    job.check()?;
    if ok {
        return Ok(());
    }
    let line = problem.lines().rfind(|l| !l.trim().is_empty());
    Err(line.map_or("Lost contact with the phone".into(), |l| {
        l.trim_start_matches("adb: error: ").into()
    }))
}

pub fn count(n: usize) -> String {
    if n == 1 {
        "1 item".into()
    } else {
        format!("{n} items")
    }
}

pub fn to_pc(
    phone: &Phone,
    job: &Arc<Job>,
    paths: &[String],
    folder: &Path,
    progress: Progress,
) -> Result<String, String> {
    for path in paths {
        let name = path.rsplit('/').next().unwrap_or_default();
        let target = free_name(folder, &windows_name(name));
        let text = target.to_str().ok_or("Cannot use this folder")?;
        let mut before = 0;
        let label = format!("Copying {name}");
        let mut look = || {
            let now = bytes_in(&target);
            progress(&label, now.saturating_sub(before));
            before = before.max(now);
        };
        let result = copy(phone, job, &["pull", "-a", path, text], &mut look);
        look();
        if let Err(e) = result {
            // The name was free a moment ago, so this is only our own unfinished copy.
            let _ = if target.is_dir() {
                fs::remove_dir_all(&target)
            } else {
                fs::remove_file(&target)
            };
            return Err(e);
        }
    }
    Ok(format!(
        "Copied {} to {}",
        count(paths.len()),
        folder.display()
    ))
}

pub fn to_phone(
    phone: &Phone,
    job: &Arc<Job>,
    files: &[PathBuf],
    folder: &str,
    progress: Progress,
) -> Result<String, String> {
    let (mut sent, mut there) = (0, 0);
    for file in files {
        let name = file
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("This file name cannot be used")?;
        let local = file.to_str().ok_or("This file name cannot be used")?;
        let target = format!("{folder}/{name}");
        let taken = shell(
            phone,
            job,
            &format!("[ -e {} ] && echo taken", quote(&target)),
        )?;
        if taken.contains("taken") {
            there += 1;
            continue;
        }
        progress(&format!("Sending {name}"), 0);
        if let Err(e) = copy(phone, job, &["push", local, &target], || ()) {
            // The job may be stopped, and tidying up must still run.
            let _ = shell(phone, &Job::default(), &format!("rm -f {}", quote(&target)));
            return Err(e);
        }
        progress(&format!("Sending {name}"), bytes_in(file));
        sent += 1;
    }
    Ok(match (sent, there) {
        (n, 0) => format!("Sent {}", count(n)),
        (0, t) => format!("Not sent, already on the phone: {t}"),
        (n, t) => format!("Sent {}, already on the phone: {t}", count(n)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_folders_first_and_needs_the_whole_answer() {
        let out = "regular file/12/1794829860/./b, c's.txt\ndirectory/3452/1767243634/./Zed\nregular empty file/0/1/./a\nDOCKIT-DONE\n";
        let list = parse_list(out).unwrap();
        let names: Vec<_> = list.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["Zed", "a", "b, c's.txt"]);
        assert_eq!((list[0].folder, list[2].bytes), (true, 12.0));
        assert!(parse_list("directory/3452/1767243634/./Zed\n").is_none());
    }

    #[test]
    fn paths_stay_inside_shared_storage_and_inside_quotes() {
        assert!(allowed("/sdcard") && allowed("/sdcard/a b/..c"));
        for bad in ["/data", "/sdcardx", "/sdcard/../data", "/sdcard/a\nb", ""] {
            assert!(!allowed(bad), "{bad}");
        }
        assert_eq!(quote("a'; rm -rf $HOME"), r"'a'\''; rm -rf $HOME'");
    }

    #[test]
    fn names_fit_windows_and_never_replace_a_file() {
        assert_eq!(windows_name("12:30?. "), "12_30_");
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        assert_eq!(free_name(here, "Cargo.toml"), here.join("Cargo (2).toml"));
        assert_eq!(free_name(here, "new.txt"), here.join("new.txt"));
    }
}
