<script setup lang="ts">
import { BotIcon, CheckCircleIcon, ExternalIcon, SparklesIcon, TrashIcon } from '@modrinth/assets'
import {
	Button,
	ConfirmModal,
	defineMessages,
	DropdownSelect,
	injectNotificationManager,
	Input,
	useVIntl,
} from '@modrinth/ui'
import { openUrl } from '@tauri-apps/plugin-opener'
import { computed, onMounted, ref, useTemplateRef } from 'vue'

import {
	AI_PROVIDER_PRESETS,
	aiChat,
	aiErrorMessage,
	type AiProvider,
	clearAiApiKey,
	hasAiApiKey,
	loadAiSettings,
	saveAiSettings,
	setAiApiKey,
} from '@/services/ai'

const { formatMessage } = useVIntl()
const { addNotification, handleError } = injectNotificationManager()

const settings = ref(loadAiSettings())
const hasKey = ref<boolean | null>(null)
const apiKey = ref('')
const keyBusy = ref(false)
const testing = ref(false)
const removeConfirmModal = useTemplateRef<InstanceType<typeof ConfirmModal>>('removeConfirmModal')

const preset = computed(() => AI_PROVIDER_PRESETS[settings.value.provider])
const providers = computed(() => Object.keys(AI_PROVIDER_PRESETS) as AiProvider[])

function displayProvider(provider: string): string {
	return AI_PROVIDER_PRESETS[provider as AiProvider]?.label ?? provider
}

const messages = defineMessages({
	title: {
		id: 'app.settings.integrations.ai.title',
		defaultMessage: 'AI assistant',
	},
	description: {
		id: 'app.settings.integrations.ai.description',
		defaultMessage:
			'Connect an OpenAI-compatible or Anthropic endpoint to build modpacks and chat about your instances. Requests are sent from the desktop backend, so the API key stays out of the webview.',
	},
	provider: {
		id: 'app.settings.integrations.ai.provider',
		defaultMessage: 'Provider',
	},
	baseUrl: {
		id: 'app.settings.integrations.ai.base-url',
		defaultMessage: 'API base URL',
	},
	model: {
		id: 'app.settings.integrations.ai.model',
		defaultMessage: 'Model',
	},
	apiKey: {
		id: 'app.settings.integrations.ai.api-key',
		defaultMessage: 'API key',
	},
	apiKeyPlaceholder: {
		id: 'app.settings.integrations.ai.api-key-placeholder',
		defaultMessage: 'Paste your provider API key',
	},
	saveKey: {
		id: 'app.settings.integrations.ai.save-key',
		defaultMessage: 'Save key',
	},
	removeKey: {
		id: 'app.settings.integrations.ai.remove-key',
		defaultMessage: 'Remove key',
	},
	saveSettings: {
		id: 'app.settings.integrations.ai.save-settings',
		defaultMessage: 'Save AI settings',
	},
	test: {
		id: 'app.settings.integrations.ai.test',
		defaultMessage: 'Test connection',
	},
	testSuccess: {
		id: 'app.settings.integrations.ai.test-success',
		defaultMessage: 'AI provider responded successfully',
	},
	testFailure: {
		id: 'app.settings.integrations.ai.test-failure',
		defaultMessage: 'AI connection failed',
	},
	saved: {
		id: 'app.settings.integrations.ai.saved',
		defaultMessage: 'AI settings saved',
	},
	keySaved: {
		id: 'app.settings.integrations.ai.key-saved',
		defaultMessage: 'AI API key saved',
	},
	keyRemoved: {
		id: 'app.settings.integrations.ai.key-removed',
		defaultMessage: 'AI API key removed',
	},
	removeConfirm: {
		id: 'app.settings.integrations.ai.remove-confirm',
		defaultMessage: 'Remove the stored AI API key?',
	},
	configured: {
		id: 'app.settings.integrations.ai.configured',
		defaultMessage: 'API key configured',
	},
	notConfigured: {
		id: 'app.settings.integrations.ai.not-configured',
		defaultMessage: 'No API key configured',
	},
	getKey: {
		id: 'app.settings.integrations.ai.get-key',
		defaultMessage: 'Get an API key',
	},
	privacy: {
		id: 'app.settings.integrations.ai.privacy',
		defaultMessage:
			'Build descriptions, chat messages, selected instance metadata and log excerpts you choose to analyze are sent to the configured provider. API keys are encrypted locally.',
	},
	customEndpoint: {
		id: 'app.settings.integrations.ai.custom-endpoint',
		defaultMessage: 'Remote endpoints must use HTTPS. Plain HTTP is only accepted for localhost.',
	},
})

function onProviderChange(value: string | number | null | undefined): void {
	const provider = String(value ?? '') as AiProvider
	if (!AI_PROVIDER_PRESETS[provider]) return
	settings.value = {
		provider,
		baseUrl: AI_PROVIDER_PRESETS[provider].baseUrl,
		model: AI_PROVIDER_PRESETS[provider].models[0],
	}
}

async function refreshKey(): Promise<void> {
	try {
		hasKey.value = await hasAiApiKey()
	} catch {
		hasKey.value = false
	}
}

async function saveKey(): Promise<void> {
	const value = apiKey.value.trim()
	if (!value) return
	keyBusy.value = true
	try {
		await setAiApiKey(value)
		apiKey.value = ''
		hasKey.value = true
		addNotification({ type: 'success', title: formatMessage(messages.keySaved) })
	} catch (err) {
		handleError(err)
	} finally {
		keyBusy.value = false
	}
}

function requestRemoveKey(): void {
	removeConfirmModal.value?.show()
}

async function removeKey(): Promise<void> {
	keyBusy.value = true
	try {
		await clearAiApiKey()
		hasKey.value = false
		addNotification({ type: 'success', title: formatMessage(messages.keyRemoved) })
	} catch (err) {
		handleError(err)
	} finally {
		keyBusy.value = false
	}
}

function saveSettings(): void {
	if (!settings.value.baseUrl.trim() || !settings.value.model.trim()) return
	saveAiSettings(settings.value)
	addNotification({ type: 'success', title: formatMessage(messages.saved) })
}

async function testConnection(): Promise<void> {
	if (!hasKey.value) {
		await refreshKey()
	}
	testing.value = true
	try {
		saveAiSettings(settings.value)
		await aiChat({
			...settings.value,
			messages: [{ role: 'user', content: 'Reply with exactly: OK' }],
			system: 'You are a connection test. Reply with exactly: OK',
			temperature: 0,
			maxTokens: 16,
		})
		addNotification({ type: 'success', title: formatMessage(messages.testSuccess) })
	} catch (err) {
		addNotification({
			type: 'error',
			title: formatMessage(messages.testFailure),
			text: aiErrorMessage(err),
		})
	} finally {
		testing.value = false
	}
}

function openProviderKeys(): void {
	void openUrl(preset.value.helpUrl)
}

onMounted(refreshKey)
</script>

<template>
	<div class="flex flex-col gap-6">
		<ConfirmModal
			ref="removeConfirmModal"
			:title="formatMessage(messages.removeKey)"
			:description="formatMessage(messages.removeConfirm)"
			:proceed-label="formatMessage(messages.removeKey)"
			@proceed="removeKey"
		/>
		<div>
			<div class="flex items-center gap-2">
				<SparklesIcon class="size-6 text-brand" aria-hidden="true" />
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
			<BotIcon v-else class="size-5 text-secondary" aria-hidden="true" />
			<span class="text-sm" :class="hasKey ? 'text-green' : 'text-secondary'">
				{{ hasKey ? formatMessage(messages.configured) : formatMessage(messages.notConfigured) }}
			</span>
			<Button
				v-if="hasKey"
				class="ml-auto"
				type="quiet"
				color="red"
				size="sm"
				:disabled="keyBusy"
				@click="requestRemoveKey"
			>
				<TrashIcon class="size-4" aria-hidden="true" />
				{{ formatMessage(messages.removeKey) }}
			</Button>
		</div>

		<div class="grid max-w-2xl gap-4">
			<label class="flex flex-col gap-1.5">
				<span class="text-sm font-semibold text-contrast">
					{{ formatMessage(messages.provider) }}
				</span>
				<DropdownSelect
					:model-value="settings.provider"
					:options="providers"
					:display-name="displayProvider"
					name="ai-provider"
					@update:model-value="onProviderChange"
				/>
			</label>

			<label class="flex flex-col gap-1.5">
				<span class="text-sm font-semibold text-contrast">
					{{ formatMessage(messages.baseUrl) }}
				</span>
				<Input
					v-model="settings.baseUrl"
					name="ai-base-url"
					placeholder="https://api.example.com/v1"
				/>
				<span class="text-xs text-secondary">{{ formatMessage(messages.customEndpoint) }}</span>
			</label>

			<label class="flex flex-col gap-1.5">
				<span class="text-sm font-semibold text-contrast">
					{{ formatMessage(messages.model) }}
				</span>
				<Input v-model="settings.model" name="ai-model" placeholder="gpt-4.1-mini" />
				<div class="flex flex-wrap gap-1.5">
					<button
						v-for="model in preset.models"
						:key="model"
						type="button"
						class="cursor-pointer rounded-full border border-solid border-divider bg-surface-2 px-2.5 py-1 text-xs text-secondary hover:border-brand hover:text-brand"
						@click="settings.model = model"
					>
						{{ model }}
					</button>
				</div>
			</label>

			<div class="flex flex-wrap gap-2">
				<Button type="colored" color="brand" @click="saveSettings">
					{{ formatMessage(messages.saveSettings) }}
				</Button>
				<Button :disabled="testing" :loading="testing" @click="testConnection">
					{{ formatMessage(messages.test) }}
				</Button>
			</div>
		</div>

		<form class="flex max-w-xl flex-col gap-3" @submit.prevent="saveKey">
			<label class="flex flex-col gap-1.5">
				<span class="text-sm font-semibold text-contrast">
					{{ formatMessage(messages.apiKey) }}
				</span>
				<Input
					v-model="apiKey"
					type="password"
					name="ai-api-key"
					autocomplete="off"
					:placeholder="formatMessage(messages.apiKeyPlaceholder)"
				/>
			</label>
			<div class="flex flex-wrap items-center gap-2">
				<Button
					type="colored"
					color="brand"
					native-type="submit"
					:disabled="keyBusy || !apiKey.trim()"
					:loading="keyBusy"
				>
					{{ formatMessage(messages.saveKey) }}
				</Button>
				<Button type="quiet" @click="openProviderKeys">
					<ExternalIcon class="size-4" aria-hidden="true" />
					{{ formatMessage(messages.getKey) }}
				</Button>
			</div>
		</form>

		<p class="m-0 max-w-2xl text-xs leading-relaxed text-secondary">
			{{ formatMessage(messages.privacy) }}
		</p>
	</div>
</template>
