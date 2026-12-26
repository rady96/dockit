<script setup>
import { AppWindow, Folder, FolderCheck, Image, LockKeyhole, MessageCircle, MessageSquareText, Phone, RotateCcw, Users } from '@lucide/vue'
import {
  DialogClose, DialogContent, DialogDescription, DialogOverlay, DialogPortal, DialogRoot, DialogTitle,
} from 'reka-ui'
import { computed, reactive, ref, watch } from 'vue'
import AppPicker from '../AppPicker.vue'
import IconTile from '../IconTile.vue'
import { PAGE, open, phone, picked, send, size, toast } from '../phone.js'
import Tick from '../Tick.vue'

const icons = [Image, Folder, MessageCircle, Users, MessageSquareText, Phone]
const tints = ['photos', 'music', 'apps', 'files', 'apps', 'music']
const on = reactive([true, true, true, true, true, true])
const apps = ref(new Set())
const pass = ref('')
const again = ref('')
const folder = ref('')
const typing = ref(false)
const restoring = ref(null)
const wanted = ref([])
const key = ref('')

// What Rust answers must not replace text that is still being typed.
watch(() => phone.backup_folder, (now) => { if (!typing.value) folder.value = now }, { immediate: true })

const included = (i) => on[i] && phone.backup_parts[i].size > 0
const chosenApps = computed(() => phone.backup_apps.filter((a) => apps.value.has(a.package)))
const appBytes = computed(() => chosenApps.value.reduce((sum, a) => sum + a.app + a.files, 0))
const nothing = computed(() => !phone.backup_parts.some((_, i) => included(i)) && !chosenApps.value.length && !picked.size)
const total = computed(() => phone.backup_parts.reduce((sum, p, i) => sum + (included(i) && !p.counted ? p.size : 0), appBytes.value))
const amount = (p) => (!p.size ? 'Empty' : p.counted ? p.size.toLocaleString('en-GB') : size(p.size))
const shown = (path) => path.replace('/sdcard/', '')
const problem = computed(() =>
  phone.adb_problem || phone.backup_note
  || (nothing.value ? 'Pick at least one thing to back up'
    : !/^([a-z]:[\\/]|\\\\)/i.test(folder.value.trim()) ? 'Type the whole folder path, like D:\\Backups'
    : [...pass.value].length < 12 ? 'Use at least 12 characters'
      : again.value !== pass.value ? 'The two passphrases do not match yet' : ''))

function backUp() {
  toast.open = false
  send({ Backup: [on.flatMap((yes, i) => (yes ? [i] : [])), chosenApps.value.map((a) => a.package), [...picked], pass.value] })
  pass.value = again.value = ''
}
function restore() {
  toast.open = false
  send({ RestoreBackup: [restoring.value.id, wanted.value, key.value] })
  close()
}
function choose(backup) {
  restoring.value = backup
  wanted.value = backup.parts.map((p) => p.file)
}
function want(file, yes) {
  wanted.value = yes ? [...wanted.value, file] : wanted.value.filter((f) => f !== file)
}
function close() {
  restoring.value = null
  key.value = ''
}
</script>

<template>
  <section class="page backups">
    <h1>{{ phone.backup_phone ? `Back up ${phone.backup_phone}` : 'New backup' }}</h1>
    <form class="group" @submit.prevent="!problem && !phone.job_running && backUp()">
      <div v-for="(p, i) in phone.backup_parts" :key="p.name" class="part">
        <Tick
          :id="`part-${i}`" :model-value="included(i)" :disabled="phone.job_running || !p.size"
          @update:model-value="(yes) => (on[i] = yes)"
        />
        <IconTile :icon="icons[i]" :tint="tints[i]" />
        <label :for="`part-${i}`"><b>{{ p.name }}</b><span>{{ p.note }}</span></label>
        <span class="num">{{ amount(p) }}</span>
      </div>
      <div v-if="phone.backup_parts.length" class="part">
        <Tick :model-value="chosenApps.length > 0" aria-label="Apps" :disabled="phone.job_running || !chosenApps.length" @update:model-value="apps = new Set()" />
        <IconTile :icon="AppWindow" tint="videos" />
        <div><b>Apps</b><span>{{ chosenApps.length ? `${chosenApps.length} chosen, with their shared files` : 'The app and its shared files, without logins or chats' }}</span></div>
        <AppPicker v-model="apps" :disabled="phone.job_running || !phone.backup_apps.length" />
        <span v-if="chosenApps.length" class="num">{{ size(appBytes) }}</span>
      </div>
      <div v-if="phone.backup_parts.length" class="part">
        <Tick :model-value="picked.size > 0" aria-label="Files you picked" :disabled="phone.job_running || !picked.size" @update:model-value="picked.clear()" />
        <IconTile :icon="FolderCheck" tint="photos" />
        <div><b>Files you picked</b><span class="one-line">{{ picked.size ? [...picked].map(shown).join(', ') : 'Any file or folder from the Files page' }}</span></div>
        <button type="button" class="button" :disabled="phone.job_running" @click="open(PAGE.files)">Choose files</button>
        <span v-if="picked.size" class="num">{{ picked.size }}</span>
      </div>
      <p class="small">
        Android locks what apps keep inside: logins, settings and chats. No backup without root can read those.
      </p>
      <div class="fields">
        <label>Passphrase<input v-model="pass" type="password" autocomplete="new-password" :disabled="phone.job_running" /></label>
        <label>Repeat passphrase<input v-model="again" type="password" autocomplete="new-password" :disabled="phone.job_running" /></label>
        <label class="wide">Folder on this PC
          <input
            v-model="folder" autocomplete="off" spellcheck="false" :disabled="phone.job_running" @focus="typing = true" @blur="typing = false"
            @input="send({ Folder: folder })"
          />
        </label>
      </div>
      <div class="group-foot">
        <p role="status">
          {{ phone.job_running ? 'You can use the other pages while this runs'
            : problem || 'Keep the passphrase somewhere safe. Without it nobody can open the backup, including you.' }}
        </p>
        <span v-if="!phone.job_running && total" class="num strong">{{ size(total) }}</span>
        <button v-if="phone.job_running" type="button" class="button" @click="send('StopJob')">Stop</button>
        <button v-else class="button primary" :disabled="!!problem"><LockKeyhole :size="16" />Back up and encrypt</button>
      </div>
    </form>

    <h2>On this PC</h2>
    <p v-if="!phone.saved.length" class="nothing">No backups in this folder yet</p>
    <ul v-else class="group rows">
      <li v-for="s in phone.saved" :key="s.id">
        <IconTile :icon="LockKeyhole" tint="other" />
        <div><b>{{ s.name }}</b><span>{{ s.phone }}, {{ size(s.size) }}</span></div>
        <button
          class="button" :aria-label="`Restore the backup from ${s.name}`"
          :disabled="phone.job_running || !phone.backup_phone" @click="choose(s)"
        ><RotateCcw :size="16" />Restore</button>
      </li>
    </ul>

    <DialogRoot :open="!!restoring" @update:open="close">
      <DialogPortal>
        <DialogOverlay class="overlay" />
        <DialogContent v-if="restoring" class="dialog">
          <DialogTitle>Restore to {{ phone.backup_phone }}</DialogTitle>
          <DialogDescription>
            Backup from {{ restoring.name }} ({{ restoring.note }}). Dockit checks all of it first, then puts back the files that
            are missing. Files already on the phone are not changed.
          </DialogDescription>
          <form @submit.prevent="key && wanted.length && restore()">
            <fieldset>
              <legend>What to restore</legend>
              <label v-for="p in restoring.parts" :key="p.file" class="with-icon">
                <Tick :model-value="wanted.includes(p.file)" @update:model-value="(yes) => want(p.file, yes)" />{{ p.name }}
              </label>
            </fieldset>
            <p v-if="wanted.some((f) => /^(contacts|messages|calls)/.test(f))" class="small">
              Contacts, messages and calls are put on the phone as files. You open them there to finish.
            </p>
            <label>Passphrase for this backup<input v-model="key" type="password" autocomplete="off" /></label>
            <div class="dialog-actions">
              <DialogClose type="button" class="button">Cancel</DialogClose>
              <button class="button primary" :disabled="!key || !wanted.length">Unlock and restore</button>
            </div>
          </form>
        </DialogContent>
      </DialogPortal>
    </DialogRoot>
  </section>
</template>
