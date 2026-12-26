<script setup>
import { AppWindow, Files, Image, Music, PieChart, Video } from '@lucide/vue'
import { ToggleGroupItem, ToggleGroupRoot } from 'reka-ui'
import { computed, ref } from 'vue'
import IconTile from './IconTile.vue'
import { phone } from './phone.js'

const RADIUS = 86
const GAP = 0.6
const icons = { Photos: Image, Videos: Video, Apps: AppWindow, Music, Other: Files, Free: PieChart }
const picked = ref('')

const slices = computed(() => {
  const parts = phone.phone.parts.filter((p) => p.share > 0)
  const used = parts.reduce((sum, p) => sum + p.share, 0)
  const all = [...parts, { name: 'Free', size: phone.phone.free.replace(' free', ''), share: Math.max(0, 1 - used) }]
  let start = 0
  return all.map((p) => {
    const middle = (start + p.share / 2) * 2 * Math.PI - Math.PI / 2
    const slice = {
      ...p,
      percent: p.share < 0.01 ? '<1%' : `${Math.round(p.share * 100)}%`,
      turn: start * 360 - 90,
      length: Math.max(p.share * 100 - GAP, 0.4),
      out: [Math.cos(middle) * 10, Math.sin(middle) * 10],
    }
    start += p.share
    return slice
  })
})
const chosen = computed(() => slices.value.find((s) => s.name === picked.value))
const move = (s) => `translate(${s === chosen.value ? `${s.out[0]}px, ${s.out[1]}px` : '0px, 0px'}) rotate(${s.turn}deg)`
const pick = (name) => (picked.value = picked.value === name ? '' : name)
</script>

<template>
  <div class="storage">
    <div class="donut">
      <!-- The list beside it says and does the same for keyboards and screen readers. -->
      <svg viewBox="-120 -120 240 240" aria-hidden="true">
        <circle
          v-for="s in slices" :key="s.name" :r="RADIUS" pathLength="100" :class="[`ring-${s.name.toLowerCase()}`, { dim: chosen && s !== chosen }]"
          :stroke-dasharray="`${s.length} ${100 - s.length}`" :style="{ transform: move(s) }" @click="pick(s.name)"
        />
      </svg>
      <div class="donut-text" aria-live="polite">
        <span>{{ chosen?.name ?? 'Free' }}</span>
        <strong class="num">{{ (chosen ?? slices.at(-1)).size }}</strong>
        <span class="num">{{ chosen ? chosen.percent : phone.phone.total.replace(' for your data', '') }}</span>
      </div>
    </div>
    <ToggleGroupRoot v-model="picked" type="single" orientation="vertical" class="slices" aria-label="Storage">
      <ToggleGroupItem v-for="s in slices" :key="s.name" :value="s.name">
        <IconTile :icon="icons[s.name] ?? Files" :tint="s.name.toLowerCase()" />{{ s.name }}<span class="num">{{ s.percent }}</span><b class="num">{{ s.size }}</b>
      </ToggleGroupItem>
    </ToggleGroupRoot>
  </div>
</template>
