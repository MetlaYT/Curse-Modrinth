<script setup lang="ts">
import {
	CheckIcon,
	CurseForgeIcon,
	FileTextIcon,
	HammerIcon,
	MessageIcon,
	SendIcon,
	SparklesIcon,
	SpinnerIcon,
	TrashIcon,
	XIcon,
} from '@modrinth/assets'
import {
	BasicMarkdownText,
	Button,
	DropdownSelect,
	injectModrinthClient,
	injectNotificationManager,
	Input,
	Textarea,
	useFormatNumber,
} from '@modrinth/ui'
import { computed, nextTick, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'

import { injectSettingsActions } from '@/features/settings/settings-actions'
import { get_project_many } from '@/helpers/cache.js'
import {
	install_create_instance,
	installJobInstanceId,
	wait_for_install_job,
} from '@/helpers/install'
import {
	get_projects,
	install_project_with_dependencies,
	list as listInstances,
} from '@/helpers/instance'
import { get_latest_log_cursor } from '@/helpers/logs.js'
import { get_game_versions } from '@/helpers/tags'
import type { GameInstance, InstanceLoader } from '@/helpers/types'
import { injectAppEvents } from '@/providers/app-events'
import {
	aiChat,
	aiErrorMessage,
	type AiMessage,
	hasAiApiKey,
	loadAiSettings,
	requestAiJson,
} from '@/services/ai'
import {
	CURSEFORGE_LOADER_TYPES,
	type CurseForgeFile,
	type CurseForgeMod,
	getCurseForgeFiles,
	getCurseForgeLoader,
	getCurseForgeMcVersion,
	hasCurseForgeApiKey,
	installCurseForgeFile,
	resolveCurseForgeInstallPlan,
	searchCurseForge,
} from '@/services/curseforge'

type Tab = 'builder' | 'chat'
type CatalogSource = 'modrinth' | 'curseforge'

interface CatalogCandidate {
	key: string
	source: CatalogSource
	id: string
	name: string
	summary: string
	iconUrl: string | null
	author: string
	downloads: number
	categories: string[]
	distributable: boolean
}

interface BuildProject extends CatalogCandidate {
	reason: string
	versionId: string | null
	versionName: string | null
	fileId: number | null
	fileName: string | null
	selected: boolean
}

interface ExcludedProject {
	name: string
	reason: string
}

interface BuildPlan {
	name: string
	description: string
	notes: string
	gameVersion: string
	loader: InstanceLoader
	projects: BuildProject[]
	excluded: ExcludedProject[]
}

interface IntentResponse {
	gameVersion?: string
	loader?: string
	keywords?: string[]
	summary?: string
}

interface SelectionResponse {
	name?: string
	description?: string
	notes?: string
	projects?: Array<{ source?: string; id?: string; reason?: string }>
}

const SUPPORTED_LOADERS: InstanceLoader[] = ['fabric', 'forge', 'neoforge', 'quilt']
const LOADER_LABELS: Record<string, string> = {
	fabric: 'Fabric',
	forge: 'Forge',
	neoforge: 'NeoForge',
	quilt: 'Quilt',
	vanilla: 'Vanilla',
}
const MAX_CANDIDATES = 32
const MAX_PLAN_PROJECTS = 24
const MAX_LOG_CHARS = 50_000

const client = injectModrinthClient()
const router = useRouter()
const settingsActions = injectSettingsActions()
const appEvents = injectAppEvents()
const { addNotification, handleError } = injectNotificationManager()
const formatNumber = useFormatNumber()

const activeTab = ref<Tab>('builder')
const hasAiKey = ref<boolean | null>(null)
const hasCfKey = ref(false)
const gameVersions = ref<string[]>([])
const instances = ref<GameInstance[]>([])

const prompt = ref('')
const requestedGameVersion = ref('')
const requestedLoader = ref('')
const generating = ref(false)
const builderStatus = ref('')
const builderError = ref<string | null>(null)
const plan = ref<BuildPlan | null>(null)
const candidateCount = ref(0)

const targetMode = ref<'new' | 'existing'>('new')
const newInstanceName = ref('')
const targetInstanceId = ref('')
const installing = ref(false)
const installLog = ref<string[]>([])
const installedInstanceId = ref<string | null>(null)

const chatMessages = ref<AiMessage[]>([])
const chatInput = ref('')
const chatLoading = ref(false)
const chatError = ref<string | null>(null)
const chatInstanceId = ref('')
const attachedLog = ref<{ name: string; content: string } | null>(null)
const logLoading = ref(false)

const versionOptions = computed(() => ['', ...gameVersions.value])
const loaderOptions = computed(() => ['', ...SUPPORTED_LOADERS])
const instanceOptions = computed(() => ['', ...instances.value.map((instance) => instance.id)])

const chatInstance = computed(
	() => instances.value.find((instance) => instance.id === chatInstanceId.value) ?? null,
)

const compatibleInstances = computed(() => {
	if (!plan.value) return []
	return instances.value.filter(
		(instance) =>
			instance.game_version === plan.value?.gameVersion && instance.loader === plan.value?.loader,
	)
})

const targetInstance = computed(
	() => instances.value.find((instance) => instance.id === targetInstanceId.value) ?? null,
)

const selectedProjects = computed(
	() => plan.value?.projects.filter((project) => project.selected) ?? [],
)

const canInstall = computed(() => {
	if (!plan.value || installing.value || selectedProjects.value.length === 0) return false
	if (targetMode.value === 'new') return newInstanceName.value.trim().length > 0
	return !!targetInstance.value
})

const targetModeLabel = computed(() => {
	if (!plan.value) return ''
	return targetMode.value === 'new'
		? `Create a new ${LOADER_LABELS[plan.value.loader]} ${plan.value.gameVersion} instance`
		: 'Install into an existing instance'
})

function displayVersion(value: string): string {
	return value || 'Auto (AI chooses)'
}

function displayLoader(value: string): string {
	return value ? (LOADER_LABELS[value] ?? value) : 'Auto (AI chooses)'
}

function displayInstance(value: string): string {
	const instance = instances.value.find((entry) => entry.id === value)
	return instance
		? `${instance.name} — ${instance.game_version} ${LOADER_LABELS[instance.loader]}`
		: 'Select an instance'
}

function openAiSettings(): void {
	settingsActions.openIntegrations('ai')
}

function openCurseForgeSettings(): void {
	settingsActions.openIntegrations('curseforge')
}

function sanitizeName(value: string): string {
	return Array.from(value)
		.filter((char) => char.charCodeAt(0) > 0x1f)
		.join('')
		.trim()
		.slice(0, 60)
}

function validateIntent(intent: IntentResponse, fallbackVersion: string, fallbackLoader: string) {
	const gameVersion =
		typeof intent.gameVersion === 'string' && gameVersions.value.includes(intent.gameVersion)
			? intent.gameVersion
			: fallbackVersion
	const loader =
		typeof intent.loader === 'string' && SUPPORTED_LOADERS.includes(intent.loader as InstanceLoader)
			? (intent.loader as InstanceLoader)
			: (fallbackLoader as InstanceLoader)
	const keywords = Array.isArray(intent.keywords)
		? intent.keywords
				.filter((keyword): keyword is string => typeof keyword === 'string')
				.map((keyword) => keyword.trim())
				.filter((keyword) => keyword.length > 1 && keyword.length < 60)
				.slice(0, 6)
		: []
	return { gameVersion, loader, keywords, summary: intent.summary ?? '' }
}

async function loadInitialData(): Promise<void> {
	const [keyResult, cfKeyResult, instancesResult, versionsResult] = await Promise.allSettled([
		hasAiApiKey(),
		hasCurseForgeApiKey(),
		listInstances(),
		get_game_versions() as Promise<Array<{ version: string; version_type: string }>>,
	])

	hasAiKey.value = keyResult.status === 'fulfilled' ? keyResult.value : false
	hasCfKey.value = cfKeyResult.status === 'fulfilled' ? cfKeyResult.value : false
	instances.value = instancesResult.status === 'fulfilled' ? instancesResult.value : []
	if (versionsResult.status === 'fulfilled') {
		gameVersions.value = versionsResult.value
			.filter((version) => version.version_type === 'release')
			.map((version) => version.version)
	}
}

async function searchModrinth(
	keyword: string,
	gameVersion: string,
	loader: InstanceLoader,
): Promise<CatalogCandidate[]> {
	const facets: string[][] = [['project_type:mod'], [`versions:${gameVersion}`]]
	if (loader !== 'vanilla') facets.push([`categories:${loader}`])
	const results = await client.labrinth.projects_v2.search({
		query: keyword,
		facets,
		index: 'relevance',
		limit: 10,
	})
	return results.hits.map((hit) => ({
		key: `modrinth:${hit.project_id}`,
		source: 'modrinth',
		id: hit.project_id,
		name: hit.title,
		summary: hit.description,
		iconUrl: hit.icon_url || null,
		author: hit.author,
		downloads: hit.downloads,
		categories: hit.display_categories ?? hit.categories ?? [],
		distributable: true,
	}))
}

async function searchCurseForgeCandidates(
	keyword: string,
	gameVersion: string,
	loader: InstanceLoader,
): Promise<CatalogCandidate[]> {
	if (!hasCfKey.value) return []
	const response = await searchCurseForge({
		searchFilter: keyword,
		classId: 6,
		gameVersion,
		modLoaderType: CURSEFORGE_LOADER_TYPES[loader],
		pageSize: 10,
		sortField: 2,
		sortOrder: 'desc',
	})
	return response.data
		.filter((mod: CurseForgeMod) => mod.allowModDistribution !== false)
		.map((mod: CurseForgeMod) => ({
			key: `curseforge:${mod.id}`,
			source: 'curseforge' as const,
			id: String(mod.id),
			name: mod.name,
			summary: mod.summary,
			iconUrl: mod.logo?.thumbnailUrl ?? mod.logo?.url ?? null,
			author: mod.authors.map((author) => author.name).join(', '),
			downloads: mod.downloadCount,
			categories: mod.categories.map((category) => category.name),
			distributable: true,
		}))
}

async function collectCandidates(
	keywords: string[],
	gameVersion: string,
	loader: InstanceLoader,
): Promise<CatalogCandidate[]> {
	const candidates = new Map<string, CatalogCandidate>()
	for (const keyword of keywords) {
		const [modrinth, curseforge] = await Promise.allSettled([
			searchModrinth(keyword, gameVersion, loader),
			searchCurseForgeCandidates(keyword, gameVersion, loader),
		])
		if (modrinth.status === 'fulfilled') {
			for (const candidate of modrinth.value) {
				if (!candidates.has(candidate.key)) candidates.set(candidate.key, candidate)
			}
		}
		if (curseforge.status === 'fulfilled') {
			for (const candidate of curseforge.value) {
				if (!candidates.has(candidate.key)) candidates.set(candidate.key, candidate)
			}
		}
	}
	return [...candidates.values()].slice(0, MAX_CANDIDATES)
}

async function resolveProject(
	candidate: CatalogCandidate,
	gameVersion: string,
	loader: InstanceLoader,
): Promise<{
	versionId: string | null
	versionName: string | null
	fileId: number | null
	fileName: string | null
	reason?: string
}> {
	if (candidate.source === 'modrinth') {
		const versions = await client.labrinth.versions_v2.getProjectVersions(candidate.id, {
			game_versions: [gameVersion],
			loaders: [loader],
			limit: 1,
		})
		if (versions.length === 0) {
			return {
				versionId: null,
				versionName: null,
				fileId: null,
				fileName: null,
				reason: `No ${LOADER_LABELS[loader]} ${gameVersion} version is available`,
			}
		}
		const version = versions[0]
		return {
			versionId: version.id,
			versionName: version.version_number,
			fileId: null,
			fileName: version.files?.[0]?.filename ?? null,
		}
	}

	const response = await getCurseForgeFiles(Number(candidate.id), {
		gameVersion,
		modLoaderType: CURSEFORGE_LOADER_TYPES[loader],
		pageSize: 50,
	})
	const compatible = response.data
		.filter((file: CurseForgeFile) => {
			if (!file.isAvailable) return false
			const fileVersion = getCurseForgeMcVersion(file)
			const fileLoader = getCurseForgeLoader(file)
			if (fileVersion && fileVersion !== gameVersion) return false
			if (fileLoader && fileLoader !== loader) return false
			return true
		})
		.sort((a: CurseForgeFile, b: CurseForgeFile) => b.dateUploaded.localeCompare(a.dateUploaded))
	if (compatible.length === 0) {
		return {
			versionId: null,
			versionName: null,
			fileId: null,
			fileName: null,
			reason: `No compatible CurseForge file for ${LOADER_LABELS[loader]} ${gameVersion}`,
		}
	}
	const file = compatible[0]
	return {
		versionId: null,
		versionName: file.displayName,
		fileId: file.id,
		fileName: file.fileName,
	}
}

async function generatePlan(): Promise<void> {
	const request = prompt.value.trim()
	if (!request || generating.value) return
	if (!hasAiKey.value) {
		openAiSettings()
		return
	}

	generating.value = true
	builderError.value = null
	plan.value = null
	installedInstanceId.value = null
	installLog.value = []

	try {
		const fallbackVersion = requestedGameVersion.value || gameVersions.value[0]
		if (!fallbackVersion)
			throw new Error('No Minecraft versions are available. Check your connection.')
		const fallbackLoader = requestedLoader.value || 'fabric'

		builderStatus.value = 'Understanding your build request...'
		const intent = await requestAiJson<IntentResponse>(
			`You are a Minecraft modpack planner. Return JSON only, with no markdown.
Choose a game version from the allowed list and a mod loader from: fabric, forge, neoforge, quilt.
Generate 3-6 short English catalog search keywords that cover the requested theme (for example: optimization, technology, magic, adventure, storage).
Never invent project names or IDs in this step.
JSON shape: {"gameVersion":"1.20.1","loader":"fabric","keywords":["optimization","technology"],"summary":"short plan summary"}`,
			`Allowed game versions: ${gameVersions.value.slice(0, 30).join(', ')}
Fixed game version: ${requestedGameVersion.value || 'choose the best one'}
Fixed loader: ${requestedLoader.value || 'choose the best one'}
User request: ${request}`,
			1200,
		)
		const resolvedIntent = validateIntent(intent, fallbackVersion, fallbackLoader)
		if (requestedGameVersion.value) resolvedIntent.gameVersion = requestedGameVersion.value
		if (requestedLoader.value) resolvedIntent.loader = requestedLoader.value as InstanceLoader
		if (!SUPPORTED_LOADERS.includes(resolvedIntent.loader)) {
			throw new Error('A mod loader is required to build a modpack.')
		}
		if (resolvedIntent.keywords.length === 0) {
			resolvedIntent.keywords = [request.slice(0, 80)]
		}

		builderStatus.value = 'Searching the real Modrinth and CurseForge catalogs...'
		let candidates = await collectCandidates(
			resolvedIntent.keywords,
			resolvedIntent.gameVersion,
			resolvedIntent.loader,
		)
		if (candidates.length === 0) {
			candidates = await collectCandidates(
				[request.slice(0, 120)],
				resolvedIntent.gameVersion,
				resolvedIntent.loader,
			)
		}
		candidateCount.value = candidates.length
		if (candidates.length === 0) {
			throw new Error(
				`No compatible projects were found for ${LOADER_LABELS[resolvedIntent.loader]} ${resolvedIntent.gameVersion}. Try another version or loader.`,
			)
		}

		builderStatus.value = `Asking AI to select a focused build from ${candidates.length} catalog results...`
		const selection = await requestAiJson<SelectionResponse>(
			`You select real Minecraft mods from a fixed candidate list. Return JSON only, with no markdown.
Rules:
- Only choose candidates by their exact source and id. Never invent a project, id, URL or version.
- Build a coherent, non-redundant modpack of 6-20 mods.
- Prefer mods that work together and match the request.
- Write one short reason per choice.
JSON shape: {"name":"Build name","description":"one sentence","projects":[{"source":"modrinth","id":"exact-id","reason":"why"}],"notes":"optional caveats"}`,
			`Request: ${request}
Game version: ${resolvedIntent.gameVersion}
Loader: ${resolvedIntent.loader}
Candidate catalog:
${candidates
	.map(
		(candidate) =>
			`- source=${candidate.source} id=${candidate.id} name=${JSON.stringify(candidate.name)} downloads=${candidate.downloads} categories=${candidate.categories.slice(0, 4).join(',')} summary=${JSON.stringify(candidate.summary.slice(0, 160))}`,
	)
	.join('\n')}`,
			3000,
		)

		const candidateMap = new Map(candidates.map((candidate) => [candidate.key, candidate]))
		const chosen: Array<{ candidate: CatalogCandidate; reason: string }> = []
		const chosenKeys = new Set<string>()
		for (const entry of selection.projects ?? []) {
			if (typeof entry.source !== 'string' || typeof entry.id !== 'string') continue
			const key = `${entry.source}:${entry.id}`
			if (chosenKeys.has(key)) continue
			const candidate = candidateMap.get(key)
			if (!candidate) continue
			chosenKeys.add(key)
			chosen.push({
				candidate,
				reason: typeof entry.reason === 'string' ? entry.reason.slice(0, 240) : '',
			})
			if (chosen.length >= MAX_PLAN_PROJECTS) break
		}
		if (chosen.length === 0) {
			throw new Error(
				'The AI did not select any project that exists in the catalog. Try rephrasing the request.',
			)
		}

		builderStatus.value = 'Resolving compatible versions and files...'
		const resolved: BuildProject[] = []
		const excluded: ExcludedProject[] = []
		for (const entry of chosen) {
			try {
				const version = await resolveProject(
					entry.candidate,
					resolvedIntent.gameVersion,
					resolvedIntent.loader,
				)
				if (version.reason) {
					excluded.push({ name: entry.candidate.name, reason: version.reason })
					continue
				}
				resolved.push({
					...entry.candidate,
					reason: entry.reason,
					versionId: version.versionId,
					versionName: version.versionName,
					fileId: version.fileId,
					fileName: version.fileName,
					selected: true,
				})
			} catch (err) {
				excluded.push({
					name: entry.candidate.name,
					reason: err instanceof Error ? err.message : 'Could not resolve a compatible file',
				})
			}
		}
		if (resolved.length === 0) {
			throw new Error(
				'None of the selected projects have a compatible file for this version and loader.',
			)
		}

		const planName = sanitizeName(selection.name || `${request.slice(0, 40)} build`)
		plan.value = {
			name: planName || 'AI build',
			description: selection.description?.trim() || resolvedIntent.summary || '',
			notes: selection.notes?.trim() || '',
			gameVersion: resolvedIntent.gameVersion,
			loader: resolvedIntent.loader,
			projects: resolved,
			excluded,
		}
		newInstanceName.value = planName || 'AI build'
		targetMode.value = 'new'
		targetInstanceId.value = compatibleInstances.value[0]?.id ?? ''
		builderStatus.value = ''
	} catch (err) {
		builderError.value = aiErrorMessage(err)
		builderStatus.value = ''
	} finally {
		generating.value = false
	}
}

function appendInstallLog(line: string): void {
	installLog.value.push(line)
}

async function installPlan(): Promise<void> {
	if (!plan.value || !canInstall.value) return
	installing.value = true
	installLog.value = []
	installedInstanceId.value = null
	try {
		let instanceId: string | null = null
		if (targetMode.value === 'new') {
			appendInstallLog(
				`Creating ${LOADER_LABELS[plan.value.loader]} ${plan.value.gameVersion} instance...`,
			)
			const job = await install_create_instance({
				name: sanitizeName(newInstanceName.value) || plan.value.name,
				gameVersion: plan.value.gameVersion,
				loader: plan.value.loader,
				loaderVersion: null,
				iconPath: null,
			})
			instanceId = installJobInstanceId(job)
			const finished = await wait_for_install_job(appEvents, job.job_id)
			instanceId = installJobInstanceId(finished) ?? instanceId
			if (!instanceId)
				throw new Error('The instance was created, but its ID could not be resolved.')
			appendInstallLog('Instance created.')
		} else {
			const target = targetInstance.value
			if (!target) throw new Error('Select an existing instance.')
			if (target.game_version !== plan.value.gameVersion || target.loader !== plan.value.loader) {
				throw new Error(
					`The selected instance uses ${LOADER_LABELS[target.loader]} ${target.game_version}, not ${LOADER_LABELS[plan.value.loader]} ${plan.value.gameVersion}.`,
				)
			}
			instanceId = target.id
		}

		const cfDependencies = new Map<number, CurseForgeFile>()
		for (const project of selectedProjects.value) {
			appendInstallLog(`Installing ${project.name}...`)
			if (project.source === 'modrinth') {
				if (!project.versionId) throw new Error(`${project.name} has no resolved version.`)
				const contentPlan = await install_project_with_dependencies(instanceId, {
					project_id: project.id,
					version_id: project.versionId,
					content_type: 'mod',
				})
				const skipped = contentPlan.skipped.length
				appendInstallLog(
					skipped
						? `${project.name} queued (${skipped} dependencies skipped).`
						: `${project.name} queued with dependencies.`,
				)
			} else {
				if (!project.fileId) throw new Error(`${project.name} has no resolved file.`)
				const fileResponse = await getCurseForgeFiles(Number(project.id), {
					gameVersion: plan.value.gameVersion,
					modLoaderType: CURSEFORGE_LOADER_TYPES[plan.value.loader],
					pageSize: 50,
				})
				const file = fileResponse.data.find(
					(candidate: CurseForgeFile) => candidate.id === project.fileId,
				)
				if (!file) throw new Error(`${project.name} file is no longer available.`)
				const dependencies = await resolveCurseForgeInstallPlan(
					Number(project.id),
					file,
					plan.value.gameVersion,
					CURSEFORGE_LOADER_TYPES[plan.value.loader],
				)
				for (const dependency of dependencies) {
					if (cfDependencies.has(dependency.modId)) continue
					cfDependencies.set(dependency.modId, dependency.file)
				}
				await installCurseForgeFile(instanceId, Number(project.id), file.id, 'mod')
				appendInstallLog(`${project.name} installed.`)
			}
		}

		for (const [modId, file] of cfDependencies) {
			appendInstallLog(`Installing CurseForge dependency ${file.displayName || file.fileName}...`)
			await installCurseForgeFile(instanceId, modId, file.id, 'mod')
		}

		installedInstanceId.value = instanceId
		addNotification({
			type: 'success',
			title: 'Build installed',
			text: `${selectedProjects.value.length} projects were added to the instance.`,
		})
	} catch (err) {
		handleError(err)
	} finally {
		installing.value = false
	}
}

function openInstalledInstance(): void {
	if (installedInstanceId.value) {
		void router.push(`/instance/${encodeURIComponent(installedInstanceId.value)}`)
	}
}

function toggleProject(project: BuildProject): void {
	project.selected = !project.selected
}

async function buildChatContext(): Promise<string> {
	const instance = chatInstance.value
	const lines: string[] = []
	if (instances.value.length) {
		lines.push(
			`User instances: ${instances.value
				.slice(0, 20)
				.map((entry) => `${entry.name} (${LOADER_LABELS[entry.loader]} ${entry.game_version})`)
				.join('; ')}`,
		)
	}
	if (instance) {
		lines.push(
			`Selected instance: ${instance.name}, ${LOADER_LABELS[instance.loader]} ${instance.game_version}.`,
		)
		try {
			const projects = await get_projects(instance.id)
			const projectIds = [
				...new Set(
					Object.values(projects)
						.map((project) => project.metadata?.project_id)
						.filter((id): id is string => !!id),
				),
			].slice(0, 100)
			if (projectIds.length) {
				const projectData = await get_project_many(projectIds, 'stale_while_revalidate')
				const names = (Array.isArray(projectData) ? projectData : [])
					.map((project: { title?: string }) => project.title)
					.filter((name): name is string => !!name)
					.slice(0, 150)
				lines.push(
					names.length
						? `Installed content: ${names.join(', ')}`
						: `Installed project IDs: ${projectIds.join(', ')}`,
				)
			}
		} catch {
			// Installed content is optional context.
		}
	}
	return lines.join('\n')
}

async function buildCatalogContext(query: string): Promise<string> {
	const instance = chatInstance.value
	const facets: string[][] = [['project_type:mod']]
	if (instance) {
		facets.push([`versions:${instance.game_version}`])
		if (instance.loader !== 'vanilla') facets.push([`categories:${instance.loader}`])
	}
	const lines: string[] = []
	try {
		const results = await client.labrinth.projects_v2.search({
			query: query.slice(0, 150),
			facets,
			limit: 8,
		})
		for (const hit of results.hits) {
			lines.push(
				`- modrinth id=${hit.project_id} name=${JSON.stringify(hit.title)} — ${hit.description.slice(0, 180)}`,
			)
		}
	} catch {
		lines.push('Modrinth catalog search is unavailable right now.')
	}

	if (hasCfKey.value) {
		try {
			const response = await searchCurseForge({
				searchFilter: query.slice(0, 150),
				classId: 6,
				gameVersion: instance?.game_version,
				modLoaderType:
					instance && instance.loader !== 'vanilla'
						? CURSEFORGE_LOADER_TYPES[instance.loader]
						: undefined,
				pageSize: 6,
				sortField: 2,
				sortOrder: 'desc',
			})
			for (const mod of response.data) {
				lines.push(
					`- curseforge id=${mod.id} name=${JSON.stringify(mod.name)} — ${mod.summary.slice(0, 180)}`,
				)
			}
		} catch {
			lines.push('CurseForge catalog search is unavailable right now.')
		}
	}

	return lines.length ? lines.join('\n') : 'No catalog results were found for this query.'
}

function chatSystemPrompt(catalog: string, context: string): string {
	return `You are the Modrinth App assistant. You help users understand their instances, choose mods, and diagnose crashes.

Rules:
- Only recommend projects that appear in CATALOG CONTEXT. Copy their exact source and id if you mention one. Never invent project names, IDs, versions, URLs or download links.
- If the catalog has no relevant project, say so instead of guessing.
- You cannot install or change files yourself. Describe the steps the user should take in the app.
- Be concise and practical. Use short sections and bullet points when helpful.
- For crashes, identify the likely cause from the log excerpt, cite the important line, and suggest safe next steps.
- Do not claim to have inspected files you were not given.

INSTANCE CONTEXT:
${context || 'No instance selected.'}

CATALOG CONTEXT (real search results for the latest user message):
${catalog}`
}

async function sendChat(explicitContent?: string): Promise<void> {
	const content = (explicitContent ?? chatInput.value).trim()
	if (!content || chatLoading.value) return
	if (!hasAiKey.value) {
		openAiSettings()
		return
	}
	chatInput.value = ''
	chatError.value = null
	const log = attachedLog.value
	attachedLog.value = null
	chatMessages.value.push({ role: 'user', content })
	chatLoading.value = true
	await nextTick()
	try {
		const [context, catalog] = await Promise.all([buildChatContext(), buildCatalogContext(content)])
		const history = chatMessages.value.slice(-16)
		const system = log
			? `${chatSystemPrompt(catalog, context)}\n\nATTACHED LOG (${log.name}, truncated to ${MAX_LOG_CHARS} characters):\n${log.content}`
			: chatSystemPrompt(catalog, context)
		const response = await aiChat({
			...loadAiSettings(),
			messages: history,
			system,
			temperature: 0.3,
			maxTokens: 4096,
		})
		chatMessages.value.push({ role: 'assistant', content: response.content })
	} catch (err) {
		chatError.value = aiErrorMessage(err)
	} finally {
		chatLoading.value = false
	}
}

async function analyzeLatestLog(): Promise<void> {
	const instance = chatInstance.value
	if (!instance || logLoading.value) return
	logLoading.value = true
	chatError.value = null
	try {
		const latest = await get_latest_log_cursor(instance.id, 0)
		const output = typeof latest?.output === 'string' ? latest.output : ''
		if (!output.trim()) {
			chatError.value = `No latest.log output was found for ${instance.name}. Start the instance once and try again.`
			return
		}
		attachedLog.value = {
			name: `${instance.name} latest.log`,
			content: output.slice(-MAX_LOG_CHARS),
		}
		await sendChat(
			'Analyze the attached Minecraft log. Identify the root cause of any crash or error, quote the key lines, and suggest concrete fixes. Only recommend mods from the catalog context if relevant.',
		)
	} catch (err) {
		chatError.value = aiErrorMessage(err)
	} finally {
		logLoading.value = false
	}
}

function clearChat(): void {
	chatMessages.value = []
	chatError.value = null
	attachedLog.value = null
}

onMounted(loadInitialData)
</script>

<template>
	<div class="flex h-full flex-col gap-4 overflow-auto p-6">
		<div class="flex flex-wrap items-start justify-between gap-4">
			<div class="flex items-center gap-3">
				<div class="flex size-12 items-center justify-center rounded-xl bg-bg-raised">
					<SparklesIcon class="size-7 text-brand" />
				</div>
				<div>
					<h1 class="m-0 text-2xl font-semibold text-contrast">AI assistant</h1>
					<p class="m-0 text-secondary">
						Plan a real modpack from catalog data, or ask about your instances and logs.
					</p>
				</div>
			</div>
			<Button @click="openAiSettings">AI settings</Button>
		</div>

		<div class="flex gap-2">
			<button
				class="flex cursor-pointer items-center gap-2 rounded-lg border border-solid px-4 py-2 text-sm font-semibold transition-colors"
				:class="
					activeTab === 'builder'
						? 'border-brand bg-brand-highlight text-brand'
						: 'border-divider bg-bg-raised text-secondary hover:text-contrast'
				"
				@click="activeTab = 'builder'"
			>
				<HammerIcon class="size-4" />
				Build assistant
			</button>
			<button
				class="flex cursor-pointer items-center gap-2 rounded-lg border border-solid px-4 py-2 text-sm font-semibold transition-colors"
				:class="
					activeTab === 'chat'
						? 'border-brand bg-brand-highlight text-brand'
						: 'border-divider bg-bg-raised text-secondary hover:text-contrast'
				"
				@click="activeTab = 'chat'"
			>
				<MessageIcon class="size-4" />
				Chat
			</button>
		</div>

		<div
			v-if="hasAiKey === false"
			class="flex max-w-2xl flex-col gap-3 rounded-xl border border-solid border-divider bg-bg-raised p-5"
		>
			<h2 class="m-0 text-lg font-semibold text-contrast">Connect an AI provider</h2>
			<p class="m-0 text-secondary">
				The assistant needs an OpenAI-compatible or Anthropic endpoint. Add the API key and model in
				settings. Catalog searches always use real Modrinth and CurseForge data.
			</p>
			<div class="flex flex-wrap gap-2">
				<Button type="colored" color="brand" @click="openAiSettings">Configure AI</Button>
				<Button v-if="!hasCfKey" type="quiet" @click="openCurseForgeSettings">
					<CurseForgeIcon class="size-4" />
					Connect CurseForge
				</Button>
			</div>
		</div>

		<template v-else-if="hasAiKey">
			<div v-if="activeTab === 'builder'" class="flex flex-col gap-4 pb-8">
				<div
					class="flex flex-col gap-3 rounded-xl border border-solid border-divider bg-bg-raised p-5"
				>
					<label class="flex flex-col gap-1.5">
						<span class="text-sm font-semibold text-contrast">What do you want to build?</span>
						<Textarea
							v-model="prompt"
							rows="4"
							:maxlength="2000"
							placeholder="For example: a Fabric 1.21.1 tech pack with Create, good performance, storage and quality-of-life mods, but no magic."
						/>
					</label>
					<div class="flex flex-wrap items-center gap-3">
						<div class="flex items-center gap-2">
							<span class="text-sm text-secondary">Minecraft</span>
							<DropdownSelect
								:model-value="requestedGameVersion"
								:options="versionOptions"
								name="ai-build-version"
								:display-name="displayVersion"
								@update:model-value="(value) => (requestedGameVersion = String(value ?? ''))"
							/>
						</div>
						<div class="flex items-center gap-2">
							<span class="text-sm text-secondary">Loader</span>
							<DropdownSelect
								:model-value="requestedLoader"
								:options="loaderOptions"
								name="ai-build-loader"
								:display-name="displayLoader"
								@update:model-value="(value) => (requestedLoader = String(value ?? ''))"
							/>
						</div>
						<Button
							class="ml-auto"
							type="colored"
							color="brand"
							:disabled="generating || !prompt.trim()"
							:loading="generating"
							@click="generatePlan"
						>
							<SparklesIcon v-if="!generating" class="size-4" />
							Generate build
						</Button>
					</div>
					<p class="m-0 text-xs text-secondary">
						The AI chooses only from real Modrinth and CurseForge search results. Files are resolved
						for the selected loader and game version before you confirm.
					</p>
				</div>

				<div
					v-if="generating"
					class="flex items-center gap-2 rounded-xl border border-solid border-divider bg-bg-raised p-4 text-secondary"
				>
					<SpinnerIcon class="size-4 animate-spin" />
					{{ builderStatus }}
				</div>

				<div
					v-if="builderError"
					class="flex items-start gap-2 rounded-xl border border-solid border-red bg-bg-raised p-4"
				>
					<XIcon class="mt-0.5 size-5 shrink-0 text-red" />
					<div>
						<p class="m-0 font-semibold text-red">Could not build the plan</p>
						<p class="m-0 mt-1 whitespace-pre-wrap text-secondary">{{ builderError }}</p>
					</div>
				</div>

				<template v-if="plan">
					<div class="rounded-xl border border-solid border-divider bg-bg-raised p-5">
						<div class="flex flex-wrap items-start justify-between gap-3">
							<div>
								<h2 class="m-0 text-xl font-semibold text-contrast">{{ plan.name }}</h2>
								<p class="m-0 mt-1 text-secondary">{{ plan.description }}</p>
								<p class="m-0 mt-2 text-sm text-secondary">
									{{ LOADER_LABELS[plan.loader] }} {{ plan.gameVersion }} ·
									{{ selectedProjects.length }} of {{ plan.projects.length }} selected ·
									{{ candidateCount }} catalog candidates considered
								</p>
							</div>
							<span class="rounded-full bg-surface-3 px-3 py-1 text-xs text-secondary">
								Real catalog data
							</span>
						</div>
						<p
							v-if="plan.notes"
							class="m-0 mt-3 rounded-lg bg-surface-2 p-3 text-sm text-secondary"
						>
							{{ plan.notes }}
						</p>
					</div>

					<div class="grid grid-cols-1 gap-2 xl:grid-cols-2">
						<button
							v-for="project in plan.projects"
							:key="project.key"
							class="flex cursor-pointer items-start gap-3 rounded-xl border border-solid p-4 text-left transition-colors"
							:class="
								project.selected
									? 'border-brand bg-brand-highlight'
									: 'border-divider bg-bg-raised opacity-70'
							"
							@click="toggleProject(project)"
						>
							<span
								class="mt-0.5 flex size-5 shrink-0 items-center justify-center rounded border border-solid"
								:class="
									project.selected
										? 'border-brand bg-brand text-[var(--color-accent-contrast)]'
										: 'border-divider bg-surface-2'
								"
							>
								<CheckIcon v-if="project.selected" class="size-3.5" />
							</span>
							<img
								v-if="project.iconUrl"
								:src="project.iconUrl"
								:alt="project.name"
								class="size-12 shrink-0 rounded-lg object-cover"
								loading="lazy"
							/>
							<div class="min-w-0 flex-1">
								<div class="flex flex-wrap items-center gap-2">
									<span class="truncate font-semibold text-contrast">{{ project.name }}</span>
									<span
										class="rounded-full px-2 py-0.5 text-[10px] font-semibold uppercase"
										:class="
											project.source === 'curseforge'
												? 'bg-highlight-orange text-orange'
												: 'bg-highlight-green text-green'
										"
									>
										{{ project.source === 'curseforge' ? 'CurseForge' : 'Modrinth' }}
									</span>
								</div>
								<p class="m-0 mt-1 text-sm text-secondary">{{ project.reason }}</p>
								<p class="m-0 mt-1 text-xs text-secondary">
									{{ project.versionName || project.fileName || 'Compatible version' }}
									· {{ formatNumber(project.downloads) }} downloads
								</p>
							</div>
						</button>
					</div>

					<div
						v-if="plan.excluded.length"
						class="rounded-xl border border-solid border-divider bg-bg-raised p-4"
					>
						<h3 class="m-0 text-sm font-semibold text-contrast">Not installable</h3>
						<ul class="m-0 mt-2 list-disc pl-5 text-sm text-secondary">
							<li v-for="item in plan.excluded" :key="item.name">
								{{ item.name }} — {{ item.reason }}
							</li>
						</ul>
					</div>

					<div class="rounded-xl border border-solid border-divider bg-bg-raised p-5">
						<h3 class="m-0 text-lg font-semibold text-contrast">Install the build</h3>
						<p class="m-0 mt-1 text-sm text-secondary">{{ targetModeLabel }}</p>
						<div class="mt-3 flex flex-wrap gap-4">
							<label class="flex cursor-pointer items-center gap-2 text-sm text-secondary">
								<input v-model="targetMode" type="radio" value="new" />
								New instance
							</label>
							<label class="flex cursor-pointer items-center gap-2 text-sm text-secondary">
								<input
									v-model="targetMode"
									type="radio"
									value="existing"
									:disabled="compatibleInstances.length === 0"
								/>
								Existing instance
							</label>
						</div>
						<div v-if="targetMode === 'new'" class="mt-3 max-w-md">
							<Input v-model="newInstanceName" placeholder="Instance name" />
						</div>
						<div v-else class="mt-3 max-w-md">
							<DropdownSelect
								:model-value="targetInstanceId"
								:options="['', ...compatibleInstances.map((instance) => instance.id)]"
								:display-name="displayInstance"
								name="ai-build-target-instance"
								@update:model-value="(value) => (targetInstanceId = String(value ?? ''))"
							/>
							<p v-if="compatibleInstances.length === 0" class="m-0 mt-2 text-sm text-orange">
								No existing instance matches {{ LOADER_LABELS[plan.loader] }}
								{{ plan.gameVersion }}. Create a new one or change the plan.
							</p>
						</div>
						<div class="mt-4 flex flex-wrap items-center gap-2">
							<Button
								type="colored"
								color="brand"
								:disabled="!canInstall"
								:loading="installing"
								@click="installPlan"
							>
								<HammerIcon v-if="!installing" class="size-4" />
								Install selected build
							</Button>
							<Button
								v-if="installedInstanceId"
								type="outlined"
								color="brand"
								@click="openInstalledInstance"
							>
								Open instance
							</Button>
						</div>
						<div
							v-if="installLog.length"
							class="mt-3 max-h-48 overflow-auto rounded-lg bg-surface-2 p-3"
						>
							<p
								v-for="(line, index) in installLog"
								:key="index"
								class="m-0 font-mono text-xs text-secondary"
							>
								{{ line }}
							</p>
						</div>
					</div>
				</template>
			</div>

			<div v-else class="grid min-h-[420px] grid-cols-1 gap-4 xl:grid-cols-[1fr_300px]">
				<div
					class="flex min-h-0 flex-col rounded-xl border border-solid border-divider bg-bg-raised"
				>
					<div
						class="flex items-center justify-between border-0 border-b border-solid border-divider p-4"
					>
						<h2 class="m-0 text-lg font-semibold text-contrast">Chat</h2>
						<Button type="quiet" size="sm" :disabled="chatMessages.length === 0" @click="clearChat">
							<TrashIcon class="size-4" />
							Clear
						</Button>
					</div>
					<div class="flex-1 overflow-auto p-4">
						<div
							v-if="chatMessages.length === 0"
							class="flex h-full flex-col items-center justify-center text-center"
						>
							<MessageIcon class="size-10 text-secondary" />
							<p class="m-0 mt-3 font-semibold text-contrast">Ask about your instances</p>
							<p class="m-0 mt-1 max-w-md text-sm text-secondary">
								For example: "Why did my Fabric 1.21.1 instance crash?" or "What should I add for
								better performance?" Select an instance to include its installed content as context.
							</p>
						</div>
						<div v-else class="flex flex-col gap-4">
							<div
								v-for="(message, index) in chatMessages"
								:key="index"
								class="flex"
								:class="message.role === 'user' ? 'justify-end' : 'justify-start'"
							>
								<div
									class="max-w-[85%] rounded-xl px-4 py-3 text-sm"
									:class="
										message.role === 'user'
											? 'bg-brand text-[var(--color-accent-contrast)]'
											: 'bg-surface-2 text-secondary'
									"
								>
									<BasicMarkdownText
										v-if="message.role === 'assistant'"
										:text="message.content"
										class="whitespace-pre-wrap"
									/>
									<span v-else class="whitespace-pre-wrap">{{ message.content }}</span>
								</div>
							</div>
							<div v-if="chatLoading" class="flex items-center gap-2 text-sm text-secondary">
								<SpinnerIcon class="size-4 animate-spin" />
								Searching the catalog and asking the AI...
							</div>
						</div>
					</div>
					<div v-if="chatError" class="border-0 border-t border-solid border-divider p-3">
						<p class="m-0 whitespace-pre-wrap text-sm text-red">{{ chatError }}</p>
					</div>
					<div
						v-if="attachedLog"
						class="flex items-center gap-2 border-0 border-t border-solid border-divider p-3 text-sm text-secondary"
					>
						<FileTextIcon class="size-4" />
						Log attached: {{ attachedLog.name }}
						<button
							class="ml-auto cursor-pointer border-0 bg-transparent p-0 text-secondary"
							@click="attachedLog = null"
						>
							<XIcon class="size-4" />
						</button>
					</div>
					<form
						class="flex items-end gap-2 border-0 border-t border-solid border-divider p-3"
						@submit.prevent="sendChat()"
					>
						<Textarea
							v-model="chatInput"
							rows="2"
							:maxlength="4000"
							placeholder="Ask about mods, crashes or your instances..."
							class="flex-1"
						/>
						<Button
							type="colored"
							color="brand"
							native-type="submit"
							:disabled="chatLoading || !chatInput.trim()"
						>
							<SendIcon class="size-4" />
						</Button>
					</form>
				</div>

				<div class="flex flex-col gap-3">
					<div class="rounded-xl border border-solid border-divider bg-bg-raised p-4">
						<h3 class="m-0 text-sm font-semibold text-contrast">Context</h3>
						<p class="m-0 mt-1 text-xs text-secondary">
							The assistant sees the selected instance and real catalog search results.
						</p>
						<div class="mt-3">
							<DropdownSelect
								:model-value="chatInstanceId"
								:options="instanceOptions"
								:display-name="displayInstance"
								name="ai-chat-instance"
								@update:model-value="(value) => (chatInstanceId = String(value ?? ''))"
							/>
						</div>
						<Button
							class="mt-3 w-full"
							:disabled="!chatInstance || logLoading || chatLoading"
							:loading="logLoading"
							@click="analyzeLatestLog"
						>
							<FileTextIcon v-if="!logLoading" class="size-4" />
							Analyze latest.log
						</Button>
						<p class="m-0 mt-2 text-xs text-secondary">
							Only the last {{ MAX_LOG_CHARS.toLocaleString() }} characters are sent to your AI
							provider.
						</p>
					</div>
					<div
						v-if="!hasCfKey"
						class="rounded-xl border border-solid border-divider bg-bg-raised p-4"
					>
						<div class="flex items-center gap-2">
							<CurseForgeIcon class="size-5 text-orange" />
							<h3 class="m-0 text-sm font-semibold text-contrast">CurseForge</h3>
						</div>
						<p class="m-0 mt-1 text-xs text-secondary">
							Connect an API key to include CurseForge projects in catalog searches.
						</p>
						<Button class="mt-2 w-full" size="sm" @click="openCurseForgeSettings">
							Connect CurseForge
						</Button>
					</div>
				</div>
			</div>
		</template>

		<div v-else class="flex items-center gap-2 text-secondary">
			<SpinnerIcon class="size-4 animate-spin" />
			Checking AI configuration...
		</div>
	</div>
</template>
