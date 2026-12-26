<script setup>
import { computed, ref, watch } from 'vue'
import { PAGE, mirroring, nextPicture, page, phone } from './phone.js'

const canvas = ref()
const large = computed(() => page.value === PAGE.overview)
// On other pages the small phone keeps the last picture, like a cover.
const kept = ref(false)
const note = computed(() =>
  !phone.phone ? '' : mirroring.value ? phone.screen_note || 'Connecting to the screen' : 'Live screen is off')
let running = false

async function show() {
  if (running) return
  running = true
  while (phone.screen_live) {
    const data = await nextPicture()
    // Empty while the screen stands still.
    if (!data.byteLength) continue
    const [codedWidth, codedHeight] = new Uint32Array(data, 0, 2)
    const frame = new VideoFrame(new Uint8Array(data, 8), {
      format: 'I420', codedWidth, codedHeight, timestamp: 0,
      colorSpace: { matrix: 'smpte170m', primaries: 'smpte170m', transfer: 'smpte170m', fullRange: false },
    })
    if (canvas.value.width !== codedWidth) canvas.value.width = codedWidth
    if (canvas.value.height !== codedHeight) canvas.value.height = codedHeight
    canvas.value.getContext('2d').drawImage(frame, 0, 0)
    frame.close()
    kept.value = true
  }
  running = false
}

watch(() => phone.screen_live, (live) => (live ? show() : large.value && (kept.value = false)), { immediate: true, flush: 'post' })
watch([large, () => phone.phone?.name], () => { if (!phone.screen_live && (large.value || !phone.phone)) kept.value = false })
</script>

<template>
  <div class="phone" :class="{ large, absent: !phone.phone }">
    <canvas
      ref="canvas" role="img" :aria-label="large ? 'Live phone screen' : 'Last picture of the phone screen'"
      :aria-hidden="!phone.screen_live && !kept" :class="{ live: phone.screen_live, kept: !large && kept }"
    />
    <p v-if="large && !phone.screen_live">{{ note }}</p>
  </div>
</template>
