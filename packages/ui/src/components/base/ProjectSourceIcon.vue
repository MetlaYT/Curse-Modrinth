<script setup lang="ts">
import { CurseForgeIcon, ModrinthIcon } from '@modrinth/assets'
import { computed } from 'vue'

export type ProjectSource = 'modrinth' | 'curseforge'

const props = defineProps<{
	source: ProjectSource
}>()

const label = computed(() => (props.source === 'curseforge' ? 'CurseForge' : 'Modrinth'))
</script>

<template>
	<span
		v-tooltip="label"
		role="img"
		:aria-label="label"
		class="inline-flex size-4 shrink-0 items-center justify-center text-contrast opacity-90"
	>
		<CurseForgeIcon v-if="source === 'curseforge'" class="size-4 fill-current" aria-hidden="true" />
		<ModrinthIcon v-else class="size-3.5 fill-current" aria-hidden="true" />
	</span>
</template>
