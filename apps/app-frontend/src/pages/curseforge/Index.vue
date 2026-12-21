<script setup lang="ts">
import type { Labrinth } from '@modrinth/api-client'
import { CheckIcon, PlusIcon, SpinnerIcon } from '@modrinth/assets'
import {
	BrowsePageLayout,
	type BrowseSearchResponse,
	BrowseSidebar,
	type CardAction,
	commonMessages,
	defineMessages,
	injectNotificationManager,
	provideBrowseManager,
	type Tags,
	useBrowseSearch,
	useVIntl,
} from '@modrinth/ui'
import { computed, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'

import { toError } from '@/helpers/errors'
import { get as getInstance, getInstanceIconUrl } from '@/helpers/instance'
import { get_game_versions } from '@/helpers/tags'
import type { GameInstance } from '@/helpers/types'
import {
	CURSEFORGE_CLASS_IDS,
	CURSEFORGE_LOADER_TYPES,
	CURSEFORGE_SORT_FIELDS,
	type CurseForgeCategory,
	type CurseForgeMod,
	type CurseForgeProjectType,
	getCurseForgeCategories,
	getInstalledCurseForgeProjectIds,
	installCurseForgeProject,
	searchCurseForge,
} from '@/services/curseforge'

const route = useRoute()
const router = useRouter()
const { formatMessage } = useVIntl()
const { addNotification, handleError } = injectNotificationManager()

const CURSEFORGE_PROJECT_TYPES: CurseForgeProjectType[] = [
	'modpack',
	'mod',
	'resourcepack',
	'datapack',
	'shader',
]

const CURSEFORGE_LOADERS: Labrinth.Tags.v2.Loader[] = [
	{ name: 'forge', icon: '', supported_project_types: ['mod', 'modpack'] },
	{ name: 'fabric', icon: '', supported_project_types: ['mod', 'modpack'] },
	{ name: 'quilt', icon: '', supported_project_types: ['mod', 'modpack'] },
	{ name: 'neoforge', icon: '', supported_project_types: ['mod', 'modpack'] },
]

const LOADER_NAMES = new Set(Object.keys(CURSEFORGE_LOADER_TYPES))
const LOADER_NAME_BY_TYPE = new Map(
	Object.entries(CURSEFORGE_LOADER_TYPES).map(([name, type]) => [type, name]),
)

const SORT_FIELD_BY_NAME: Record<string, number> = {
	relevance: CURSEFORGE_SORT_FIELDS.popularity,
	downloads: CURSEFORGE_SORT_FIELDS.totalDownloads,
	follows: CURSEFORGE_SORT_FIELDS.popularity,
	newest: CURSEFORGE_SORT_FIELDS.lastUpdated,
	updated: CURSEFORGE_SORT_FIELDS.lastUpdated,
}

const messages = defineMessages({
	modpacksProjectType: {
		id: 'app.browse.project-type.modpacks',
		defaultMessage: 'Modpacks',
	},
	modsProjectType: { id: 'app.browse.project-type.mods', defaultMessage: 'Mods' },
	resourcePacksProjectType: {
		id: 'app.browse.project-type.resource-packs',
		defaultMessage: 'Resource Packs',
	},
	dataPacksProjectType: {
		id: 'app.browse.project-type.data-packs',
		defaultMessage: 'Data Packs',
	},
	shadersProjectType: { id: 'app.browse.project-type.shaders', defaultMessage: 'Shaders' },
	backToInstance: {
		id: 'app.browse.back-to-instance',
		defaultMessage: 'Back to instance',
	},
	installedTitle: {
		id: 'app.curseforge.installed-title',
		defaultMessage: 'Установлено с CurseForge',
	},
	installedText: {
		id: 'app.curseforge.installed-text',
		defaultMessage: '{project} ({file}) добавлен в {instance}.',
	},
})

const instance = ref<GameInstance | null>(null)
const installedProjectIds = ref<Set<number>>(new Set())
const installingProjectIds = ref<Set<number>>(new Set())

async function loadInstance(): Promise<void> {
	const instanceId = typeof route.query.i === 'string' ? route.query.i : null
	if (!instanceId) {
		instance.value = null
		installedProjectIds.value = new Set()
		return
	}
	try {
		instance.value = await getInstance(instanceId)
		installedProjectIds.value = await getInstalledCurseForgeProjectIds(instanceId)
	} catch (error) {
		instance.value = null
		console.warn('Could not load the instance for CurseForge installs', error)
	}
}

function normalizeProjectType(value: unknown): CurseForgeProjectType {
	if (
		typeof value === 'string' &&
		(CURSEFORGE_PROJECT_TYPES as readonly string[]).includes(value)
	) {
		return value as CurseForgeProjectType
	}
	return 'modpack'
}

const initialProjectType = normalizeProjectType(route.params.projectType)
const projectType = ref<string>(initialProjectType)

if (!route.params.projectType || String(route.params.projectType) !== initialProjectType) {
	void router.replace({ path: `/curseforge/${initialProjectType}`, query: route.query })
}

const availableGameVersions = ref<Labrinth.Tags.v2.GameVersion[]>([])
const categoriesByType = ref<Partial<Record<CurseForgeProjectType, CurseForgeCategory[]>>>({})

async function loadGameVersions(): Promise<void> {
	try {
		const versions = (await get_game_versions()) as Array<{
			version: string
			version_type: string
		}>
		availableGameVersions.value = versions.map((version) => ({
			version: version.version,
			version_type: version.version_type === 'release' ? 'release' : 'snapshot',
			date: '',
			major: false,
		}))
	} catch (error) {
		console.warn('Could not load Minecraft versions for CurseForge filters', error)
	}
}

async function loadCategoriesFor(type: CurseForgeProjectType): Promise<void> {
	if (categoriesByType.value[type]) return

	try {
		const response = await getCurseForgeCategories(CURSEFORGE_CLASS_IDS[type])
		categoriesByType.value = {
			...categoriesByType.value,
			[type]: response.data ?? [],
		}
	} catch (error) {
		categoriesByType.value = {
			...categoriesByType.value,
			[type]: [],
		}
		console.warn(`Could not load CurseForge categories for ${type}`, error)
	}
}

await Promise.all([loadGameVersions(), loadCategoriesFor(initialProjectType), loadInstance()])

watch(
	() => route.query.i,
	() => void loadInstance(),
)

const tags = computed<Tags>(() => {
	const type = normalizeProjectType(projectType.value)
	const categories: Labrinth.Tags.v2.Category[] = (categoriesByType.value[type] ?? []).map(
		(category) => ({
			icon: '',
			name: category.name,
			project_type: type,
			header: 'categories',
		}),
	)

	return {
		gameVersions: availableGameVersions.value,
		loaders: CURSEFORGE_LOADERS,
		categories,
	}
})

function extractQuotedValues(expression: string): string[] {
	const values: string[] = []
	const tokenPattern = /`([^`]*)`|'((?:[^'\\]|\\.)*)'|"([^"]*)"/g
	for (const match of expression.matchAll(tokenPattern)) {
		const raw = match[1] ?? match[2] ?? match[3] ?? ''
		values.push(raw.replace(/\\(.)/g, '$1'))
	}
	return values
}

function extractFilterField(newFilters: string, field: string): string[] {
	const values: string[] = []
	const fieldPattern = new RegExp(
		`\\b${field}\\s*(?:=|IN)\\s*(\\[[^\\]]*\\]|` + '`[^`]*`' + `|'(?:[^'\\\\]|\\\\.)*'|"[^"]*")`,
		'g',
	)

	for (const match of newFilters.matchAll(fieldPattern)) {
		values.push(...extractQuotedValues(match[1] ?? ''))
	}

	return values
}

function parseCurseForgeFilters(newFilters: string): {
	categoryNames: string[]
	loaders: string[]
	gameVersions: string[]
} {
	const categoryValues = extractFilterField(newFilters, 'categories')
	const loaders: string[] = []
	const categoryNames: string[] = []

	for (const value of categoryValues) {
		const normalized = value.toLowerCase()
		if (LOADER_NAMES.has(normalized)) {
			loaders.push(normalized)
		} else {
			categoryNames.push(value)
		}
	}

	return {
		categoryNames,
		loaders,
		gameVersions: extractFilterField(newFilters, 'game_versions'),
	}
}

function getProjectTypeForMod(mod: CurseForgeMod, fallback: CurseForgeProjectType) {
	for (const type of CURSEFORGE_PROJECT_TYPES) {
		if (CURSEFORGE_CLASS_IDS[type] === mod.classId) {
			return type
		}
	}
	return fallback
}

function modToSearchProject(
	mod: CurseForgeMod,
	fallbackType: CurseForgeProjectType,
): Labrinth.Search.v3.ResultSearchProject {
	const type = getProjectTypeForMod(mod, fallbackType)
	const categoryNames = new Set<string>()
	for (const category of mod.categories ?? []) {
		if (category?.name) categoryNames.add(category.name)
	}
	if (mod.primaryCategory?.name) categoryNames.add(mod.primaryCategory.name)

	const loaderNames = new Set<string>()
	for (const index of mod.latestFilesIndexes ?? []) {
		if (index.modLoader == null) continue
		const loaderName = LOADER_NAME_BY_TYPE.get(index.modLoader)
		if (loaderName) loaderNames.add(loaderName)
	}

	const gallery = (mod.screenshots ?? [])
		.map((screenshot) => screenshot.thumbnailUrl || screenshot.url)
		.filter((url): url is string => !!url)
	const authorNames = (mod.authors ?? []).map((author) => author.name).filter(Boolean)
	const firstAuthorId = mod.authors?.[0]?.id
	const dateModified = mod.dateModified || mod.dateReleased || mod.dateCreated

	return {
		project_id: String(mod.id),
		project_types: [type],
		all_project_types: [type],
		slug: mod.slug || null,
		author: authorNames.length ? authorNames.join(', ') : 'Unknown',
		author_id: firstAuthorId != null ? String(firstAuthorId) : null,
		organization: null,
		organization_id: null,
		name: mod.name,
		summary: mod.summary,
		categories: Array.from(categoryNames),
		display_categories: Array.from(categoryNames),
		downloads: mod.downloadCount ?? 0,
		follows: undefined as unknown as number,
		icon_url: mod.logo?.thumbnailUrl ?? mod.logo?.url ?? null,
		date_created: mod.dateCreated,
		date_modified: dateModified,
		license: '',
		gallery,
		featured_gallery: gallery[0] ?? null,
		color: null,
		loaders: Array.from(loaderNames),
		project_loader_fields: {},
		disclosure_types: [],
	}
}

let lastSearchError: string | null = null

async function search(requestParams: string): Promise<BrowseSearchResponse> {
	const params = new URLSearchParams(
		requestParams.startsWith('?') ? requestParams.slice(1) : requestParams,
	)
	const parsedLimit = Number.parseInt(params.get('limit') ?? '20', 10)
	const limit = Number.isFinite(parsedLimit) ? Math.min(50, Math.max(1, parsedLimit)) : 20
	const offset = Math.max(0, Number.parseInt(params.get('offset') ?? '0', 10) || 0)
	const query = params.get('query') ?? ''
	const sortName = params.get('index') ?? 'relevance'
	const parsedFilters = parseCurseForgeFilters(params.get('new_filters') ?? '')
	const activeType = normalizeProjectType(projectType.value)
	const categoryList = categoriesByType.value[activeType] ?? []

	const selectedCategories = parsedFilters.categoryNames.length
		? categoryList.filter((category) =>
				parsedFilters.categoryNames.some(
					(name) =>
						name.toLowerCase() === category.name.toLowerCase() ||
						name.toLowerCase() === (category.slug ?? '').toLowerCase(),
				),
			)
		: []
	const loaderName = parsedFilters.loaders[0]
	const modLoaderType = loaderName ? CURSEFORGE_LOADER_TYPES[loaderName] : undefined
	const gameVersion = parsedFilters.gameVersions[0]

	try {
		const response = await searchCurseForge({
			searchFilter: query.trim() || undefined,
			classId: CURSEFORGE_CLASS_IDS[activeType],
			gameVersion: gameVersion || undefined,
			modLoaderType,
			categoryId: selectedCategories[0]?.id,
			index: offset,
			pageSize: limit,
			sortField: SORT_FIELD_BY_NAME[sortName] ?? CURSEFORGE_SORT_FIELDS.popularity,
			sortOrder: 'desc',
		})

		lastSearchError = null
		const hits = (response.data ?? []).map((mod) => modToSearchProject(mod, activeType))
		return {
			projectHits: hits,
			serverHits: [],
			total_hits: response.pagination?.totalCount ?? hits.length,
			per_page: limit,
		}
	} catch (err) {
		console.error('CurseForge search error:', err)
		const error = toError(err)
		if (lastSearchError !== error.message) {
			lastSearchError = error.message
			handleError(error)
		}
		return {
			projectHits: [],
			serverHits: [],
			total_hits: 0,
			per_page: limit,
		}
	}
}

const browseRouteActive = computed(
	() => route.name === 'CurseForge' && route.path.startsWith('/curseforge'),
)

const maxResultsOptions = computed(() => [5, 10, 15, 20, 50])

const instanceFilters = computed(() => {
	const current = instance.value
	const type = normalizeProjectType(projectType.value)
	if (!current || type === 'modpack' || type === 'resourcepack') return []
	const filters = []
	if (current.game_version && !(type === 'shader' && current.loader === 'vanilla')) {
		filters.push({ type: 'game_version', option: current.game_version })
	}
	if (type === 'mod' && current.loader in CURSEFORGE_LOADER_TYPES && current.loader !== 'quilt') {
		filters.push({ type: 'mod_loader', option: current.loader })
	}
	return filters
})

const searchState = useBrowseSearch({
	projectType,
	tags,
	active: browseRouteActive,
	providedFilters: instanceFilters,
	search,
	persistentQueryParams: ['i'],
	maxResultsOptions,
})

let routeTypeLoadId = 0

watch(
	() => route.params.projectType,
	async (value) => {
		if (!browseRouteActive.value) return

		const next = normalizeProjectType(value)
		if (!value) {
			void router.replace({
				path: `/curseforge/${normalizeProjectType(projectType.value)}`,
				query: route.query,
			})
			return
		}
		if (next === normalizeProjectType(projectType.value)) return

		const loadId = ++routeTypeLoadId
		await loadCategoriesFor(next)
		if (loadId !== routeTypeLoadId || !browseRouteActive.value) return

		searchState.currentFilters.value = []
		projectType.value = next
	},
)

const hiddenFilterTypes = computed(() => {
	const hidden = ['environment', 'license', 'advanced', 'compatible_dependency_project_ids']
	if (normalizeProjectType(projectType.value) === 'shader') {
		hidden.push('shader_loader')
	}
	return hidden
})

const selectableProjectTypes = computed(() => {
	const instanceId = route.query.i
	const suffix = instanceId ? `?i=${encodeURIComponent(String(instanceId))}` : ''

	return [
		{
			label: formatMessage(messages.modpacksProjectType),
			href: `/curseforge/modpack${suffix}`,
			shown: !instance.value,
		},
		{ label: formatMessage(messages.modsProjectType), href: `/curseforge/mod${suffix}` },
		{
			label: formatMessage(messages.resourcePacksProjectType),
			href: `/curseforge/resourcepack${suffix}`,
		},
		{
			label: formatMessage(messages.dataPacksProjectType),
			href: `/curseforge/datapack${suffix}`,
		},
		{ label: formatMessage(messages.shadersProjectType), href: `/curseforge/shader${suffix}` },
	]
})

function getProjectLink(result: Labrinth.Search.v3.ResultSearchProject) {
	return {
		path: `/curseforge/project/${result.project_id}`,
		query: route.query.i ? { i: String(route.query.i) } : undefined,
	}
}

function setInstalling(modId: number, installing: boolean) {
	const next = new Set(installingProjectIds.value)
	if (installing) next.add(modId)
	else next.delete(modId)
	installingProjectIds.value = next
}

async function installToInstance(result: Labrinth.Search.v3.ResultSearchProject) {
	const current = instance.value
	const modId = Number(result.project_id)
	const type = normalizeProjectType(result.project_types[0] ?? projectType.value)
	if (!current || type === 'modpack' || installingProjectIds.value.has(modId)) return

	setInstalling(modId, true)
	try {
		const file = await installCurseForgeProject(modId, type, current, installedProjectIds.value)
		installedProjectIds.value = new Set([...installedProjectIds.value, modId])
		void getInstalledCurseForgeProjectIds(current.id).then((ids) => {
			installedProjectIds.value = new Set([...installedProjectIds.value, ...ids])
		})
		addNotification({
			type: 'success',
			title: formatMessage(messages.installedTitle),
			text: formatMessage(messages.installedText, {
				project: result.name,
				file: file.displayName || file.fileName,
				instance: current.name,
			}),
		})
	} catch (error) {
		handleError(toError(error))
	} finally {
		setInstalling(modId, false)
	}
}

function getCardActions(
	result: Labrinth.Search.v3.ResultSearchProject,
	_currentProjectType: string,
): CardAction[] {
	const modId = Number(result.project_id)
	const type = normalizeProjectType(result.project_types[0] ?? projectType.value)
	if (instance.value && type !== 'modpack') {
		const installing = installingProjectIds.value.has(modId)
		const installed = installedProjectIds.value.has(modId)
		return [
			{
				key: 'install',
				label: formatMessage(
					installing
						? commonMessages.installingLabel
						: installed
							? commonMessages.installedLabel
							: commonMessages.installButton,
				),
				icon: installing ? SpinnerIcon : installed ? CheckIcon : PlusIcon,
				iconClass: installing ? 'animate-spin' : undefined,
				disabled: installing || installed,
				color: 'brand',
				type: 'outlined',
				onClick: () => installToInstance(result),
			},
		]
	}
	return [
		{
			key: 'install',
			label: formatMessage(commonMessages.installButton),
			icon: PlusIcon,
			color: 'brand',
			type: 'outlined',
			onClick: async () => {
				const query: Record<string, string> = { install: '1' }
				if (route.query.i) query.i = String(route.query.i)
				await router.push({
					path: `/curseforge/project/${result.project_id}`,
					query,
				})
			},
		},
	]
}

const installContext = computed(() => {
	const current = instance.value
	if (!current) return null
	return {
		name: current.name,
		loader: current.loader,
		gameVersion: current.game_version,
		iconSrc: getInstanceIconUrl(current.icon_path),
		backUrl: `/instance/${encodeURIComponent(current.id)}`,
		backLabel: formatMessage(messages.backToInstance),
		heading: formatMessage(commonMessages.installingContentLabel),
	}
})

provideBrowseManager({
	tags,
	projectType,
	...searchState,
	advancedFiltersCollapsed: ref(true),
	dismissedPhotosensitivityFilterWarning: ref(true),
	getProjectLink,
	getServerProjectLink: getProjectLink,
	selectableProjectTypes,
	showProjectTypeTabs: computed(() => true),
	maxResultsOptions,
	variant: 'app',
	getCardActions,
	installContext,
	providedFilters: instanceFilters,
	projectSource: 'curseforge',
	hiddenFilterTypes,
	showHideInstalled: computed(() => false),
	showHideSelected: computed(() => false),
	showServerOnly: computed(() => false),
	filtersMenuOpen: ref(false),
	offline: computed(() => false),
})

void searchState.refreshSearch()
</script>

<template>
	<div class="flex flex-col gap-2 p-6">
		<BrowsePageLayout />
		<Teleport v-if="browseRouteActive" to="#sidebar-teleport-target">
			<BrowseSidebar />
		</Teleport>
	</div>
</template>
