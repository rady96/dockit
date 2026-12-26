<script setup>
import {
  Archive, ChevronRight, Download, File, FileText, Folder, Image, LockKeyhole, Music, Package, Search, Upload, Video,
} from '@lucide/vue'
import { computed, ref, watch } from 'vue'
import IconTile from '../IconTile.vue'
import { phone, pick, picked, say, send, size } from '../phone.js'
import Tick from '../Tick.vue'

const HOME = '/sdcard'
// shortcut: shows the first 1000 rows, draw only the visible ones if people browse bigger folders.
const MOST = 1000
const kinds = [
  [/\.(jpe?g|png|gif|webp|heic|dng|bmp)$/i, Image, 'photos'], [/\.(mp4|mkv|mov|webm|3gp|avi)$/i, Video, 'videos'],
  [/\.(mp3|m4a|flac|ogg|opus|wav|aac)$/i, Music, 'files'], [/\.(apks?|xapk)$/i, Package, 'apps'],
  [/\.(zip|rar|7z|tar|gz)$/i, Archive, 'other'], [/\.(pdf|docx?|xlsx?|pptx?|txt|csv|md)$/i, FileText, 'other'],
]
const kind = (f) => (f.folder ? [0, Folder, 'music'] : (kinds.find(([end]) => end.test(f.name)) ?? [0, File, 'other']))

const search = ref('')
const chosen = ref(new Set())
const path = (f) => `${phone.files_path}/${f.name}`
const crumbs = computed(() => {
  const parts = phone.files_path.slice(HOME.length).split('/').filter(Boolean)
  return [{ name: 'Phone storage', path: HOME }, ...parts.map((name, i) => ({ name, path: [HOME, ...parts.slice(0, i + 1)].join('/') }))]
})
const found = computed(() => phone.files.filter((f) => f.name.toLowerCase().includes(search.value.trim().toLowerCase())))
const rows = computed(() => found.value.slice(0, MOST))
const note = computed(() => phone.adb_problem || phone.files_note || (search.value ? 'Nothing here matches this search' : 'This folder is empty'))
const all = computed({
  get: () => rows.value.length > 0 && rows.value.every((f) => chosen.value.has(path(f))),
  set: (on) => (chosen.value = new Set(on ? rows.value.map(path) : [])),
})
const day = (seconds) => new Date(seconds * 1000).toLocaleDateString('en-GB', { day: 'numeric', month: 'short', year: 'numeric' })
const count = (n) => (n === 1 ? '1 item' : `${n} items`)

watch(() => phone.files_path, () => { chosen.value = new Set(); search.value = '' })
// New files show up once they are sent.
watch(() => phone.job_running, (now) => { if (!now) browse(phone.files_path) })

function browse(to) {
  send({ Browse: to })
}
function mark(f, on) {
  const next = new Set(chosen.value)
  next[on ? 'add' : 'delete'](path(f))
  chosen.value = next
}
async function toPc() {
  const [folder] = await pick(true)
  if (folder) send({ ToPc: [[...chosen.value], folder] })
}
async function toPhone() {
  const files = await pick(false)
  if (files.length) send({ ToPhone: files })
}
function toBackup() {
  chosen.value.forEach((p) => picked.add(p))
  say(`Added to the next backup: ${count(chosen.value.size)}`)
  chosen.value = new Set()
}
</script>

<template>
  <section class="page list-page">
    <div class="page-head">
      <h1>Files</h1>
      <label class="search"><Search :size="14" /><input v-model="search" type="search" aria-label="Search this folder" placeholder="Search this folder" /></label>
      <button class="button" :disabled="phone.job_running || !!note && !!phone.files_note" @click="toPhone"><Upload :size="16" />Send files here</button>
    </div>
    <div class="table-wrap files">
      <nav class="crumbs" aria-label="Folder">
        <template v-for="(c, i) in crumbs" :key="c.path">
          <ChevronRight v-if="i" :size="14" class="muted" />
          <button :aria-current="i === crumbs.length - 1 ? 'page' : undefined" @click="browse(c.path)">{{ c.name }}</button>
        </template>
      </nav>
      <p v-if="!rows.length" class="nothing">{{ note }}</p>
      <table v-else>
        <thead>
          <tr><th class="tick"><Tick v-model="all" aria-label="Select everything here" /></th><th>Name</th><th>Changed</th><th class="right">Size</th></tr>
        </thead>
        <tbody>
          <tr v-for="f in rows" :key="f.name" :class="{ chosen: chosen.has(path(f)) }">
            <td class="tick"><Tick :model-value="chosen.has(path(f))" :aria-label="f.name" @update:model-value="(on) => mark(f, on)" /></td>
            <td class="strong">
              <button v-if="f.folder" class="with-icon open" @click="browse(path(f))"><IconTile :icon="Folder" tint="music" />{{ f.name }}</button>
              <div v-else class="with-icon"><IconTile :icon="kind(f)[1]" :tint="kind(f)[2]" />{{ f.name }}</div>
            </td>
            <td class="soft">{{ day(f.changed) }}</td>
            <td class="right num">{{ f.folder ? '' : size(f.bytes) }}</td>
          </tr>
        </tbody>
      </table>
    </div>
    <div class="page-foot">
      <p role="status">
        {{ chosen.size ? `Selected: ${count(chosen.size)}` : found.length > MOST ? `Showing ${MOST} of ${found.length}. Search to find the rest.` : 'Select files or folders to copy them or add them to a backup.' }}
      </p>
      <button class="button" :disabled="!chosen.size" @click="toBackup"><LockKeyhole :size="16" />Add to backup</button>
      <button class="button primary" :disabled="!chosen.size || phone.job_running" @click="toPc"><Download :size="16" />Copy to PC</button>
    </div>
  </section>
</template>
