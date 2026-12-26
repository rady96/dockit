<script setup>
import { Smartphone, Unplug, Wifi } from '@lucide/vue'
import { computed, ref } from 'vue'
import IconTile from '../IconTile.vue'
import { phone, send } from '../phone.js'

const address = ref('')
const code = ref('')
const dots = computed(() =>
  phone.qr.flatMap((row, y) => [...row].flatMap((dark, x) => (dark === '1' ? [`M${x} ${y}h1v1h-1z`] : []))).join(''))
</script>

<template>
  <section class="page">
    <h1>Connect over Wi-Fi</h1>
    <div class="group pairing">
      <svg
        v-if="phone.qr.length" class="qr" :viewBox="`-4 -4 ${phone.qr.length + 8} ${phone.qr.length + 8}`" role="img"
        aria-label="QR code for pairing. You can use a pairing code instead." shape-rendering="crispEdges"
      ><path :d="dots" /></svg>
      <div>
        <p class="strong" role="status">{{ phone.adb_problem || phone.link_status }}</p>
        <ol>
          <li>Put the phone and this PC on the same Wi-Fi</li>
          <li>On the phone, open Settings, Developer options, Wireless debugging. Turn it on.</li>
          <li>Tap Pair device with QR code and point it at this screen</li>
        </ol>
        <p class="small">
          Needs Android 11 or newer. No Developer options? Open About phone and tap Build number seven times.
        </p>
      </div>
    </div>

    <h2>Use a code instead</h2>
    <form class="group" @submit.prevent="send({ Pair: [address, code] })">
      <p class="small">
        On the phone, tap Pair device with pairing code and copy what it shows. Already paired? Use the address from the
        Wireless debugging screen and leave the code empty.
      </p>
      <div class="fields pair-fields">
        <label>Address<input v-model="address" autocomplete="off" spellcheck="false" placeholder="192.168.1.20:37215" /></label>
        <label>Pairing code<input v-model="code" autocomplete="off" inputmode="numeric" placeholder="6 digits" /></label>
        <button class="button primary" :disabled="!address.trim()"><Wifi :size="16" />{{ code ? 'Pair and connect' : 'Connect' }}</button>
      </div>
    </form>

    <h2>Connected phones</h2>
    <p v-if="!phone.links.length" class="nothing">None yet</p>
    <ul v-else class="group rows">
      <li v-for="l in phone.links" :key="l.serial">
        <IconTile :icon="Smartphone" tint="other" />
        <div><b>{{ l.name }}</b><span>{{ l.note }}</span></div>
        <button v-if="l.wireless" class="button" :aria-label="`Disconnect ${l.name}`" @click="send({ Disconnect: l.serial })"><Unplug :size="16" />Disconnect</button>
      </li>
    </ul>
  </section>
</template>
