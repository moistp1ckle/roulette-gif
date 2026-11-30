<script setup lang="ts">
import { withBase } from 'vitepress'
</script>

<template>
  <div class="rg-404">
    <div class="rg-wheel" role="img" aria-label="Roulette wheel"></div>
    <h1>Page not found</h1>
    <p>That page does not exist. Try the docs home or the CLI reference.</p>
    <p>
      <a class="rg-button" :href="withBase('/')">Docs home</a>
      <a class="rg-button" :href="withBase('/cli')">CLI reference</a>
    </p>
  </div>
</template>
