<script setup lang="ts">
import { computed } from 'vue'

declare const __DOCS_REPO_URL__: string
const props = defineProps<{ path?: string }>()
const href = computed(() => __DOCS_REPO_URL__ + (props.path ?? ''))
</script>

<template>
  <a :href="href"><slot /></a>
</template>
