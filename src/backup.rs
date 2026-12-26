//! Encrypted backups of shared storage. Files stream from the phone through `tar` straight into
//! the age format (https://age-encryption.org), so nothing unencrypted is written to this PC.
//! Without Dockit: `age -d photos.tar.age | tar -x`.

use crate::{debloat, files, overview, personal, wireless::command};
use age::secrecy::SecretString;
use base64::{Engine, prelude::BASE64_STANDARD};
use serde::Serialize;
use std::{
    fs::{self, File},
    io::{self, BufRead, BufReader, BufWriter, Read, Write},
    path::{Path, PathBuf},
    process::{Child, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

#[derive(Serialize)]
pub struct Part {
    name: &'static str,
    note: &'static str,
    /// Bytes, or the number of entries for contacts, messages and calls.
    size: f64,
    counted: bool,
}

#[derive(Serialize)]
pub struct Saved {
    id: String,
    name: String,
    phone: String,
    size: f64,
    locked: bool,
    parts: Vec<SavedPart>,
}

#[derive(Serialize)]
struct SavedPart {
    file: &'static str,
    name: &'static str,
}

/// An installed app that can go into a backup. Sizes are bytes.
#[derive(Clone, Serialize)]
pub struct App {
    pub package: String,
    app: f64,
    files: f64,
}

impl App {
    pub fn bytes(&self) -> f64 {
        self.app + self.files
    }
}

/// What the user picked for one backup.
pub struct Choice {
    /// Places in `KINDS`, below `FIXED`.
    pub kinds: Vec<usize>,
    pub packages: Vec<String>,
    /// Full paths in shared storage.
    pub paths: Vec<String>,
}

enum What {
    /// Shell that puts the paths to copy into "$@". Names never leave the phone's own shell.
    Shared(&'static str),
    /// Read entry by entry. Holds the table to count.
    Read(&'static str, fn(&Phone, &Job) -> Result<Vec<u8>, String>),
    Apps,
    AppFiles,
    Picked,
}

pub struct Kind {
    /// Without the last ending when the backup is not encrypted.
    file: &'static str,
    name: &'static str,
    note: &'static str,
    what: What,
}

impl Kind {
    fn plain_file(&self) -> &'static str {
        self.file.trim_end_matches(".age")
    }

    /// Where this kind is in a backup, encrypted or not.
    fn find(&self, backup: &Path) -> Option<PathBuf> {
        [self.file, self.plain_file()]
            .map(|f| backup.join(f))
            .into_iter()
            .find(|p| p.is_file())
    }
}

/// The kinds every phone has. The rest depend on picked apps and files.
pub const FIXED: usize = 6;
/// In the order they are restored: an app must be there before its files.
const KINDS: [Kind; 9] = [
    Kind {
        file: "photos.tar.age",
        name: "Photos and videos",
        note: "Camera, Pictures and Movies",
        what: What::Shared(
            "for d in DCIM Pictures Movies; do [ -d \"$d\" ] && set -- \"$@\" \"./$d\"; done",
        ),
    },
    Kind {
        file: "files.tar.age",
        name: "Downloads and other files",
        note: "Everything else in shared storage",
        what: What::Shared(
            "for d in * .[!.]*; do case \"$d\" in DCIM|Pictures|Movies|Android) ;; *) [ -e \"$d\" ] && set -- \"$@\" \"./$d\";; esac; done",
        ),
    },
    Kind {
        file: "media.tar.age",
        name: "Chat app media",
        note: "What apps like WhatsApp keep in shared storage",
        what: What::Shared("[ -d Android/media ] && set -- ./Android/media"),
    },
    Kind {
        file: "contacts.vcf.age",
        name: "Contacts",
        note: "Names, numbers, addresses and notes, without photos",
        what: What::Read(
            "content://com.android.contacts/contacts",
            personal::contacts,
        ),
    },
    Kind {
        file: "messages.xml.age",
        name: "Messages",
        note: "SMS texts, without picture messages and RCS chats",
        what: What::Read("content://sms", personal::messages),
    },
    Kind {
        file: "calls.xml.age",
        name: "Call history",
        note: "Numbers, times and lengths",
        what: What::Read("content://call_log/calls", personal::calls),
    },
    Kind {
        file: "apps.tar.age",
        name: "Apps",
        note: "",
        what: What::Apps,
    },
    Kind {
        file: "app-files.tar.age",
        name: "App files",
        note: "",
        what: What::AppFiles,
    },
    Kind {
        file: "picked.tar.age",
        name: "Picked files",
        note: "",
        what: What::Picked,
    },
];

const UNFINISHED: &str = ".incomplete";
/// scrypt cost 2^18, about a second and 256 MB for every passphrase guess.
const WORK_FACTOR: u8 = if cfg!(test) { 4 } else { 18 };
/// Follows the archive, so a dropped connection cannot pass for a finished one.
const TRAILER: usize = "DOCKIT 00000000\n".len();
const STOPPED: &str = "Stopped";

/// Phone name, its local time and the size of every kind. Only reads.
pub fn info_script() -> String {
    let mut script = String::from(
        "for p in ro.product.marketname ro.product.vendor.marketname ro.vendor.oplus.market.name ro.config.marketing_name \
ro.product.manufacturer ro.product.model; do echo \"$p: $(getprop $p)\"; done; cd /sdcard || exit 1; ",
    );
    for (i, kind) in KINDS.iter().enumerate() {
        script += &match kind.what {
            What::Shared(select) => format!(
                "set --; {select}; [ $# -gt 0 ] && echo \"size{i}: $(du -skc \"$@\" 2>/dev/null | tail -n 1)\"; "
            ),
            What::Read(table, _) => format!(
                "echo \"size{i}: $(content query --uri {table} --projection _id 2>/dev/null | grep -c '^Row: ')\"; "
            ),
            _ => continue,
        };
    }
    script
        + "kb() { du -skc \"$@\" 2>/dev/null | tail -n 1 | cut -f1; }; \
pm list packages -3 -f --user 0 | while IFS= read -r l; do l=${l#package:}; p=${l##*=}; f=${l%=*}; \
echo \"app-$p: $(kb \"${f%/*}\"/*.apk) $(kb Android/data/$p Android/obb/$p)\"; done; true"
}

/// Phone name, the size of every fixed kind, and the installed apps.
pub fn parse_info(out: &str) -> (String, [f64; FIXED], Vec<App>) {
    let values = overview::values(out);
    let size = |i: usize| {
        let kib = values
            .get(format!("size{i}").as_str())?
            .split_whitespace()
            .next()?;
        let unit = if matches!(KINDS[i].what, What::Shared(_)) {
            1024.0
        } else {
            1.0
        };
        Some(kib.parse::<f64>().ok()? * unit)
    };
    let mut apps: Vec<App> = values
        .iter()
        .filter_map(|(key, value)| {
            let package = key.strip_prefix("app-").filter(|p| debloat::plain(p))?;
            let mut kib = value
                .split_whitespace()
                .map(|n| n.parse().unwrap_or(0.0) * 1024.0);
            Some(App {
                package: package.into(),
                app: kib.next()?,
                files: kib.next().unwrap_or(0.0),
            })
        })
        .collect();
    apps.sort_by(|a, b| a.package.cmp(&b.package));
    (
        overview::phone_name(&values),
        std::array::from_fn(|i| size(i).unwrap_or(0.0)),
        apps,
    )
}

pub fn parts(sizes: &[f64; FIXED]) -> Vec<Part> {
    KINDS
        .iter()
        .zip(sizes)
        .map(|(k, &size)| Part {
            name: k.name,
            note: k.note,
            size,
            counted: matches!(k.what, What::Read(..)),
        })
        .collect()
}

fn settings_file() -> Option<PathBuf> {
    Some(
        PathBuf::from(std::env::var_os("APPDATA")?)
            .join("Dockit")
            .join("backup-folder.txt"),
    )
}

pub fn load_folder() -> PathBuf {
    let saved = settings_file()
        .and_then(|f| fs::read_to_string(f).ok())
        .map(PathBuf::from);
    // Not in Documents, because OneDrive often uploads that folder.
    saved.filter(|p| p.is_absolute()).unwrap_or_else(|| {
        PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join("Dockit backups")
    })
}

pub fn save_folder(folder: &Path) {
    // Losing this only means the default folder shows next time.
    if let (Some(file), Some(text)) = (settings_file(), folder.to_str()) {
        let _ = file.parent().map(fs::create_dir_all);
        let _ = fs::write(file, text);
    }
}

/// Finished backups in the folder, newest first.
pub fn list(folder: &Path) -> Vec<Saved> {
    let mut found: Vec<Saved> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let id = entry
                .file_name()
                .into_string()
                .ok()
                .filter(|n| !n.ends_with(UNFINISHED))?;
            let path = entry.path();
            let parts: Vec<_> = KINDS
                .iter()
                .filter(|k| k.find(&path).is_some())
                .map(|k| SavedPart {
                    file: k.file,
                    name: k.name,
                })
                .collect();
            if parts.is_empty() {
                return None;
            }
            let (name, phone) = describe(&id);
            Some(Saved {
                phone: phone.into(),
                size: size(&path, |_| true) as f64,
                locked: KINDS.iter().any(|k| path.join(k.file).is_file()),
                name,
                id,
                parts,
            })
        })
        .collect();
    found.sort_by(|a, b| b.id.cmp(&a.id));
    found
}

/// "2026-12-22 14-20-05 Pixel 8" becomes ("22 Dec 2026, 14:20", "Pixel 8").
fn describe(id: &str) -> (String, &str) {
    let mut words = id.splitn(3, ' ');
    match (words.next(), words.next(), words.next()) {
        (Some(day), Some(time), Some(phone)) if time.len() == 8 && time.is_ascii() => (
            format!("{}, {}", overview::date(day), time[..5].replace('-', ":")),
            phone,
        ),
        _ => (id.into(), "Unknown phone"),
    }
}

/// The phone supplies both texts, so only harmless characters may reach the file system.
pub fn folder_name(time: &str, phone: &str) -> String {
    let clean: String = format!("{} {}", time.trim(), phone.trim())
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .take(80)
        .collect();
    clean.trim().into()
}

/// Lets the window stop a running copy.
#[derive(Default)]
pub struct Job {
    stop: AtomicBool,
    child: Mutex<Option<Child>>,
}

impl Job {
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(child) = self.child.lock().unwrap().as_mut() {
            let _ = child.kill(); // unblocks a read or write that waits on the phone
        }
    }

    pub fn stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }

    /// None while the child still works, then whether it succeeded.
    pub fn finished(&self) -> Option<bool> {
        match self.child.lock().unwrap().as_mut()?.try_wait() {
            Ok(None) => None,
            Ok(Some(status)) => Some(status.success()),
            Err(_) => Some(false),
        }
    }

    pub fn check(&self) -> Result<(), String> {
        if self.stopped() {
            Err(STOPPED.into())
        } else {
            Ok(())
        }
    }

    pub fn hold(&self, child: Child) -> Result<(), String> {
        *self.child.lock().unwrap() = Some(child);
        // Stop may have come just before the child was stored.
        self.check().inspect_err(|_| self.release())
    }

    pub fn release(&self) {
        if let Some(mut child) = self.child.lock().unwrap().take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

pub struct Phone {
    pub adb: PathBuf,
    pub serial: String,
}

/// What is happening, and bytes handled since the last call.
pub type Progress<'a> = &'a mut dyn FnMut(&str, u64);

/// Returns the message to show when done. Without a passphrase nothing is encrypted.
pub fn run(
    phone: &Phone,
    job: &Arc<Job>,
    folder: &Path,
    name: &str,
    choice: &Choice,
    pass: Option<&SecretString>,
    progress: Progress,
) -> Result<String, String> {
    keep_awake();
    let finished = folder.join(name);
    let working = folder.join(format!("{name}{UNFINISHED}"));
    fs::create_dir_all(folder).map_err(|e| format!("Cannot use this folder: {e}"))?;
    if finished.exists() {
        return Err("A backup with this name already exists".into());
    }
    fs::create_dir(&working).map_err(|e| format!("Cannot use this folder: {e}"))?;

    let copy = || -> Result<u32, String> {
        let mut unread = 0;
        for (i, kind) in KINDS.iter().enumerate() {
            let target = working.join(if pass.is_some() {
                kind.file
            } else {
                kind.plain_file()
            });
            let source = match &kind.what {
                What::Shared(select) if choice.kinds.contains(&i) => tar_script("/sdcard", select),
                What::Read(_, read) if choice.kinds.contains(&i) => {
                    progress(&format!("Reading {}", kind.name.to_lowercase()), 0);
                    let data = read(phone, job)?;
                    save(&data[..], &target, pass, &mut |_| job.check())?;
                    continue;
                }
                What::Apps if !choice.packages.is_empty() => {
                    tar_script("/", &apps_select(&choice.packages))
                }
                What::AppFiles if !choice.packages.is_empty() => {
                    tar_script("/sdcard", &app_files_select(&choice.packages))
                }
                What::Picked if !choice.paths.is_empty() => {
                    tar_script("/sdcard", &picked_select(&choice.paths))
                }
                _ => continue,
            };
            // Windows allows 32767 characters for one command.
            if source.len() > 30_000 {
                return Err(
                    "Too many files are picked one by one. Pick their folder instead.".into(),
                );
            }
            unread += pull(phone, job, kind, &source, &target, pass, progress)?;
        }
        if fs::read_dir(&working).is_ok_and(|mut d| d.next().is_none()) {
            return Err("There was nothing to copy".into());
        }
        fs::rename(&working, &finished).map_err(|e| format!("Could not finish the backup: {e}"))?;
        Ok(unread)
    };
    let result = { copy }();
    if result.is_err() {
        // Made by this run a moment ago, and useless without the rest.
        let _ = fs::remove_dir_all(&working);
    }
    match result? {
        0 if pass.is_none() => Ok("Backup finished, not encrypted".into()),
        0 => Ok("Backup finished and locked".into()),
        n => Ok(format!(
            "Backup finished, but some files could not be read: {n}"
        )),
    }
}

/// Copies the paths that `select` puts into "$@", and says at the end how many errors there were.
/// exec-out, because `adb shell` changes binary data on Windows. It mixes errors into the data,
/// so they are counted on the phone and sent in the trailer.
fn tar_script(base: &str, select: &str) -> String {
    format!(
        "cd {base} || exit 1; set --; {select}; [ $# -gt 0 ] || {{ printf 'DOCKIT %08d\\n' 0; exit; }}; \
exec 3>&1; n=$({{ tar -cf - \"$@\" >&3 3>&- || echo failed; }} 2>&1 | wc -l); printf 'DOCKIT %08d\\n' $n"
    )
}

/// Only the installation files. Android can hold them anywhere below /data/app.
fn apps_select(packages: &[String]) -> String {
    format!(
        "for p in {}; do f=$(pm path --user 0 $p </dev/null | head -n 1); f=${{f#package:}}; \
for a in \"${{f%/*}}\"/*.apk; do [ -r \"$a\" ] && set -- \"$@\" \"./${{a#/}}\"; done; done",
        packages.join(" ")
    )
}

fn app_files_select(packages: &[String]) -> String {
    format!(
        "for p in {}; do for d in Android/data/$p Android/obb/$p; do [ -d $d ] && set -- \"$@\" ./$d; done; done",
        packages.join(" ")
    )
}

fn picked_select(paths: &[String]) -> String {
    let inside = |p: &String| files::quote(&format!(".{}", p.trim_start_matches(files::HOME)));
    let paths: Vec<_> = paths.iter().map(inside).collect();
    format!(
        "for f in {}; do [ -e \"$f\" ] && set -- \"$@\" \"$f\"; done",
        paths.join(" ")
    )
}

/// Saves data that is already on this PC.
fn save(data: &[u8], target: &Path, pass: Option<&SecretString>, step: Step) -> Result<(), String> {
    let whole = data.chain(&b"DOCKIT 00000000\n"[..]);
    write_file(whole, target, pass, step).map(|_| ())
}

fn write_file(
    from: impl Read,
    target: &Path,
    pass: Option<&SecretString>,
    step: Step,
) -> Result<u32, String> {
    let write = |e: io::Error| format!("Could not write the backup: {e}");
    let mut file = BufWriter::new(File::create_new(target).map_err(write)?);
    let errors = match pass {
        Some(pass) => {
            let sealed = seal(from, file, pass, step)?;
            file = sealed.0;
            sealed.1
        }
        None => copy(from, &mut file, step)?,
    };
    let file = file.into_inner().map_err(|e| write(e.into_error()))?;
    file.sync_all().map_err(write)?;
    Ok(errors)
}

/// Copies one kind into a file. Returns how many files the phone could not read.
fn pull(
    phone: &Phone,
    job: &Job,
    kind: &Kind,
    script: &str,
    target: &Path,
    pass: Option<&SecretString>,
    progress: Progress,
) -> Result<u32, String> {
    let mut child = command(&phone.adb)
        .args(["-s", &phone.serial, "exec-out", script])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("adb did not start: {e}"))?;
    let out = child.stdout.take().expect("piped");
    job.hold(child)?;
    let mut copied = 0;
    let result = write_file(out, target, pass, &mut |n| {
        copied += n;
        progress(&format!("Copying {}", kind.name.to_lowercase()), n);
        job.check()
    });
    if result.is_ok() && copied <= TRAILER as u64 {
        // An app without files of its own leaves nothing worth keeping.
        let _ = fs::remove_file(target);
    }
    job.release();
    job.check()?;
    result
}

type Step<'a> = &'a mut dyn FnMut(u64) -> Result<(), String>;

/// Encrypts everything up to the trailer. Returns the writer and the number of unreadable files.
fn seal<W: Write>(
    from: impl Read,
    to: W,
    pass: &SecretString,
    step: Step,
) -> Result<(W, u32), String> {
    let write = |e: io::Error| format!("Could not write the backup: {e}");
    let mut recipient = age::scrypt::Recipient::new(pass.clone());
    recipient.set_work_factor(WORK_FACTOR);
    let encryptor =
        age::Encryptor::with_recipients(std::iter::once(&recipient as &dyn age::Recipient))
            .map_err(|e| e.to_string())?;
    let mut to = encryptor.wrap_output(to).map_err(write)?;
    let errors = copy(from, &mut to, step)?;
    Ok((to.finish().map_err(write)?, errors))
}

/// Copies everything up to the trailer. Returns the number of unreadable files.
fn copy(mut from: impl Read, to: &mut impl Write, step: Step) -> Result<u32, String> {
    let write = |e: io::Error| format!("Could not write the backup: {e}");
    let mut buffer = vec![0; 256 * 1024];
    let mut held: Vec<u8> = vec![];
    loop {
        let n = from
            .read(&mut buffer)
            .map_err(|e| format!("Lost contact with the phone: {e}"))?;
        if n == 0 {
            break;
        }
        held.extend_from_slice(&buffer[..n]);
        let ready = held.len().saturating_sub(TRAILER);
        to.write_all(&held[..ready]).map_err(write)?;
        held.drain(..ready);
        step(n as u64)?;
    }
    let lines: u32 = std::str::from_utf8(&held)
        .ok()
        .and_then(|t| t.strip_prefix("DOCKIT ")?.trim_end().parse().ok())
        .ok_or("Lost contact with the phone before the copy was complete")?;
    // tar adds one closing line, and the script one more.
    Ok(if lines == 0 {
        0
    } else {
        lines.saturating_sub(2).max(1)
    })
}

fn unseal<R: Read>(from: R, pass: &SecretString) -> Result<impl Read + use<R>, String> {
    let mut identity = age::scrypt::Identity::new(pass.clone());
    identity.set_max_work_factor(WORK_FACTOR + 2);
    age::Decryptor::new(from)
        .and_then(|d| d.decrypt(std::iter::once(&identity as &dyn age::Identity)))
        .map_err(|e| match e {
            age::DecryptError::DecryptionFailed
            | age::DecryptError::NoMatchingKeys
            | age::DecryptError::KeyDecryptionFailed => "Wrong passphrase".into(),
            e => format!("This backup cannot be opened: {e}"),
        })
}

fn fill(from: &mut impl Read, buffer: &mut [u8]) -> Result<usize, String> {
    let mut n = 0;
    while n < buffer.len() {
        match from.read(&mut buffer[n..]) {
            Ok(0) => break,
            Ok(more) => n += more,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(format!("This backup is damaged: {e}")),
        }
    }
    Ok(n)
}

pub fn size(backup: &Path, wanted: impl Fn(&str) -> bool) -> u64 {
    KINDS
        .iter()
        .filter(|k| wanted(k.file))
        .filter_map(|k| Some(fs::metadata(k.find(backup)?).ok()?.len()))
        .sum()
}

/// Reads the whole backup once before the phone is touched, then sends it.
pub fn restore(
    phone: &Phone,
    job: &Arc<Job>,
    backup: &Path,
    wanted: &[String],
    pass: &SecretString,
    progress: Progress,
) -> Result<String, String> {
    keep_awake();
    let open = |kind: &Kind| -> Result<Box<dyn Read>, String> {
        let path = kind
            .find(backup)
            .ok_or("This backup is no longer in the folder")?;
        let file = File::open(&path).map_err(|e| format!("Cannot open the backup: {e}"))?;
        let file = BufReader::new(file);
        Ok(if path.ends_with(kind.file) {
            Box::new(unseal(file, pass)?)
        } else {
            Box::new(file)
        })
    };
    let kinds: Vec<&Kind> = KINDS
        .iter()
        .filter(|k| wanted.iter().any(|w| w == k.file) && k.find(backup).is_some())
        .collect();
    if kinds.is_empty() {
        return Err("This backup is no longer in the folder".into());
    }
    let mut buffer = vec![0; 192 * 1024]; // a multiple of 3, so base64 has padding only at the end
    for kind in &kinds {
        let mut data = open(kind)?;
        loop {
            let n = fill(&mut data, &mut buffer)?;
            if n == 0 {
                break;
            }
            progress("Checking the backup", n as u64);
            job.check()?;
        }
    }

    let (mut kept, mut failed) = (0, vec![]);
    let mut placed = vec![];
    for kind in &kinds {
        let script = match kind.what {
            What::Read(..) => {
                let name = kind.plain_file();
                placed.push(name);
                place_script(backup, name)
            }
            What::Apps => INSTALL.into(),
            _ => "cd /sdcard && { base64 -d | tar -xvkf -; echo; echo DOCKIT-DONE; }".into(),
        };
        let report = push(phone, job, &script, open(kind)?, &mut buffer, &mut |n| {
            progress(&format!("Restoring {}", kind.name.to_lowercase()), n)
        })?;
        kept += report.0;
        failed.extend(report.1);
    }
    let mut message = String::from("Restore finished");
    if kept > 0 {
        message += &format!(", already on the phone: {kept}");
    }
    if let Some(first) = failed.first() {
        message += &format!(
            ", could not be written: {}.\n\nThe first one: {first}",
            failed.len()
        );
    }
    if !placed.is_empty() {
        message += &format!(
            ".\n\nOn the phone, open the folder Download/Dockit to finish: {}. Contacts open in the \
Contacts app. The app SMS Backup & Restore can read messages and calls.",
            placed.join(", ")
        );
    }
    Ok(message)
}

/// Android lets only its own apps add messages, so these arrive as files to open on the phone.
fn place_script(backup: &Path, name: &str) -> String {
    let from = backup.file_name().unwrap_or_default().to_string_lossy();
    let name = files::quote(&format!("{from} {name}"));
    format!(
        "mkdir -p /sdcard/Download/Dockit && cd /sdcard/Download/Dockit && base64 -d > {name} && {{ echo; echo DOCKIT-DONE; }}"
    )
}

/// Installs every app that is not there yet. An app is one folder of apk files.
/// The traps remove the copies when the connection drops halfway.
const INSTALL: &str = r#"t=/data/local/tmp/dockit-apps; trap 'cd /; rm -rf $t' EXIT; trap 'exit 1' HUP INT PIPE TERM; rm -rf $t; mkdir -p $t && cd $t && {
base64 -d | tar -xf -
find . -name '*.apk' | sed 's|/[^/]*$||' | sort -u | while IFS= read -r d; do
  p=${d##*/}; p=${p%%-*}
  if pm path --user 0 "$p" </dev/null >/dev/null 2>&1; then echo "dockit: $p: File exists" >&2; continue; fi
  s=$(pm install-create --user 0 </dev/null | sed 's/.*\[//; s/\].*//')
  for f in "$d"/*.apk; do pm install-write -S $(stat -c %s "$f") "$s" "${f##*/}" "$f" </dev/null >/dev/null 2>&1; done
  pm install-commit "$s" </dev/null 2>&1 | grep -q Success || echo "dockit: $p: not installed" >&2
done
cd /; rm -rf $t; echo; echo DOCKIT-DONE; }"#;

/// Files that were already there, and a line about each file that failed.
fn sort_errors(lines: impl Iterator<Item = String>) -> (u32, Vec<String>) {
    let (mut kept, mut failed) = (0, vec![]);
    for line in lines {
        let Some(line) = line
            .strip_prefix("tar: ")
            .or_else(|| line.strip_prefix("dockit: "))
        else {
            continue;
        };
        if line.contains("File exists") {
            kept += 1;
        } else if !(line.starts_with("had errors")
            || line.starts_with("Exiting with failure")
            // Android keeps the dates of folders that belong to an app. The files in them are written.
            || line.starts_with("settime "))
        {
            failed.push(line.trim_start_matches("./").into());
        }
    }
    (kept, failed)
}

/// Runs a script that unpacks one archive on the phone. Returns what `sort_errors` found.
fn push(
    phone: &Phone,
    job: &Job,
    script: &str,
    mut data: impl Read,
    buffer: &mut [u8],
    step: &mut dyn FnMut(u64),
) -> Result<(u32, Vec<String>), String> {
    // base64, because `adb shell` changes binary data on Windows. -k never overwrites a file.
    let mut child = command(&phone.adb)
        .args(["-s", &phone.serial, "shell", "-T", script])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("adb did not start: {e}"))?;
    let (mut to, out, err) = (
        child.stdin.take().expect("piped"),
        child.stdout.take().expect("piped"),
        child.stderr.take().expect("piped"),
    );
    let names = std::thread::spawn(move || {
        let (mut last, mut done) = (String::new(), false);
        for line in lines(out).filter(|l| !l.is_empty()) {
            done = line == "DOCKIT-DONE";
            if !done {
                last = line;
            }
        }
        (last, done)
    });
    let errors = std::thread::spawn(move || sort_errors(lines(err)));
    job.hold(child)?;

    let mut text = String::new();
    let sent = loop {
        let n = match fill(&mut data, buffer) {
            Ok(0) => break Ok(()),
            Ok(n) => n,
            Err(e) => break Err(e),
        };
        text.clear();
        BASE64_STANDARD.encode_string(&buffer[..n], &mut text);
        text.push('\n');
        if to.write_all(text.as_bytes()).is_err() {
            break Err("Lost contact with the phone".into());
        }
        step(n as u64);
        if let Err(e) = job.check() {
            break Err(e);
        }
    };
    drop(to); // tells the phone there is no more
    if sent.is_err() {
        job.release();
    }
    let ((last, done), counts) = (
        names.join().unwrap_or_default(),
        errors.join().unwrap_or_default(),
    );
    job.release();
    let result = job.check().and(sent).and(if done {
        Ok(counts)
    } else {
        Err("Lost contact with the phone".into())
    });
    // -k would keep a half-written file next time, so name it.
    result.map_err(|e| if last.is_empty() { e } else { format!("{e}. Before you try again, delete this file on the phone, it may be incomplete: {last}") })
}

fn lines(from: impl Read) -> impl Iterator<Item = String> {
    BufReader::new(from)
        .split(b'\n')
        .map_while(Result::ok)
        .map(|l| {
            String::from_utf8_lossy(&l)
                .trim_end_matches('\r')
                .to_string()
        })
}

/// Keeps the PC from going to sleep until the calling thread ends.
fn keep_awake() {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            safe fn SetThreadExecutionState(flags: u32) -> u32;
        }
        SetThreadExecutionState(0x8000_0001); // ES_CONTINUOUS | ES_SYSTEM_REQUIRED
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pass(text: &str) -> SecretString {
        SecretString::from(text.to_string())
    }

    fn sealed(data: &[u8], trailer: &str) -> Result<(Vec<u8>, u32), String> {
        seal(
            &[data, trailer.as_bytes()].concat()[..],
            vec![],
            &pass("correct horse battery"),
            &mut |_| Ok(()),
        )
    }

    fn opened(data: &[u8], with: &str) -> Result<Vec<u8>, String> {
        let mut buffer = vec![0; 1_000_000];
        let n = fill(&mut unseal(data, &pass(with))?, &mut buffer)?;
        buffer.truncate(n);
        Ok(buffer)
    }

    #[test]
    fn refused_folder_dates_are_not_failed_files() {
        let out = "tar: settime 1796522306 ./Android/data/com.a/: Operation not permitted
tar: ./Android/data/com.a/files/x: File exists
tar: can't open './Android/data/com.a/y': Permission denied
dockit: com.b: not installed
tar: had errors";
        assert_eq!(
            sort_errors(out.lines().map(String::from)),
            (
                1,
                vec![
                    "can't open './Android/data/com.a/y': Permission denied".into(),
                    "com.b: not installed".into()
                ]
            )
        );
    }

    #[test]
    fn a_backup_without_a_passphrase_is_an_ordinary_file() {
        let folder = std::env::temp_dir().join(format!("dockit-test-{}", std::process::id()));
        let backup = folder.join("2026-12-22 14-20-05 Pixel 8");
        fs::create_dir_all(&backup).unwrap();
        save(
            b"plain",
            &backup.join("contacts.vcf"),
            None,
            &mut |_| Ok(()),
        )
        .unwrap();
        let found = list(&folder);
        let text = fs::read(backup.join("contacts.vcf")).unwrap();
        fs::remove_file(backup.join("contacts.vcf")).unwrap();
        save(
            b"plain",
            &backup.join("contacts.vcf.age"),
            Some(&pass("x")),
            &mut |_| Ok(()),
        )
        .unwrap();
        let locked = list(&folder)[0].locked;
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!(
            (text, found[0].locked, found[0].size),
            (b"plain".to_vec(), false, 5.0)
        );
        assert!(locked);
    }

    #[test]
    fn round_trip_is_exact_and_hides_the_content() {
        let data: Vec<u8> = b"\r\n\x1a\nsecret"
            .iter()
            .copied()
            .cycle()
            .take(700_001)
            .collect();
        let (file, errors) = sealed(&data, "DOCKIT 00000000\n").unwrap();
        assert_eq!(errors, 0);
        assert!(!file.windows(6).any(|w| w == b"secret"));
        assert!(opened(&file, "correct horse battery").unwrap() == data);
        assert_eq!(sealed(b"x", "DOCKIT 00000005\n").unwrap().1, 3);
    }

    #[test]
    fn wrong_passphrase_damage_and_truncation_are_refused() {
        let (mut file, _) = sealed(&[7; 200_000], "DOCKIT 00000000\n").unwrap();
        assert_eq!(
            opened(&file, "wrong horse battery").unwrap_err(),
            "Wrong passphrase"
        );
        assert!(opened(&file[..file.len() - 70_000], "correct horse battery").is_err());
        let middle = file.len() / 2;
        file[middle] ^= 1;
        assert!(
            opened(&file, "correct horse battery")
                .unwrap_err()
                .contains("damaged")
        );
    }

    #[test]
    fn a_dropped_connection_is_not_a_finished_backup() {
        assert!(sealed(&[7; 1000], "").unwrap_err().contains("Lost contact"));
        assert!(sealed(b"", "").is_err());
    }

    #[test]
    fn folder_names_are_harmless_and_readable() {
        let name = folder_name("2026-12-22 14-20-05\n", "Pixel 8");
        assert_eq!(
            describe(&name),
            ("22 Dec 2026, 14:20".to_string(), "Pixel 8")
        );
        assert_eq!(folder_name("..\\..", "C:/x"), "_____ C__x");
    }

    #[test]
    fn info_reads_name_and_sizes() {
        let (name, sizes, apps) = parse_info(
            "ro.product.manufacturer: Google\nro.product.model: Pixel 8\nsize0: 1000 total\nsize2: 5\ttotal\nsize3: 304\napp-com.a.b: 10 4\napp-x;y: 1 1\n",
        );
        assert_eq!(
            (name.as_str(), sizes),
            (
                "Google Pixel 8",
                [1_024_000.0, 0.0, 5120.0, 304.0, 0.0, 0.0]
            )
        );
        assert_eq!(apps.len(), 1);
        assert_eq!(
            (apps[0].package.as_str(), apps[0].bytes()),
            ("com.a.b", 14336.0)
        );
    }
}
