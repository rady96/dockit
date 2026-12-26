<script setup>
import { AppWindow, Folder, FolderCheck, Image, LockKeyhole, LockKeyholeOpen, MessageCircle, MessageSquareText, Phone, RotateCcw, Users } from '@lucide/vue'
import {
  DialogClose, DialogContent, DialogDescription, DialogOverlay, DialogPortal, DialogRoot, DialogTitle,
  TabsContent, TabsList, TabsRoot, TabsTrigger,
} from 'reka-ui'
import { computed, reactive, ref } from 'vue'
import AppPicker from '../AppPicker.vue'
import FolderField from '../FolderField.vue'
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
const tab = ref('backup')
const unlocked = ref(false)
const restoring = ref(null)
const wanted = ref([])
const key = ref('')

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
    : unlocked.value ? ''
    : [...pass.value].length < 12 ? 'Use at least 12 characters'
      : again.value !== pass.value ? 'The two passphrases do not match yet' : ''))

function backUp() {
  toast.open = false
  send({ Backup: [on.flatMap((yes, i) => (yes ? [i] : [])), chosenApps.value.map((a) => a.package), [...picked], unlocked.value ? null : pass.value] })
  pass.value = again.value = ''
}
function restore() {
  toast.open = false
  send({ RestoreBackup: [restoring.value.id, wanted.value, key.value] })
  close()
}
function choose(backup) {
  toast.open = false // it would cover the buttons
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
  <TabsRoot v-model="tab" as="section" class="page backups">
    <div class="page-head">
      <h1>Backups</h1>
      <TabsList class="tabs" aria-label="Back up or restore">
        <TabsTrigger value="backup">Back up</TabsTrigger>
        <TabsTrigger value="restore">Restore{{ phone.saved.length ? ` (${phone.saved.length})` : '' }}</TabsTrigger>
      </TabsList>
    </div>
    <TabsContent value="backup">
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
      <div class="part plain">
        <Tick id="open" v-model="unlocked" :disabled="phone.job_running" />
        <label for="open"><b>Do not encrypt this backup</b><span>Anyone who can open this folder can read everything in it, including messages and contacts</span></label>
      </div>
      <div class="fields">
        <template v-if="!unlocked">
        <label>Passphrase<input v-model="pass" type="password" autocomplete="new-password" :disabled="phone.job_running" /></label>
        <label>Repeat passphrase<input v-model="again" type="password" autocomplete="new-password" :disabled="phone.job_running" /></label>
        </template>
        <FolderField v-model="folder" />
      </div>
      <div class="group-foot">
        <p role="status">
          {{ phone.job_running ? 'You can use the other pages while this runs'
            : problem || (unlocked ? 'This backup will not be protected.' : 'Keep the passphrase somewhere safe. Without it nobody can open the backup, including you.') }}
        </p>
        <span v-if="!phone.job_running && total" class="num strong">{{ size(total) }}</span>
        <button v-if="phone.job_running" type="button" class="button" @click="send('StopJob')">Stop</button>
        <button v-else class="button primary" :disabled="!!problem"><component :is="unlocked ? LockKeyholeOpen : LockKeyhole" :size="16" />{{ unlocked ? 'Back up without encryption' : 'Back up and encrypt' }}</button>
      </div>
    </form>
    </TabsContent>

    <TabsContent value="restore">
    <div class="group fields">
      <FolderField v-model="folder" />
      <p class="small">{{ phone.backup_phone ? `Backups go back to ${phone.backup_phone}. Files already on it are not changed.` : 'Connect a phone to restore to it.' }}</p>
    </div>
    <p v-if="!phone.saved.length" class="nothing">No backups in this folder. Choose the folder that holds them.</p>
    <ul v-else class="group rows">
      <li v-for="s in phone.saved" :key="s.id">
        <IconTile :icon="s.locked ? LockKeyhole : LockKeyholeOpen" tint="other" />
        <div><b>{{ s.name }}</b><span>{{ s.phone }}, {{ size(s.size) }}{{ s.locked ? '' : ', not encrypted' }}</span></div>
        <button
          class="button" :aria-label="`Restore the backup from ${s.name}`"
          :disabled="phone.job_running || !phone.backup_phone" @click="choose(s)"
        ><RotateCcw :size="16" />Restore</button>
      </li>
    </ul>
    </TabsContent>

    <DialogRoot :open="!!restoring" @update:open="close">
      <DialogPortal>
        <DialogOverlay class="overlay" />
        <DialogContent v-if="restoring" class="dialog">
          <DialogTitle>Restore to {{ phone.backup_phone }}</DialogTitle>
          <DialogDescription>
            Backup from {{ restoring.name }} ({{ restoring.phone }}, {{ size(restoring.size) }}).
            {{ restoring.locked ? 'Dockit checks all of it first, then puts back what is missing.'
              : 'It is not encrypted, so Dockit cannot tell if someone changed or damaged it. It puts back what is missing.' }}
            Files already on the phone are not changed.
          </DialogDescription>
          <form @submit.prevent="(key || !restoring.locked) && wanted.length && restore()">
            <fieldset>
              <legend>What to restore</legend>
              <label v-for="p in restoring.parts" :key="p.file" class="with-icon">
                <Tick :model-value="wanted.includes(p.file)" @update:model-value="(yes) => want(p.file, yes)" />{{ p.name }}
              </label>
            </fieldset>
            <p v-if="wanted.some((f) => /^(contacts|messages|calls)/.test(f))" class="small">
              Contacts, messages and calls are put on the phone as files. You open them there to finish.
            </p>
            <label v-if="restoring.locked">Passphrase for this backup<input v-model="key" type="password" autocomplete="off" /></label>
            <div class="dialog-actions">
              <DialogClose type="button" class="button">Cancel</DialogClose>
              <button class="button primary" :disabled="(restoring.locked && !key) || !wanted.length">{{ restoring.locked ? 'Unlock and restore' : 'Restore' }}</button>
            </div>
          </form>
        </DialogContent>
      </DialogPortal>
    </DialogRoot>
  </TabsRoot>
</template>
