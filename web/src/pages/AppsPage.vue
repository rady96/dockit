<script setup>
import {
  Bell, Bot, Brush, Calendar, ChartColumn, Check, Cloud, Compass, Folder, Gamepad2, Globe, Image, ListChecks, Lock, Mail, MapPin, Mic,
  Music, Newspaper, Package, Phone, Printer, RotateCcw, Search, Settings, ShoppingBag, Sun, Trash2, Users, Video, Wallet,
} from '@lucide/vue'
import {
  AlertDialogAction, AlertDialogCancel, AlertDialogContent, AlertDialogDescription, AlertDialogOverlay,
  AlertDialogPortal, AlertDialogRoot, AlertDialogTitle, AlertDialogTrigger, CheckboxIndicator, CheckboxRoot,
  TabsContent, TabsList, TabsRoot, TabsTrigger,
} from 'reka-ui'
import { computed, ref, watch } from 'vue'
import IconTile from '../IconTile.vue'
import { phone, send } from '../phone.js'

const SAFE = 0
const NEEDED = 2
const safety = ['Safe', 'Check first', 'Needed', 'Locked']

// The phone does not hand out app icons, so each app gets one for its kind. The first match wins.
const kinds = [
  [/facebook|social|kids|omoji/i, Users, 'music'], [/news|magazine|samsung free/i, Newspaper, 'files'],
  [/youtube|netflix|video|tv|meet/i, Video, 'videos'], [/music/i, Music, 'files'], [/photo|lens|vision|ar zone|for ar/i, Image, 'photos'],
  [/mail/i, Mail, 'music'], [/calendar/i, Calendar, 'music'], [/maps|auto/i, MapPin, 'apps'], [/compass/i, Compass, 'apps'],
  [/chrome|browser|webview/i, Globe, 'music'], [/drive|cloud/i, Cloud, 'music'], [/files|shelf/i, Folder, 'music'],
  [/print/i, Printer, 'other'], [/wallet/i, Wallet, 'apps'], [/game/i, Gamepad2, 'videos'], [/theme|screen saver/i, Brush, 'videos'],
  [/weather/i, Sun, 'photos'], [/recorder|voice/i, Mic, 'files'], [/store|market|getapps|installer/i, ShoppingBag, 'apps'],
  [/gemini|bixby|android|quick/i, Bot, 'videos'], [/analytics|statistics|wellbeing|goals/i, ChartColumn, 'photos'],
  [/phone|sim/i, Phone, 'apps'], [/feedback|tips|manual/i, Bell, 'photos'], [/setting|system|service|home/i, Settings, 'other'],
]
const kind = (a) => (a.name === a.package ? null : kinds.find(([words]) => words.test(a.name))) ?? [null, Package, 'other']

const tab = ref('suggested')
const search = ref('')
const picked = ref(new Set())

const can = (a) => a.safety < NEEDED && !a.removed
// A refresh keeps the choice, another phone clears it.
watch(() => phone.apps_serial, (now, before) => {
  if (now && before && now !== before) picked.value = new Set()
})
const chosen = computed(() => phone.apps.filter((a) => can(a) && picked.value.has(a.package)))
const mb = computed(() => chosen.value.reduce((sum, a) => sum + a.size, 0))
const removed = computed(() => phone.apps.filter((a) => a.removed).length)
const count = (n) => (n === 1 ? '1 app' : `${n} apps`)
const rows = computed(() => {
  const text = search.value.trim().toLowerCase()
  return phone.apps
    .filter((a) => (tab.value === 'suggested' ? can(a) : tab.value === 'all' ? !a.removed : a.removed))
    .filter((a) => a.name.toLowerCase().includes(text) || a.package.toLowerCase().includes(text))
})
const nothing = computed(() =>
  phone.adb_problem || phone.apps_note
  || (search.value ? 'No app matches this search' : tab.value === 'removed' ? 'Nothing removed yet' : 'Nothing left to suggest'))

function pick(app, on) {
  const next = new Set(picked.value)
  next[on ? 'add' : 'delete'](app.package)
  picked.value = next
}
function pickSafe() {
  picked.value = new Set(phone.apps.filter((a) => a.safety === SAFE && !a.removed).map((a) => a.package))
}
function remove() {
  send({ Remove: [phone.apps_serial, chosen.value.map((a) => a.package)] })
}
</script>

<template>
  <TabsRoot v-model="tab" as="section" class="page list-page">
    <div class="page-head">
      <h1>Debloat</h1>
      <TabsList class="tabs" aria-label="Which apps to show">
        <TabsTrigger value="suggested">Suggested</TabsTrigger>
        <TabsTrigger value="all">All apps</TabsTrigger>
        <TabsTrigger value="removed">Removed{{ removed ? ` (${removed})` : '' }}</TabsTrigger>
      </TabsList>
      <label class="search"><Search :size="14" /><input v-model="search" type="search" aria-label="Search apps" placeholder="Search" /></label>
    </div>
    <TabsContent :value="tab" class="table-wrap">
      <p v-if="!rows.length" class="nothing">{{ nothing }}</p>
      <table v-else>
        <thead>
          <tr><th class="tick"><span class="hidden">Selected</span></th><th>Name</th><th>What it does</th><th>Removal</th><th class="right">Data</th></tr>
        </thead>
        <tbody>
          <tr v-for="a in rows" :key="a.package" :class="{ chosen: can(a) && picked.has(a.package) }" @click="can(a) && pick(a, !picked.has(a.package))">
            <td class="tick" @click.stop>
              <CheckboxRoot
                v-if="can(a)" class="checkbox" :aria-label="a.name" :model-value="picked.has(a.package)"
                @update:model-value="(on) => pick(a, on)"
              >
                <CheckboxIndicator><Check :size="12" :stroke-width="3" /></CheckboxIndicator>
              </CheckboxRoot>
              <Lock v-else-if="!a.removed" :size="14" class="muted" aria-label="Locked" />
            </td>
            <td class="strong"><div class="with-icon"><IconTile :icon="kind(a)[1]" :tint="kind(a)[2]" />{{ a.name }}</div></td>
            <td class="soft">{{ a.about }}</td>
            <td>
              <button
                v-if="a.removed" class="button small" :aria-label="`Restore ${a.name}`" :disabled="!!phone.apps_busy"
                @click.stop="send({ Restore: [phone.apps_serial, [a.package]] })"
              ><RotateCcw :size="14" />Restore</button>
              <span v-else :class="['safety', `safety-${a.safety}`]">{{ safety[a.safety] }}</span>
            </td>
            <td class="right num">{{ a.size > 0 ? `${a.size} MB` : '' }}</td>
          </tr>
        </tbody>
      </table>
    </TabsContent>
    <div class="page-foot">
      <p v-if="phone.apps_busy" role="status">{{ phone.apps_busy }}. Keep the phone connected.</p>
      <p v-else>
        Android keeps the original, so Dockit can put an app back without a download. The app stops running and its data is
        erased, but its own space is not freed.
      </p>
      <button class="button" :disabled="!!phone.apps_busy || !phone.apps.length" @click="pickSafe"><ListChecks :size="16" />Select all safe apps</button>
      <AlertDialogRoot>
        <AlertDialogTrigger class="button primary" :disabled="!!phone.apps_busy || !chosen.length">
          <Trash2 :size="16" />{{ chosen.length ? `Remove ${count(chosen.length)}` : 'Remove apps' }}
        </AlertDialogTrigger>
        <AlertDialogPortal>
          <AlertDialogOverlay class="overlay" />
          <AlertDialogContent class="dialog">
            <AlertDialogTitle>Remove {{ count(chosen.length) }}?</AlertDialogTitle>
            <p class="names">{{ chosen.map((a) => a.name).join(', ') }}</p>
            <AlertDialogDescription>
              This erases the data inside these apps{{ mb ? `, about ${mb} MB` : '' }}. You can put the apps back later, but not
              their data.
            </AlertDialogDescription>
            <div class="dialog-actions">
              <AlertDialogCancel class="button">Keep</AlertDialogCancel>
              <AlertDialogAction class="button primary" @click="remove"><Trash2 :size="16" />Remove {{ count(chosen.length) }}</AlertDialogAction>
            </div>
          </AlertDialogContent>
        </AlertDialogPortal>
      </AlertDialogRoot>
    </div>
  </TabsRoot>
</template>
