<script setup>
defineProps({ icon: { type: [Object, Function], required: true }, tint: { type: String, required: true } })
</script>

<template>
  <span class="tile" :class="`fill-${tint}`" aria-hidden="true"><component :is="icon" :size="16" /></span>
</template>
