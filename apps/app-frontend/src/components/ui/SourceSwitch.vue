<script setup lang="ts">
import { CurseForgeIcon, ModrinthIcon } from '@modrinth/assets'
import { defineMessages, useVIntl } from '@modrinth/ui'
import { computed } from 'vue'

import { type ContentSource, useSource } from '@/composables/use-source'

const { formatMessage } = useVIntl()
const { source, setSource } = useSource()

const messages = defineMessages({
	modrinth: {
		id: 'app.source-switch.modrinth',
		defaultMessage: 'Modrinth catalog',
	},
	curseforge: {
		id: 'app.source-switch.curseforge',
		defaultMessage: 'CurseForge catalog',
	},
})

const modrinthLabel = computed(() => formatMessage(messages.modrinth))
const curseforgeLabel = computed(() => formatMessage(messages.curseforge))

function select(value: ContentSource): void {
	setSource(value)
}
</script>

<template>
	<div class="source-switch" role="radiogroup">
		<button
			v-tooltip.right="modrinthLabel"
			type="button"
			role="radio"
			:aria-checked="source === 'modrinth'"
			:aria-label="modrinthLabel"
			class="source-option"
			:class="{ active: source === 'modrinth' }"
			@click="select('modrinth')"
		>
			<ModrinthIcon class="size-4" />
		</button>
		<button
			v-tooltip.right="curseforgeLabel"
			type="button"
			role="radio"
			:aria-checked="source === 'curseforge'"
			:aria-label="curseforgeLabel"
			class="source-option"
			:class="{ active: source === 'curseforge' }"
			@click="select('curseforge')"
		>
			<CurseForgeIcon class="size-4" />
		</button>
	</div>
</template>

<style lang="scss" scoped>
.source-switch {
	display: flex;
	align-items: center;
	justify-content: center;
	gap: 0.125rem;
	width: 3rem;
	height: 1.75rem;
	margin: 0 auto 0.25rem;
	padding: 0.125rem;
	border-radius: 999999999px;
	background-color: var(--surface-4);
	border: 1px solid var(--surface-5);
}

.source-option {
	display: flex;
	align-items: center;
	justify-content: center;
	flex: 1;
	height: 100%;
	padding: 0;
	border: none;
	border-radius: 999999999px;
	background: transparent;
	color: var(--color-secondary);
	cursor: pointer;
	transition:
		background-color 0.2s ease,
		color 0.2s ease;

	&:hover {
		color: var(--color-contrast);
	}

	&.active {
		background-color: var(--color-brand);
		color: var(--color-accent-contrast);
	}
}
</style>
