<script setup>
import {
  Bot, BatteryMedium, Cast, Cpu, HeartPulse, KeyRound, LockKeyhole, MemoryStick, MonitorOff, Scaling, ShieldCheck, Smartphone,
  Usb, Wifi,
} from '@lucide/vue'
import { computed } from 'vue'
import StorageChart from '../StorageChart.vue'
import { PAGE, mirroring, open, phone, send } from '../phone.js'

const icons = {
  Battery: BatteryMedium, 'Free memory': MemoryStick, Model: Smartphone, Android: Bot, 'Security patch': ShieldCheck,
  Processor: Cpu, Screen: Scaling, 'Battery health': HeartPulse, Bootloader: LockKeyhole, Root: KeyRound,
}
const facts = computed(() => [
  { key: 'Battery', value: `${phone.phone.battery}, ${phone.phone.battery_note}` },
  { key: 'Free memory', value: `${phone.phone.memory} ${phone.phone.memory_note}` },
  ...phone.phone.facts,
])

function toggle() {
  mirroring.value = !mirroring.value
  send({ Mirror: mirroring.value })
}
</script>

<template>
  <section v-if="!phone.phone" class="page empty">
    <h1>{{ phone.adb_problem || phone.phone_hint }}</h1>
    <p>Connect over Wi-Fi, or plug in a cable with USB debugging turned on</p>
    <button class="button primary" @click="open(PAGE.wireless)"><Wifi :size="16" />Connect over Wi-Fi</button>
  </section>
  <section v-else class="page summary">
    <div class="page-head">
      <div>
        <h1>{{ phone.phone.name }}</h1>
        <p class="soft with-icon"><component :is="phone.wireless ? Wifi : Usb" :size="16" />{{ phone.wireless ? 'Connected over Wi-Fi' : 'Connected by cable' }}</p>
      </div>
      <button class="button push" @click="toggle"><component :is="mirroring ? MonitorOff : Cast" :size="16" />{{ mirroring ? 'Turn off live screen' : 'Show live screen' }}</button>
    </div>
    <StorageChart />
    <dl class="facts">
      <div v-for="f in facts" :key="f.key"><dt><component :is="icons[f.key]" :size="16" />{{ f.key }}</dt><dd>{{ f.value }}</dd></div>
    </dl>
  </section>
</template>
