<script setup>
import { FolderOpen } from '@lucide/vue'
import { ref, watch } from 'vue'
import { phone, pick, send } from './phone.js'

// What is typed. Rust only keeps full paths.
const model = defineModel({ type: String })
const typing = ref(false)

// What Rust answers must not replace text that is still being typed.
watch(() => phone.backup_folder, (now) => { if (!typing.value) model.value = now }, { immediate: true })

async function choose() {
  const [folder] = await pick(true)
  if (!folder) return
  model.value = folder
  send({ Folder: folder })
}
</script>

<template>
  <div class="wide folder">
    <label>Folder on this PC
      <input
        v-model="model" autocomplete="off" spellcheck="false" :disabled="phone.job_running" @focus="typing = true" @blur="typing = false"
        @input="send({ Folder: model })"
      />
    </label>
    <button type="button" class="button" :disabled="phone.job_running" @click="choose"><FolderOpen :size="16" />Choose</button>
  </div>
</template>
