<script setup>
import { Search } from '@lucide/vue'
import {
  DialogClose, DialogContent, DialogDescription, DialogOverlay, DialogPortal, DialogRoot, DialogTitle, DialogTrigger,
} from 'reka-ui'
import { computed, ref } from 'vue'
import { phone, size } from './phone.js'
import Tick from './Tick.vue'

// A Set of packages.
const model = defineModel({ type: Set, required: true })
defineProps({ disabled: Boolean })

const search = ref('')
// Android does not hand out app names here, so the package gives one: com.spotify.music is Spotify music.
const dull = /^(com|org|net|io|co|de|me|app|apps|android|mobile|client|www|uk|eu)$/i
function name(id) {
  const words = id.split(/[._]/).filter((w) => !dull.test(w))
  const text = (words.length ? words : [id]).join(' ')
  return text[0].toUpperCase() + text.slice(1)
}
const apps = computed(() =>
  phone.backup_apps.map((a) => ({ ...a, name: name(a.package) })).sort((a, b) => a.name.localeCompare(b.name)))
const rows = computed(() => {
  const text = search.value.trim().toLowerCase()
  return apps.value.filter((a) => a.name.toLowerCase().includes(text) || a.package.toLowerCase().includes(text))
})
const all = computed({
  get: () => rows.value.length > 0 && rows.value.every((a) => model.value.has(a.package)),
  set: (on) => mark(rows.value, on),
})
function mark(list, on) {
  const next = new Set(model.value)
  list.forEach((a) => next[on ? 'add' : 'delete'](a.package))
  model.value = next
}
</script>

<template>
  <DialogRoot @update:open="search = ''">
    <DialogTrigger type="button" class="button" :disabled="disabled">Choose apps</DialogTrigger>
    <DialogPortal>
      <DialogOverlay class="overlay" />
      <DialogContent class="dialog picker">
        <DialogTitle>Choose apps</DialogTitle>
        <DialogDescription>
          Saves the app itself and the files it keeps in shared storage. Android locks everything else inside an app, like logins,
          settings and WhatsApp chats, so use the app's own backup for those.
        </DialogDescription>
        <div class="picker-head">
          <label class="with-icon"><Tick v-model="all" />Select all</label>
          <label class="search"><Search :size="14" /><input v-model="search" type="search" aria-label="Search apps" placeholder="Search" /></label>
        </div>
        <ul>
          <li v-for="a in rows" :key="a.package">
            <Tick :id="`app-${a.package}`" :model-value="model.has(a.package)" @update:model-value="(on) => mark([a], on)" />
            <label :for="`app-${a.package}`"><b>{{ a.name }}</b><span>{{ a.package }}</span></label>
            <span class="num">{{ size(a.app + a.files) }}</span>
          </li>
          <li v-if="!rows.length" class="nothing">No app matches this search</li>
        </ul>
        <div class="dialog-actions"><DialogClose class="button primary">Done</DialogClose></div>
      </DialogContent>
    </DialogPortal>
  </DialogRoot>
</template>
