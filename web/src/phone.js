// The only place that talks to the Rust side.
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { reactive, ref } from 'vue'

export const PAGE = { overview: 0, apps: 1, backups: 2, files: 3, tools: 4, wireless: 5 }

export const phone = reactive({
  adb_problem: '',
  phone: null,
  phone_hint: 'Looking for a phone',
  wireless: false,
  screen_live: false,
  screen_note: '',
  apps: [],
  apps_serial: '',
  apps_note: 'Reading the apps on the phone',
  apps_busy: '',
  backup_parts: [],
  backup_phone: '',
  backup_apps: [],
  backup_note: 'Looking at the phone',
  backup_folder: '',
  saved: [],
  job_running: false,
  job_progress: 0,
  job_text: '',
  job_problem: '',
  job_note: '',
  files_path: '/sdcard',
  files: [],
  files_note: 'Reading the files on the phone',
  links: [],
  link_status: '',
  qr: [],
})

export const page = ref(PAGE.overview)
export const mirroring = ref(true)
// Files marked on the Files page for the next backup, by full path.
export const picked = reactive(new Set())
export const toast = reactive({ open: false, id: 0, message: '', undo: null })

export const send = (cmd) => invoke('phone', { cmd })
export const nextPicture = () => invoke('picture')
export const pick = (folder) => invoke('pick', { folder })

export const size = (bytes) =>
  bytes >= 1e8 ? `${(bytes / 1e9).toFixed(1)} GB` : bytes >= 1e5 ? `${(bytes / 1e6).toFixed(1)} MB` : `${Math.ceil(bytes / 1e3)} KB`

export function say(message, undo = null) {
  Object.assign(toast, { open: true, id: toast.id + 1, message, undo })
}

export function open(next) {
  page.value = next
  toast.open = false
  send({ Page: next })
}

export async function start() {
  await listen('state', (e) => Object.assign(phone, e.payload))
  await listen('say', (e) => say(e.payload.message, e.payload.undo))
  await invoke('ready')
  open(PAGE.overview)
}
