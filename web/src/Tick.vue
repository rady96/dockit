<script setup>
import { Check } from '@lucide/vue'
import { CheckboxIndicator, CheckboxRoot } from 'reka-ui'

const model = defineModel({ type: Boolean })
</script>

<template>
  <CheckboxRoot v-model="model" class="checkbox"><CheckboxIndicator><Check :size="12" :stroke-width="3" /></CheckboxIndicator></CheckboxRoot>
</template>
