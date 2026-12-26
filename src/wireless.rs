//! Talks to phones through adb: pairs them over Wi-Fi with Android's own wireless debugging
//! (Android 11+), lists them, reads the Overview details, and removes or restores apps.
//! One worker thread runs every adb command, so the window never waits on the network.

use crate::{Ui, backup, debloat, files, mirror::Mirror, overview};
use age::secrecy::SecretString;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};
use std::{
    io::{Error, ErrorKind, Read},
    net::{IpAddr, SocketAddr},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc,
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    time::{Duration, Instant},
};

/// What the window can ask for.
#[derive(Deserialize)]
pub enum Cmd {
    /// The page now on screen. The sample page does not need the phone.
    Page(i32),
    /// Address and pairing code. An empty code means connect to a phone that is already paired.
    Pair(String, String),
    Disconnect(String),
    /// Phone serial and packages. The serial keeps a change on the phone whose list was shown.
    Remove(String, Vec<String>),
    Restore(String, Vec<String>),
    /// Where backups are kept on this PC.
    Folder(String),
    /// Fixed kinds by their place, packages of apps, and paths picked on the Files page.
    Backup(
        Vec<usize>,
        Vec<String>,
        Vec<String>,
        /// None saves the backup without encryption.
        #[serde(deserialize_with = "maybe_secret")]
        Option<SecretString>,
    ),
    /// Name of a listed backup, and the parts of it to restore.
    RestoreBackup(
        String,
        Vec<String>,
        #[serde(deserialize_with = "secret")] SecretString,
    ),
    StopJob,
    /// Folder to show on the Files page.
    Browse(String),
    /// Paths on the phone, and a folder on this PC.
    ToPc(Vec<String>, PathBuf),
    /// Files on this PC. They go to the folder that is open.
    ToPhone(Vec<PathBuf>),
    /// Show the live screen on Overview, or the storage picture.
    Mirror(bool),
}

fn secret<'de, D: Deserializer<'de>>(from: D) -> Result<SecretString, D::Error> {
    String::deserialize(from).map(Into::into)
}

fn maybe_secret<'de, D: Deserializer<'de>>(from: D) -> Result<Option<SecretString>, D::Error> {
    Ok(Option::<String>::deserialize(from)?.map(Into::into))
}

#[derive(Clone, PartialEq, Serialize)]
pub struct Link {
    serial: String,
    name: String,
    note: String,
    wireless: bool,
    ready: bool,
}

const OVERVIEW: i32 = 0;
const DEBLOAT: i32 = 1;
const BACKUPS: i32 = 2;
const FILES: i32 = 3;
const WIRELESS: i32 = 5;
/// Polls between two reads of the phone details, about 10 seconds.
const DETAILS_EVERY: u32 = 6;

pub fn start(ui: Ui) -> Sender<Cmd> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        Worker {
            ui,
            adb: PathBuf::new(),
            name: String::new(),
            pass: String::new(),
            joining: None,
            shown: None,
            read: None,
            folder: backup::load_folder(),
            sizes: [0.0; backup::FIXED],
            apps: vec![],
            place: files::HOME.into(),
            job: std::sync::Weak::new(),
            mirror: None,
            mirror_on: true,
            asleep: false,
        }
        .run(rx)
    });
    tx
}

struct Worker {
    ui: Ui,
    adb: PathBuf,
    name: String,
    pass: String,
    /// Phone that just paired, and how many more polls to wait for it.
    joining: Option<(IpAddr, u32)>,
    shown: Option<Vec<Link>>,
    /// Serial of the phone on the open page, and polls left until it is read again.
    read: Option<(String, u32)>,
    folder: PathBuf,
    /// Size per kind on the phone in `read`, for the progress of a backup.
    sizes: [f64; backup::FIXED],
    apps: Vec<backup::App>,
    /// Folder open on the Files page.
    place: String,
    /// The running backup or restore. It has its own thread, so other pages keep working.
    job: std::sync::Weak<backup::Job>,
    mirror: Option<Mirror>,
    mirror_on: bool,
    asleep: bool,
}

impl Worker {
    fn run(mut self, rx: Receiver<Cmd>) {
        let (mut open, mut page) = (false, -1);
        loop {
            // Poll only while the page is open, otherwise sleep until something is asked.
            let next = if open {
                rx.recv_timeout(Duration::from_millis(1500))
            } else {
                rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
            };
            match next {
                Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) => {}
                Ok(Cmd::Page(now)) => {
                    page = now;
                    self.joining = None;
                    self.read = None;
                    open = matches!(page, OVERVIEW | DEBLOAT | BACKUPS | FILES | WIRELESS)
                        && self.prepare();
                    if open && page == WIRELESS {
                        self.new_code();
                        self.say("Waiting for a phone to scan the code");
                    }
                }
                Ok(Cmd::Pair(address, code)) if open => match check_input(&address, &code) {
                    Err(problem) => self.say(problem),
                    Ok(address) if code.trim().is_empty() => self.connect(address),
                    Ok(address) => self.pair(address, code.trim()),
                },
                Ok(Cmd::Disconnect(serial)) if open => {
                    let result = self.adb(&["disconnect", &serial]);
                    self.say(if result.is_ok() {
                        "Disconnected"
                    } else {
                        "Could not disconnect this phone"
                    });
                }
                Ok(Cmd::Remove(serial, packages)) => self.change(&serial, &packages, true),
                Ok(Cmd::Restore(serial, packages)) => self.change(&serial, &packages, false),
                Ok(Cmd::Folder(folder)) => {
                    self.folder = PathBuf::from(folder.trim());
                    if self.folder.is_absolute() {
                        backup::save_folder(&self.folder);
                    }
                    self.list_backups();
                }
                Ok(Cmd::Backup(kinds, packages, paths, pass)) => {
                    let choice = backup::Choice {
                        kinds,
                        packages,
                        paths,
                    };
                    self.back_up(choice, pass);
                }
                Ok(Cmd::RestoreBackup(name, parts, pass)) => {
                    self.restore_backup(&name, parts, pass);
                }
                Ok(Cmd::Browse(path)) if files::allowed(&path) => {
                    self.place = path;
                    self.read = None;
                }
                Ok(Cmd::ToPc(paths, folder)) => self.to_pc(paths, folder),
                Ok(Cmd::ToPhone(paths)) => self.to_phone(paths),
                Ok(Cmd::StopJob) => {
                    if let Some(job) = self.job.upgrade() {
                        job.stop();
                    }
                }
                Ok(Cmd::Mirror(on)) => self.mirror_on = on,
                Ok(_) => {}
            }
            if !open {
                self.mirror(false);
            }
            if open {
                self.list();
                self.mirror(page == OVERVIEW);
                match page {
                    OVERVIEW => self.details(),
                    DEBLOAT => self.apps(),
                    BACKUPS => self.backups(),
                    FILES => self.files(),
                    _ => self.pairing(),
                }
            }
        }
    }

    fn prepare(&mut self) -> bool {
        let Some(adb) = find_adb() else {
            self.problem(
                "adb is missing. Install Android platform-tools, or put adb.exe next to Dockit.",
            );
            return false;
        };
        self.adb = adb;
        // The server outlives this call. Piped output would keep us waiting on it.
        let started = command(&self.adb)
            .arg("start-server")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if !started.is_ok_and(|s| s.success()) {
            self.problem("adb did not start. Close other phone tools and open this page again.");
            return false;
        }
        self.problem("");
        true
    }

    fn list(&mut self) {
        let Ok(out) = self.adb(&["devices", "-l"]) else {
            return;
        };
        let devices = parse_devices(&out);
        if self.shown.as_ref() != Some(&devices) {
            self.shown = Some(devices.clone());
            self.ui.set(json!({ "links": devices }));
        }
    }

    // shortcut: shows the first ready phone, add a picker when people connect several.
    fn ready_phone(&self) -> Result<Link, String> {
        let mut phones = self.shown.iter().flatten();
        phones.clone().find(|d| d.ready).cloned().ok_or_else(|| {
            phones
                .next()
                .map_or("No phone connected".into(), |d| d.note.clone())
        })
    }

    fn apps(&mut self) {
        let phone = self.ready_phone();
        let serial = phone.as_ref().map(|p| p.serial.clone()).unwrap_or_default();
        // Read once per visit and phone. Failed reads leave `read` empty, so they are tried again.
        if !serial.is_empty() && self.read.as_ref().is_some_and(|(s, _)| *s == serial) {
            return;
        }
        self.read = None;
        match phone {
            Err(hint) => self.show_apps("".into(), vec![], hint),
            Ok(phone) => {
                self.read_apps(&phone.serial);
            }
        }
    }

    /// Reads the list again and shows it. The phone's own answer decides what counts as removed.
    fn read_apps(&mut self, serial: &String) -> Option<Vec<debloat::AppRow>> {
        let apps = self
            .adb(&["-s", serial, "shell", debloat::LIST])
            .ok()
            .and_then(|out| debloat::parse(&out));
        match &apps {
            Some(rows) => {
                self.read = Some((serial.clone(), 0));
                self.show_apps(serial.clone(), rows.clone(), "".into());
            }
            None => {
                self.read = None;
                self.show_apps(
                    "".into(),
                    vec![],
                    "This phone did not answer. Trying again.".into(),
                );
            }
        }
        apps
    }

    fn show_apps(&self, serial: String, rows: Vec<debloat::AppRow>, note: String) {
        self.ui
            .set(json!({ "apps_note": note, "apps_serial": serial, "apps": rows }));
    }

    fn change(&mut self, serial: &String, packages: &[String], remove: bool) {
        let (doing, done) = if remove {
            ("Removing", "Removed")
        } else {
            ("Restoring", "Restored")
        };
        let allowed = |p: &&String| {
            if remove {
                debloat::removable(p)
            } else {
                debloat::plain(p)
            }
        };
        let packages: Vec<_> = packages.iter().filter(allowed).cloned().collect();
        if serial.is_empty() || packages.is_empty() {
            return;
        }
        for (i, package) in packages.iter().enumerate() {
            self.busy(&format!("{doing} {} of {}", i + 1, packages.len()));
            let command = if remove {
                format!("pm uninstall --user 0 {package}")
            } else {
                format!("cmd package install-existing --user 0 {package}")
            };
            // The fresh list below tells what really happened, so a failure here needs no handling.
            let _ = self.adb(&["-s", serial, "shell", &command]);
        }
        let fresh = self.read_apps(serial);
        self.busy("");
        let Some(fresh) = fresh else {
            return self.toast(
                "Lost contact with the phone. The list will show what changed once it is back."
                    .into(),
            );
        };
        let changed: Vec<_> = packages
            .iter()
            .filter(|p| {
                fresh
                    .iter()
                    .any(|a| a.package == **p && a.removed == remove)
            })
            .cloned()
            .collect();
        let apps = |n: usize| {
            if n == 1 {
                "1 app".to_string()
            } else {
                format!("{n} apps")
            }
        };
        let failed = packages.len() - changed.len();
        let message = match (changed.len(), failed) {
            (n, 0) => format!("{done} {}", apps(n)),
            (0, f) => format!("The phone refused to change {}", apps(f)),
            (n, f) => format!("{done} {}, the phone refused {f}", apps(n)),
        };
        let undo = if remove && !changed.is_empty() {
            json!({ "serial": serial, "packages": changed })
        } else {
            Value::Null
        };
        self.ui.say(&message, undo);
    }

    fn busy(&self, message: &str) {
        self.ui.set(json!({ "apps_busy": message }));
    }

    fn toast(&self, message: String) {
        self.ui.say(&message, Value::Null);
    }

    fn backups(&mut self) {
        let phone = self.ready_phone();
        let serial = phone.as_ref().map(|p| p.serial.clone()).unwrap_or_default();
        if !serial.is_empty() && self.read.as_ref().is_some_and(|(s, _)| *s == serial) {
            return;
        }
        if self.read.is_none() {
            self.list_backups();
        }
        // Counting a full phone can take a while.
        let info = phone.and_then(|phone| {
            self.adb_within(120, &["-s", &phone.serial, "shell", &backup::info_script()])
                .map(|out| backup::parse_info(&out))
                .map_err(|_| "This phone did not answer. Trying again.".into())
        });
        self.read = info.is_ok().then_some((serial, 0));
        let (name, sizes, apps, note) = match info {
            Ok((name, sizes, apps)) => (name, sizes, apps, String::new()),
            Err(note) => (String::new(), [0.0; backup::FIXED], vec![], note),
        };
        self.sizes = sizes;
        self.apps = apps;
        self.ui.set(json!({
            "backup_parts": backup::parts(&sizes), "backup_phone": name, "backup_note": note,
            "backup_apps": self.apps,
        }));
    }

    fn list_backups(&self) {
        self.ui
            .set(json!({ "backup_folder": self.folder, "saved": backup::list(&self.folder) }));
    }

    fn back_up(&mut self, mut choice: backup::Choice, pass: Option<SecretString>) {
        if !self.folder.is_absolute() {
            return self.toast("Type the whole folder path, like D:\\Backups".into());
        }
        // tar reports an error when there is nothing to copy.
        choice
            .kinds
            .retain(|&i| self.sizes.get(i).is_some_and(|&size| size > 0.0));
        choice
            .packages
            .retain(|p| self.apps.iter().any(|a| a.package == *p));
        choice.paths.retain(|p| files::allowed(p));
        let Ok(phone) = self.ready_phone() else {
            return self.toast("No phone connected".into());
        };
        let read = |script: &str| {
            self.adb(&["-s", &phone.serial, "shell", script])
                .unwrap_or_default()
        };
        // The phone knows the local time, which the standard library does not.
        let time = read("date '+%Y-%m-%d %H-%M-%S'");
        if time.trim().is_empty() {
            return self.toast("This phone did not answer".into());
        }
        let (name, ..) = backup::parse_info(&read(overview::SCRIPT));
        let (name, folder) = (backup::folder_name(&time, &name), self.folder.clone());
        let apps = self
            .apps
            .iter()
            .filter(|a| choice.packages.contains(&a.package));
        let total = choice.kinds.iter().map(|&i| self.sizes[i]).sum::<f64>()
            + apps.map(backup::App::bytes).sum::<f64>()
            + self.bytes_of(&phone.serial, &choice.paths);
        self.start_job(phone, total, move |phone, job, progress| {
            backup::run(phone, job, &folder, &name, &choice, pass.as_ref(), progress)
        });
    }

    fn restore_backup(&mut self, name: &str, parts: Vec<String>, pass: SecretString) {
        let Ok(phone) = self.ready_phone() else {
            return self.toast("No phone connected".into());
        };
        let path = self.folder.join(name);
        let total = 2.0 * backup::size(&path, |f| parts.iter().any(|p| p == f)) as f64; // read once to check, once to send
        self.start_job(phone, total, move |phone, job, progress| {
            backup::restore(phone, job, &path, &parts, &pass, progress)
        });
    }

    fn files(&mut self) {
        let phone = self.ready_phone();
        let serial = phone.as_ref().map(|p| p.serial.clone()).unwrap_or_default();
        if !serial.is_empty() && self.read.as_ref().is_some_and(|(s, _)| *s == serial) {
            return;
        }
        let list = phone.and_then(|phone| {
            self.adb(&[
                "-s",
                &phone.serial,
                "shell",
                &files::list_script(&self.place),
            ])
            .ok()
            .and_then(|out| files::parse_list(&out))
            .ok_or("This phone did not answer. Trying again.".into())
        });
        self.read = list.is_ok().then_some((serial, 0));
        let (list, note) = match list {
            Ok(list) => (list, String::new()),
            Err(note) => (vec![], note),
        };
        self.ui
            .set(json!({ "files_path": self.place, "files": list, "files_note": note }));
    }

    /// Only for the progress, so an unknown size counts as nothing.
    fn bytes_of(&self, serial: &str, paths: &[String]) -> f64 {
        if paths.is_empty() {
            return 0.0;
        }
        let paths: Vec<_> = paths.iter().map(|p| files::quote(p)).collect();
        let script = format!("du -skc {} 2>/dev/null | tail -n 1", paths.join(" "));
        self.adb_within(60, &["-s", serial, "shell", &script])
            .ok()
            .and_then(|out| out.split_whitespace().next()?.parse::<f64>().ok())
            .map_or(0.0, |kib| kib * 1024.0)
    }

    fn to_pc(&mut self, mut paths: Vec<String>, folder: PathBuf) {
        paths.retain(|p| files::allowed(p) && p != files::HOME);
        let Ok(phone) = self.ready_phone() else {
            return self.toast("No phone connected".into());
        };
        if paths.is_empty() || !folder.is_dir() {
            return;
        }
        let total = self.bytes_of(&phone.serial, &paths);
        self.start_job(phone, total, move |phone, job, progress| {
            files::to_pc(phone, job, &paths, &folder, progress)
        });
    }

    fn to_phone(&mut self, paths: Vec<PathBuf>) {
        let Ok(phone) = self.ready_phone() else {
            return self.toast("No phone connected".into());
        };
        let total = paths
            .iter()
            .filter_map(|p| Some(p.metadata().ok()?.len()))
            .sum::<u64>();
        let place = self.place.clone();
        self.start_job(phone, total as f64, move |phone, job, progress| {
            files::to_phone(phone, job, &paths, &place, progress)
        });
    }

    fn start_job(
        &mut self,
        phone: Link,
        total: f64,
        work: impl FnOnce(&backup::Phone, &Arc<backup::Job>, backup::Progress) -> Result<String, String>
        + Send
        + 'static,
    ) {
        if self.job.strong_count() > 0 {
            return;
        }
        let job = Arc::new(backup::Job::default());
        self.job = Arc::downgrade(&job);
        let phone = backup::Phone {
            adb: self.adb.clone(),
            serial: phone.serial.into(),
        };
        let (ui, folder) = (self.ui.clone(), self.folder.clone());
        let show = move |ui: &Ui, text: String, done: f64| {
            let progress = if total > 0.0 {
                (done / total).min(0.99)
            } else {
                0.0
            };
            ui.set(json!({ "job_text": text, "job_progress": progress, "job_running": true }));
        };
        show(&ui, "Starting".into(), 0.0);
        std::thread::spawn(move || {
            let (mut done, mut shown) = (0.0, Instant::now());
            let result = work(&phone, &job, &mut |text, bytes| {
                done += bytes as f64;
                if shown.elapsed() > Duration::from_millis(200) {
                    shown = Instant::now();
                    show(&ui, text.into(), done);
                }
            });
            drop(job);
            ui.set(json!({
                "job_running": false, "job_progress": 0.0, "saved": backup::list(&folder),
            }));
            match result {
                // More than one line has steps to follow, so it stays until it is closed.
                Ok(message) if message.contains('\n') => ui.set(json!({ "job_note": message })),
                Ok(message) => ui.say(&message, Value::Null),
                Err(problem) => ui.set(json!({ "job_problem": problem })),
            }
        });
    }

    fn mirror(&mut self, visible: bool) {
        let serial = self
            .ready_phone()
            .ok()
            .filter(|_| visible && self.mirror_on)
            .map(|p| p.serial.to_string());
        // Android cannot record a screen that is off, and a running recording would just freeze.
        let asleep = serial.as_ref().is_some_and(|serial| {
            self.adb(&["-s", serial, "shell", "dumpsys power | grep mWakefulness="])
                .is_ok_and(|out| !out.contains("=Awake"))
        });
        let serial = serial.filter(|_| !asleep);
        if self.mirror.as_ref().map(|m| &m.serial) == serial.as_ref() && self.asleep == asleep {
            return;
        }
        self.asleep = asleep;
        self.mirror = None; // stops the old one before its picture is cleared
        let note = if asleep { "Phone screen is off" } else { "" };
        self.ui
            .set(json!({ "screen_live": false, "screen_note": note }));
        self.mirror = serial.map(|serial| Mirror::start(self.ui.clone(), self.adb.clone(), serial));
    }

    fn details(&mut self) {
        let phone = match self.ready_phone() {
            Ok(phone) => phone,
            Err(hint) => {
                self.read = None;
                self.ui.set(json!({ "phone": null, "phone_hint": hint }));
                return;
            }
        };
        if let Some((serial, wait)) = &mut self.read
            && *serial == phone.serial
            && *wait > 0
        {
            *wait -= 1;
            return;
        }
        let details = self
            .adb(&["-s", &phone.serial, "shell", overview::SCRIPT])
            .ok()
            .and_then(|out| overview::parse(&out));
        self.read = Some((phone.serial, DETAILS_EVERY));
        self.ui.set(json!({
            "phone": details, "wireless": phone.wireless,
            "phone_hint": "This phone did not answer. Trying again.",
        }));
    }

    fn pairing(&mut self) {
        let services = parse_services(&self.adb(&["mdns", "services"]).unwrap_or_default());

        if let Some(s) = services
            .iter()
            .find(|s| s.kind == "_adb-tls-pairing._tcp" && s.name == self.name)
        {
            let pass = self.pass.clone();
            return self.pair(s.address, &pass);
        }

        let Some((ip, tries)) = self.joining else {
            return;
        };
        let devices = self.shown.as_deref().unwrap_or_default();
        let service = services
            .iter()
            .find(|s| s.kind == "_adb-tls-connect._tcp" && s.address.ip() == ip);
        let ready = service.and_then(|s| devices.iter().find(|d| d.ready && belongs(&d.serial, s)));
        if let Some(phone) = ready {
            let message = format!("Connected to {}", phone.name);
            self.joining = None;
            self.say(&message);
        } else if tries == 0 {
            self.joining = None;
            self.say("Paired, but the phone did not show up. Type the address from the Wireless debugging screen and leave the code empty.");
        } else {
            self.joining = Some((ip, tries - 1));
            if let Some(address) = service.map(|s| s.address) {
                let _ = self.adb(&["connect", &address.to_string()]);
            }
        }
    }

    fn pair(&mut self, address: SocketAddr, code: &str) {
        self.say("Phone found, pairing");
        let paired = self
            .adb(&["pair", &address.to_string(), code])
            .is_ok_and(|out| out.contains("Successfully paired"));
        self.new_code(); // each code is used once
        if paired {
            self.joining = Some((address.ip(), 12));
            self.say("Paired, connecting");
        } else {
            self.say("Pairing failed. Close the pairing window on the phone, open it again and use the new code.");
        }
    }

    fn connect(&mut self, address: SocketAddr) {
        self.say("Connecting");
        // adb can exit with success after a failed connect, so read what it says.
        let out = self
            .adb(&["connect", &address.to_string()])
            .unwrap_or_default();
        let ok = out
            .lines()
            .any(|l| l.starts_with("connected to") || l.starts_with("already connected to"));
        self.say(if ok { "Connected" } else { "No answer from that address. Check that both are on the same Wi-Fi and the phone is paired." });
    }

    fn new_code(&mut self) {
        self.name = format!("dockit-{}", random_text(8));
        self.pass = random_text(12);
        let code = format!("WIFI:T:ADB;S:{};P:{};;", self.name, self.pass);
        self.ui.set(json!({ "qr": qr_rows(&code) }));
    }

    fn problem(&self, message: &str) {
        self.ui.set(json!({ "adb_problem": message }));
    }

    fn say(&self, message: &str) {
        self.ui.set(json!({ "link_status": message }));
    }

    fn adb(&self, args: &[&str]) -> std::io::Result<String> {
        self.adb_within(20, args)
    }

    fn adb_within(&self, seconds: u64, args: &[&str]) -> std::io::Result<String> {
        let mut child = command(&self.adb)
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let (mut out, mut err) = (
            child.stdout.take().expect("piped"),
            child.stderr.take().expect("piped"),
        );
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let mut bytes = vec![];
            let read = out
                .read_to_end(&mut bytes)
                .and_then(|_| err.read_to_end(&mut bytes));
            let _ = tx.send(read.map(|_| String::from_utf8_lossy(&bytes).into_owned()));
        });
        // A phone that drops off Wi-Fi can leave adb waiting forever.
        let Ok(text) = rx.recv_timeout(Duration::from_secs(seconds)) else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(ErrorKind::TimedOut.into());
        };
        let text = text?;
        if child.wait()?.success() {
            Ok(text)
        } else {
            Err(Error::other(text))
        }
    }
}

pub fn command(adb: &Path) -> Command {
    let mut c = Command::new(adb);
    c.stdin(Stdio::null());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000); // CREATE_NO_WINDOW
    c
}

fn find_adb() -> Option<PathBuf> {
    let exe = format!("adb{}", std::env::consts::EXE_SUFFIX);
    let beside = std::env::current_exe()
        .ok()
        .and_then(|p| Some(p.parent()?.to_path_buf()));
    let path = std::env::var_os("PATH").unwrap_or_default();
    let sdk = ["ANDROID_HOME", "ANDROID_SDK_ROOT"]
        .into_iter()
        .filter_map(std::env::var_os)
        .map(PathBuf::from);
    let studio = std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("Android/Sdk"));
    beside
        .into_iter()
        .chain(std::env::split_paths(&path))
        .chain(sdk.chain(studio).map(|p| p.join("platform-tools")))
        .map(|dir| dir.join(&exe))
        .find(|p| p.is_absolute() && p.is_file())
}

fn check_input(address: &str, code: &str) -> Result<SocketAddr, &'static str> {
    let code = code.trim();
    if !code.is_empty() && (code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit())) {
        return Err("The pairing code has 6 digits");
    }
    address
        .trim()
        .parse()
        .map_err(|_| "Type the address with its port, like 192.168.1.20:37215")
}

struct Service {
    name: String,
    kind: String,
    address: SocketAddr,
}

fn parse_services(out: &str) -> Vec<Service> {
    out.lines()
        .filter_map(|line| {
            let mut parts = line.trim().split('\t');
            let (name, kind, address) = (parts.next()?, parts.next()?, parts.next()?);
            Some(Service {
                name: name.into(),
                kind: kind.trim_end_matches('.').into(),
                address: address.trim().parse().ok()?,
            })
        })
        .collect()
}

fn parse_devices(out: &str) -> Vec<Link> {
    out.lines()
        .filter_map(|line| {
            // A serial can contain spaces, so split at the state instead of the first space.
            let (serial, state, rest) = [
                "device",
                "offline",
                "unauthorized",
                "authorizing",
                "connecting",
                "recovery",
                "sideload",
            ]
            .into_iter()
            .find_map(|state| {
                line.split_once(&format!(" {state} "))
                    .map(|(serial, rest)| (serial.trim(), state, rest))
            })?;
            let wireless =
                serial.contains("._adb-tls-connect.") || serial.parse::<SocketAddr>().is_ok();
            let model = rest
                .split_whitespace()
                .find_map(|p| p.strip_prefix("model:"));
            let note = match (state, wireless) {
                ("device", true) => "Ready, over Wi-Fi",
                ("device", false) => "Ready, by cable",
                ("unauthorized", _) => "Tap Allow on the phone",
                ("offline", _) => "Not responding",
                _ => "Not ready yet",
            };
            Some(Link {
                serial: serial.into(),
                name: model.map_or(serial.into(), |m| m.replace('_', " ")).into(),
                note: note.into(),
                wireless,
                ready: state == "device",
            })
        })
        .collect()
}

fn belongs(serial: &str, service: &Service) -> bool {
    serial == service.address.to_string()
        || serial
            .strip_prefix(&service.name)
            .is_some_and(|rest| rest.starts_with("._adb-tls-connect."))
}

fn random_text(len: usize) -> String {
    // 32 symbols, so every byte maps without bias.
    const SYMBOLS: &[u8; 32] = b"abcdefghijkmnpqrstuvwxyz23456789";
    let mut bytes = vec![0u8; len];
    getrandom::fill(&mut bytes).expect("Windows random generator is unavailable");
    bytes
        .iter()
        .map(|b| SYMBOLS[(b % 32) as usize] as char)
        .collect()
}

/// One text per row, "1" for a dark square. The window adds the quiet zone scanners need.
fn qr_rows(text: &str) -> Vec<String> {
    let qr = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium)
        .expect("short text always fits");
    let square = |x, y| if qr.get_module(x, y) { '1' } else { '0' };
    let side = qr.size();
    (0..side)
        .map(|y| (0..side).map(|x| square(x, y)).collect())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_adb_output() {
        let services = parse_services(
            "List of discovered mdns services\r\nadb-ab12-Xy\t_adb-tls-connect._tcp\t192.168.0.9:38499\r\ndockit-q\t_adb-tls-pairing._tcp.\t192.168.0.9:41001\r\n\r\n",
        );
        assert_eq!(services.len(), 2);
        assert_eq!(services[1].kind, "_adb-tls-pairing._tcp");

        let devices = parse_devices(
            "List of devices attached\r\nadb-ab12-Xy._adb-tls-connect._tcp device product:P model:Pixel_8 device:d transport_id:1\r\nadb-cd (2)._adb-tls-connect._tcp offline transport_id:2\r\nR5CW1            unauthorized usb:1-1 transport_id:3\r\n192.168.0.9:38499      device model:Pixel_8 transport_id:4\r\n",
        );
        assert_eq!(devices.len(), 4);
        assert_eq!(
            (
                devices[0].name.as_str(),
                devices[0].wireless,
                devices[0].ready
            ),
            ("Pixel 8", true, true)
        );
        assert_eq!(
            (devices[1].serial.as_str(), devices[1].ready),
            ("adb-cd (2)._adb-tls-connect._tcp", false)
        );
        assert_eq!(
            (devices[2].note.as_str(), devices[2].wireless),
            ("Tap Allow on the phone", false)
        );
        assert!(
            belongs(&devices[0].serial, &services[0]) && belongs(&devices[3].serial, &services[0])
        );
        assert!(!belongs(&devices[1].serial, &services[0]));
    }

    #[test]
    fn rejects_bad_input_before_it_reaches_adb() {
        assert!(check_input(" 192.168.1.20:37215 ", "123456").is_ok());
        assert!(check_input("192.168.1.20:37215", "").is_ok());
        for (address, code) in [
            ("192.168.1.20", "123456"),
            ("-s:1", ""),
            ("192.168.1.20:37215", "12345"),
            ("192.168.1.20:37215", "12345a"),
        ] {
            assert!(check_input(address, code).is_err(), "{address} {code}");
        }
    }
}
