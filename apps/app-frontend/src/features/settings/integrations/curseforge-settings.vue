<script setup lang="ts">
import { CheckCircleIcon, CurseForgeIcon, ExternalIcon, TrashIcon } from '@modrinth/assets'
import {
	Button,
	ConfirmModal,
	defineMessages,
	injectNotificationManager,
	Input,
	useVIntl,
} from '@modrinth/ui'
import { openUrl } from '@tauri-apps/plugin-opener'
import { onMounted, ref, useTemplateRef } from 'vue'

import {
	clearCurseForgeApiKey,
	hasCurseForgeApiKey,
	setCurseForgeApiKey,
} from '@/services/curseforge'

const { formatMessage } = useVIntl()
const { addNotification, handleError } = injectNotificationManager()

const hasKey = ref<boolean | null>(null)
const apiKey = ref('')
const busy = ref(false)
const removeConfirmModal = useTemplateRef<InstanceType<typeof ConfirmModal>>('removeConfirmModal')

const messages = defineMessages({
	title: {
		id: 'app.settings.integrations.curseforge.title',
		defaultMessage: 'CurseForge',
	},
	description: {
		id: 'app.settings.integrations.curseforge.description',
		defaultMessage:
			'Optionally connect your own CurseForge API key. Without a key the catalog uses a public CurseForge API mirror; with a key it uses the official CurseForge API. The key is encrypted on this computer and is only used by the desktop backend.',
	},
	getKey: {
		id: 'app.settings.integrations.curseforge.get-key',
		defaultMessage: 'Get an API key',
	},
	apiKeyLabel: {
		id: 'app.settings.integrations.curseforge.api-key-label',
		defaultMessage: 'API key',
	},
	apiKeyPlaceholder: {
		id: 'app.settings.integrations.curseforge.api-key-placeholder',
		defaultMessage: 'Paste your CurseForge API key',
	},
	save: {
		id: 'app.settings.integrations.curseforge.save',
		defaultMessage: 'Save and verify',
	},
	remove: {
		id: 'app.settings.integrations.curseforge.remove',
		defaultMessage: 'Remove key',
	},
	configured: {
		id: 'app.settings.integrations.curseforge.configured',
		defaultMessage: 'API key configured',
	},
	notConfigured: {
		id: 'app.settings.integrations.curseforge.not-configured',
		defaultMessage: 'No API key configured — using public mirror',
	},
	saved: {
		id: 'app.settings.integrations.curseforge.saved',
		defaultMessage: 'CurseForge API key verified and saved',
	},
	removed: {
		id: 'app.settings.integrations.curseforge.removed',
		defaultMessage: 'CurseForge API key removed',
	},
	removeConfirm: {
		id: 'app.settings.integrations.curseforge.remove-confirm',
		defaultMessage: 'Remove the stored CurseForge API key?',
	},
	encryptedNote: {
		id: 'app.settings.integrations.curseforge.encrypted-note',
		defaultMessage:
			'The key is stored with AES-256-GCM encryption in the app data directory with owner-only file permissions. It is never exposed to web pages.',
	},
})

async function refresh(): Promise<void> {
	try {
		hasKey.value = await hasCurseForgeApiKey()
	} catch (err) {
		hasKey.value = false
		handleError(err)
	}
}

async function saveKey(): Promise<void> {
	const value = apiKey.value.trim()
	if (!value) return
	busy.value = true
	try {
		await setCurseForgeApiKey(value)
		apiKey.value = ''
		hasKey.value = true
		window.dispatchEvent(new Event('curseforge-key-changed'))
		addNotification({ type: 'success', title: formatMessage(messages.saved) })
	} catch (err) {
		handleError(err)
	} finally {
		busy.value = false
	}
}

function requestRemoveKey(): void {
	removeConfirmModal.value?.show()
}

async function removeKey(): Promise<void> {
	busy.value = true
	try {
		await clearCurseForgeApiKey()
		hasKey.value = false
		window.dispatchEvent(new Event('curseforge-key-changed'))
		addNotification({ type: 'success', title: formatMessage(messages.removed) })
	} catch (err) {
		handleError(err)
	} finally {
		busy.value = false
	}
}

function openCurseForgeConsole(): void {
	void openUrl('https://console.curseforge.com/?#/api-keys')
}

onMounted(refresh)
</script>

<template>
	<div class="flex flex-col gap-6">
		<ConfirmModal
			ref="removeConfirmModal"
			:title="formatMessage(messages.remove)"
			:description="formatMessage(messages.removeConfirm)"
			:proceed-label="formatMessage(messages.remove)"
			@proceed="removeKey"
		/>
		<div>
			<div class="flex items-center gap-2">
				<CurseForgeIcon class="size-6 text-orange" aria-hidden="true" />
				<h2 class="m-0 text-lg font-semibold text-contrast">
					{{ formatMessage(messages.title) }}
				</h2>
			</div>
			<p class="m-0 mt-2 leading-tight text-secondary">
				{{ formatMessage(messages.description) }}
			</p>
		</div>

		<div
			class="flex items-center gap-2 rounded-xl border border-solid border-divider bg-surface-2 p-3"
		>
			<CheckCircleIcon v-if="hasKey" class="size-5 text-green" aria-hidden="true" />
			<span class="text-sm" :class="hasKey ? 'text-green' : 'text-secondary'">
				{{ hasKey ? formatMessage(messages.configured) : formatMessage(messages.notConfigured) }}
			</span>
			<Button
				v-if="hasKey"
				class="ml-auto"
				type="quiet"
				color="red"
				size="sm"
				:disabled="busy"
				@click="requestRemoveKey"
			>
				<TrashIcon class="size-4" aria-hidden="true" />
				{{ formatMessage(messages.remove) }}
			</Button>
		</div>

		<form class="flex max-w-xl flex-col gap-3" @submit.prevent="saveKey">
			<label class="flex flex-col gap-1.5">
				<span class="text-sm font-semibold text-contrast">
					{{ formatMessage(messages.apiKeyLabel) }}
				</span>
				<Input
					v-model="apiKey"
					type="password"
					name="curseforge-api-key"
					autocomplete="off"
					:placeholder="formatMessage(messages.apiKeyPlaceholder)"
				/>
			</label>
			<div class="flex flex-wrap items-center gap-2">
				<Button
					type="colored"
					color="brand"
					native-type="submit"
					:disabled="busy || !apiKey.trim()"
					:loading="busy"
				>
					{{ formatMessage(messages.save) }}
				</Button>
				<Button type="quiet" @click="openCurseForgeConsole">
					<ExternalIcon class="size-4" aria-hidden="true" />
					{{ formatMessage(messages.getKey) }}
				</Button>
			</div>
		</form>

		<p class="m-0 max-w-xl text-xs leading-relaxed text-secondary">
			{{ formatMessage(messages.encryptedNote) }}
		</p>
	</div>
</template>
