import { computed, ref, watch } from 'vue'

export const CONTENT_SOURCES = ['modrinth', 'curseforge'] as const
export const CURSEFORGE_MODE_CLASS = 'curseforge-mode'

export type ContentSource = (typeof CONTENT_SOURCES)[number]

const SOURCE_STORAGE_KEY = 'modrinth-content-source'

function loadSource(): ContentSource {
	try {
		const stored = window.localStorage.getItem(SOURCE_STORAGE_KEY)
		if (stored && (CONTENT_SOURCES as readonly string[]).includes(stored)) {
			return stored as ContentSource
		}
	} catch {
		// storage blocked or full
	}

	return 'modrinth'
}

const source = ref<ContentSource>(loadSource())
const isCurseForge = computed(() => source.value === 'curseforge')

function applySource(value: ContentSource): void {
	document.documentElement.classList.toggle(CURSEFORGE_MODE_CLASS, value === 'curseforge')
}

applySource(source.value)

watch(source, (value) => {
	applySource(value)
	try {
		window.localStorage.setItem(SOURCE_STORAGE_KEY, value)
	} catch {
		// storage blocked or full
	}
})

function setSource(value: ContentSource): void {
	source.value = value
}

function toggleSource(): void {
	source.value = source.value === 'curseforge' ? 'modrinth' : 'curseforge'
}

const contentSource = {
	source,
	isCurseForge,
	setSource,
	toggleSource,
	options: CONTENT_SOURCES,
}

export function useSource() {
	return contentSource
}
