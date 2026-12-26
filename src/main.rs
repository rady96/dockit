#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod backup;
mod debloat;
mod files;
mod mirror;
mod overview;
mod personal;
mod wireless;

use serde_json::{Map, Value, json};
use std::sync::{Arc, Mutex, mpsc::Sender};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WindowEvent, ipc::Response};
use wireless::Cmd;

/// What the window shows. Every change goes out as an event with only the changed values.
#[derive(Clone)]
pub struct Ui {
    app: AppHandle,
    state: Arc<Mutex<Map<String, Value>>>,
}

impl Ui {
    fn set(&self, change: Value) {
        self.set_if(|| true, change);
    }

    /// `still` is asked while no other change can come in between.
    fn set_if(&self, still: impl FnOnce() -> bool, change: Value) {
        let mut state = self.state.lock().unwrap();
        if !still() {
            return;
        }
        if let Value::Object(values) = &change {
            state.extend(values.clone());
        }
        // Fails only while the window closes.
        let _ = self.app.emit("state", change);
    }

    fn say(&self, message: &str, undo: Value) {
        let _ = self
            .app
            .emit("say", json!({ "message": message, "undo": undo }));
    }
}

/// The window listens now, so give it everything it missed.
#[tauri::command]
fn ready(ui: State<Ui>) {
    let state = ui.state.lock().unwrap();
    let _ = ui.app.emit("state", &*state);
}

#[tauri::command]
fn phone(cmd: Cmd, worker: State<Mutex<Sender<Cmd>>>) {
    // Sending fails only if the worker is gone, and then there is nothing left to ask.
    let _ = worker.lock().unwrap().send(cmd);
}

/// On its own thread, because it waits for the phone.
#[tauri::command(async)]
fn picture() -> Response {
    Response::new(mirror::next_picture())
}

/// Windows' own window for picking files to send, or a folder to copy to. Empty when cancelled.
#[tauri::command(async)]
fn pick(window: tauri::WebviewWindow, folder: bool) -> Vec<std::path::PathBuf> {
    let dialog = rfd::FileDialog::new().set_parent(&window);
    if folder {
        dialog.pick_folder().into_iter().collect()
    } else {
        dialog.pick_files().unwrap_or_default()
    }
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![ready, phone, picture, pick])
        .setup(|app| {
            let ui = Ui {
                app: app.handle().clone(),
                state: Arc::default(),
            };
            app.manage(Mutex::new(wireless::start(ui.clone())));
            app.manage(ui);
            Ok(())
        })
        .on_window_event(|window, event| {
            let WindowEvent::CloseRequested { api, .. } = event else {
                return;
            };
            let ui = window.state::<Ui>();
            let running = ui.state.lock().unwrap().get("job_running") == Some(&json!(true));
            if running {
                api.prevent_close();
                let message = "Still copying. Stop it before you close Dockit.";
                ui.say(message, Value::Null);
            }
        })
        .build(tauri::generate_context!())
        .expect("Dockit could not open its window")
        .run(|_, event| {
            if let RunEvent::Exit = event {
                mirror::stop();
            }
        });
}
