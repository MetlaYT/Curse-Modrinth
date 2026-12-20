<template>
	<div
		class="curse-modrinth-logo inline-flex shrink-0 items-center gap-2 font-extrabold leading-none tracking-tight text-contrast pointer-events-none select-none"
		role="img"
		aria-label="Curse Modrinth"
	>
		<CurseModrinthIcon class="logo-mark" mono />
		<span>Curse Modrinth</span>
	</div>
</template>

<script setup lang="ts">
import CurseModrinthIcon from './CurseModrinthIcon.vue'
</script>

<style scoped>
.curse-modrinth-logo {
	font-family: inherit;
}

.logo-mark {
	display: block;
	flex: none;
	width: 1.45em;
	height: 1.45em;
	color: var(--color-brand);
}
</style>
