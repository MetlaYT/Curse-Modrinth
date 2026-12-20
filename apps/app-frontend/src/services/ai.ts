import { invoke } from '@tauri-apps/api/core'

export type AiProvider = 'openai' | 'anthropic'

export interface AiMessage {
	role: 'system' | 'user' | 'assistant'
	content: string
}

export interface AiSettings {
	provider: AiProvider
	baseUrl: string
	model: string
}

export interface AiChatResponse {
	content: string
	model?: string | null
}

const AI_SETTINGS_KEY = 'modrinth-ai-settings'

export const AI_PROVIDER_PRESETS: Record<
	AiProvider,
	{ label: string; baseUrl: string; models: string[]; helpUrl: string }
> = {
	openai: {
		label: 'OpenAI',
		baseUrl: 'https://api.openai.com/v1',
		models: ['gpt-4.1-mini', 'gpt-4.1', 'gpt-4o-mini', 'gpt-4o'],
		helpUrl: 'https://platform.openai.com/api-keys',
	},
	anthropic: {
		label: 'Anthropic',
		baseUrl: 'https://api.anthropic.com',
		models: ['claude-sonnet-4-5', 'claude-3-7-sonnet-latest', 'claude-3-5-haiku-latest'],
		helpUrl: 'https://console.anthropic.com/settings/keys',
	},
}

export function loadAiSettings(): AiSettings {
	try {
		const stored = localStorage.getItem(AI_SETTINGS_KEY)
		if (stored) {
			const parsed = JSON.parse(stored) as Partial<AiSettings>
			const provider = parsed.provider === 'anthropic' ? 'anthropic' : 'openai'
			return {
				provider,
				baseUrl: parsed.baseUrl?.trim() || AI_PROVIDER_PRESETS[provider].baseUrl,
				model: parsed.model?.trim() || AI_PROVIDER_PRESETS[provider].models[0],
			}
		}
	} catch {
		// Fall through to defaults when local storage is unavailable or corrupt.
	}
	return {
		provider: 'openai',
		baseUrl: AI_PROVIDER_PRESETS.openai.baseUrl,
		model: AI_PROVIDER_PRESETS.openai.models[0],
	}
}

export function saveAiSettings(settings: AiSettings): void {
	localStorage.setItem(AI_SETTINGS_KEY, JSON.stringify(settings))
}

function parseJsonObject(raw: string): unknown {
	const trimmed = raw.trim()
	const unfenced = trimmed
		.replace(/^```(?:json)?\s*/i, '')
		.replace(/\s*```$/, '')
		.trim()
	try {
		return JSON.parse(unfenced)
	} catch {
		const start = unfenced.indexOf('{')
		const end = unfenced.lastIndexOf('}')
		if (start === -1 || end <= start) {
			throw new Error('The AI response did not contain a JSON object.')
		}
		return JSON.parse(unfenced.slice(start, end + 1))
	}
}

export async function hasAiApiKey(): Promise<boolean> {
	return invoke<boolean>('plugin:integrations|ai_has_api_key')
}

export async function setAiApiKey(apiKey: string): Promise<void> {
	return invoke('plugin:integrations|ai_set_api_key', { apiKey })
}

export async function clearAiApiKey(): Promise<void> {
	return invoke('plugin:integrations|ai_clear_api_key')
}

export async function aiChat(
	request: {
		provider: AiProvider
		baseUrl: string
		model: string
		messages: AiMessage[]
		system?: string
		temperature?: number
		maxTokens?: number
	},
	settings: AiSettings = loadAiSettings(),
): Promise<AiChatResponse> {
	return invoke<AiChatResponse>('plugin:integrations|ai_chat', {
		request: {
			provider: request.provider ?? settings.provider,
			baseUrl: request.baseUrl ?? settings.baseUrl,
			model: request.model ?? settings.model,
			messages: request.messages,
			system: request.system,
			temperature: request.temperature ?? 0.2,
			maxTokens: request.maxTokens ?? 4096,
		},
	})
}

export async function requestAiJson<T>(system: string, user: string, maxTokens = 4096): Promise<T> {
	const response = await aiChat({
		...loadAiSettings(),
		messages: [{ role: 'user', content: user }],
		system,
		temperature: 0.1,
		maxTokens,
	})
	return parseJsonObject(response.content) as T
}

export function aiErrorMessage(error: unknown): string {
	if (error instanceof Error) return error.message
	if (typeof error === 'string') return error
	return JSON.stringify(error)
}
