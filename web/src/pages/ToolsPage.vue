<script setup>
import { Camera, Package, RotateCw, ScrollText, Video, Wifi } from '@lucide/vue'
import IconTile from '../IconTile.vue'
import { PAGE, open, say } from '../phone.js'

const demo = () => say('Demo only, nothing was sent to a phone')
const tools = [
  { name: 'Screenshot', note: 'Saved straight to this PC', action: 'Take one', icon: Camera, tint: 'videos', run: demo },
  { name: 'Screen recording', note: 'Up to 3 minutes per clip', action: 'Record', icon: Video, tint: 'photos', run: demo },
  { name: 'Install an app', note: 'From an APK file on this PC', action: 'Choose APK', icon: Package, tint: 'files', run: demo },
  { name: 'Wireless connection', note: 'Pair once, then skip the cable', action: 'Pair phone', icon: Wifi, tint: 'music', run: () => open(PAGE.wireless) },
  { name: 'Live log', note: 'What Android reports right now', action: 'Open log', icon: ScrollText, tint: 'apps', run: demo },
  { name: 'Restart', note: 'Normal, recovery or bootloader', action: 'Choose how', icon: RotateCw, tint: 'other', run: demo },
]
</script>

<template>
  <section class="page">
    <h1>Tools</h1>
    <p class="sample">Sample page. Nothing here touches your phone.</p>
    <ul class="group rows">
      <li v-for="t in tools" :key="t.name">
        <IconTile :icon="t.icon" :tint="t.tint" />
        <div><b>{{ t.name }}</b><span>{{ t.note }}</span></div>
        <button class="button" :aria-label="`${t.name}: ${t.action}`" @click="t.run">{{ t.action }}</button>
      </li>
    </ul>
  </section>
</template>
