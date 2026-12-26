<script setup>
import { AppWindow, BatteryMedium, FolderOpen, LockKeyhole, Smartphone, Usb, Wifi, Wrench, X } from '@lucide/vue'
import {
  AlertDialogAction, AlertDialogContent, AlertDialogDescription, AlertDialogOverlay, AlertDialogPortal,
  AlertDialogRoot, AlertDialogTitle, ProgressIndicator, ProgressRoot, TabsContent, TabsIndicator, TabsList, TabsRoot,
  TabsTrigger, ToastAction, ToastClose, ToastDescription, ToastProvider, ToastRoot, ToastViewport,
} from 'reka-ui'
import { computed, onMounted } from 'vue'
import AppsPage from './pages/AppsPage.vue'
import BackupsPage from './pages/BackupsPage.vue'
import FilesPage from './pages/FilesPage.vue'
import OverviewPage from './pages/OverviewPage.vue'
import ToolsPage from './pages/ToolsPage.vue'
import WirelessPage from './pages/WirelessPage.vue'
import PhoneScreen from './PhoneScreen.vue'
import { PAGE, open, page, phone, send, start, toast } from './phone.js'

const pages = [
  { page: PAGE.overview, name: 'Summary', icon: Smartphone, view: OverviewPage },
  { page: PAGE.backups, name: 'Backups', icon: LockKeyhole, view: BackupsPage },
  { page: PAGE.apps, name: 'Debloat', icon: AppWindow, view: AppsPage },
  { page: PAGE.files, name: 'Files', icon: FolderOpen, view: FilesPage },
  { page: PAGE.tools, name: 'Tools', icon: Wrench, view: ToolsPage },
  { page: PAGE.wireless, name: 'Wireless', icon: Wifi, view: WirelessPage },
]
const view = computed(() => pages.find((p) => p.page === page.value).view)
const percent = computed(() => Math.round(phone.job_progress * 100))
const stopped = computed(() => phone.job_problem === 'Stopped')

function undo() {
  send({ Restore: [toast.undo.serial, toast.undo.packages] })
}

onMounted(start)
</script>

<template>
  <ToastProvider swipe-direction="down" :duration="8000">
    <TabsRoot :model-value="page" class="stage" :class="{ aside: page !== PAGE.overview }" @update:model-value="open">
      <header>
        <div class="brand"><img src="./logo.svg" alt="" height="28" />Dockit</div>
        <div v-if="phone.job_running" class="job">
          <strong>{{ phone.job_text }}</strong>
          <ProgressRoot class="progress" :model-value="percent" :aria-label="phone.job_text">
            <ProgressIndicator class="progress-fill" :style="{ transform: `translateX(${percent - 100}%)` }" />
          </ProgressRoot>
          <span class="num">{{ percent }}%</span>
          <button class="job-stop" aria-label="Stop" title="Stop" @click="send('StopJob')"><X :size="16" /></button>
        </div>
      </header>

      <PhoneScreen />
      <div v-if="page !== PAGE.overview" class="caption">
        <strong>{{ phone.phone?.name ?? 'No phone' }}</strong>
        <span v-if="phone.phone" class="num"><component :is="phone.wireless ? Wifi : Usb" :size="14" />{{ phone.wireless ? 'Wi-Fi' : 'Cable' }}</span>
        <span v-if="phone.phone" class="num"><BatteryMedium :size="14" /> {{ phone.phone.battery }}</span>
      </div>

      <!-- Pages stay alive, so a typed passphrase or search is still there after a look elsewhere. -->
      <TabsContent :value="page" as="main">
        <KeepAlive><component :is="view" :key="page" /></KeepAlive>
      </TabsContent>

      <TabsList class="dock" aria-label="Pages">
        <TabsIndicator class="dock-mark" />
        <TabsTrigger v-for="item in pages" :key="item.page" :value="item.page" class="nav">
          <component :is="item.icon" :size="18" />{{ item.name }}
        </TabsTrigger>
      </TabsList>
    </TabsRoot>

    <AlertDialogRoot :open="phone.job_problem !== ''" @update:open="phone.job_problem = ''">
      <AlertDialogPortal>
        <AlertDialogOverlay class="overlay" />
        <AlertDialogContent class="dialog">
          <AlertDialogTitle>{{ stopped ? 'Stopped' : 'That did not work' }}</AlertDialogTitle>
          <AlertDialogDescription>
            {{ stopped ? 'The unfinished copy is deleted. Everything finished is kept.' : phone.job_problem }}
          </AlertDialogDescription>
          <div class="dialog-actions"><AlertDialogAction class="button primary">Close</AlertDialogAction></div>
        </AlertDialogContent>
      </AlertDialogPortal>
    </AlertDialogRoot>

    <AlertDialogRoot :open="phone.job_note !== ''" @update:open="phone.job_note = ''">
      <AlertDialogPortal>
        <AlertDialogOverlay class="overlay" />
        <AlertDialogContent class="dialog">
          <AlertDialogTitle>{{ phone.job_note.includes('Download/Dockit') ? 'One more step on the phone' : 'Restore finished' }}</AlertDialogTitle>
          <AlertDialogDescription class="lines">{{ phone.job_note }}</AlertDialogDescription>
          <div class="dialog-actions"><AlertDialogAction class="button primary">Close</AlertDialogAction></div>
        </AlertDialogContent>
      </AlertDialogPortal>
    </AlertDialogRoot>

    <ToastRoot :key="toast.id" v-model:open="toast.open" class="toast">
      <ToastDescription>{{ toast.message }}</ToastDescription>
      <ToastAction v-if="toast.undo" class="button" alt-text="Put the removed apps back" @click="undo">Undo</ToastAction>
      <ToastClose class="button">Close</ToastClose>
    </ToastRoot>
    <ToastViewport class="toasts" />
  </ToastProvider>
</template>
