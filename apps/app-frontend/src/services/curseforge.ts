import type { Labrinth } from '@modrinth/api-client'
import { invoke } from '@tauri-apps/api/core'

import { get_content_items } from '@/helpers/instance'

export const CURSEFORGE_CLASS_IDS = {
	mod: 6,
	modpack: 4471,
	resourcepack: 12,
	shader: 6552,
	datapack: 6945,
} as const

export type CurseForgeProjectType = keyof typeof CURSEFORGE_CLASS_IDS

export const CURSEFORGE_LOADER_TYPES: Record<string, number> = {
	forge: 1,
	fabric: 4,
	quilt: 5,
	neoforge: 6,
}

export const CURSEFORGE_SORT_FIELDS = {
	featured: 1,
	popularity: 2,
	lastUpdated: 3,
	name: 4,
	author: 5,
	totalDownloads: 6,
	gameVersion: 8,
} as const

export const CURSEFORGE_RELEASE_TYPES: Record<number, string> = {
	1: 'release',
	2: 'beta',
	3: 'alpha',
}

export const CURSEFORGE_RELATION_TYPES = {
	embeddedLibrary: 1,
	optionalDependency: 2,
	requiredDependency: 3,
	tool: 4,
	incompatible: 5,
	include: 6,
} as const

export interface CurseForgeAuthor {
	id: number
	name: string
	url: string
	avatarUrl?: string | null
}

export interface CurseForgeCategory {
	id: number
	gameId: number
	name: string
	slug: string
	url: string
	classId?: number
	parentCategoryId?: number
}

export interface CurseForgeLinks {
	websiteUrl?: string | null
	wikiUrl?: string | null
	issuesUrl?: string | null
	sourceUrl?: string | null
}

export interface CurseForgeFileIndex {
	gameVersion: string
	fileId: number
	filename: string
	releaseType: number
	gameVersionTypeId?: number | null
	modLoader?: number | null
}

export interface CurseForgeMod {
	id: number
	gameId: number
	name: string
	slug: string
	links: CurseForgeLinks
	summary: string
	status: number
	downloadCount: number
	isFeatured: boolean
	primaryCategory?: CurseForgeCategory | null
	categories: CurseForgeCategory[]
	classId?: number
	authors: CurseForgeAuthor[]
	logo?: { thumbnailUrl?: string; url?: string } | null
	screenshots?: Array<{
		id: number
		title: string
		description: string
		thumbnailUrl: string
		url: string
	}> | null
	latestFilesIndexes?: CurseForgeFileIndex[] | null
	dateModified: string
	dateCreated: string
	dateReleased: string
	allowModDistribution?: boolean | null
	gamePopularityRank?: number
	externalUrl?: string | null
}

export interface CurseForgeDependency {
	modId: number
	relationType: number
}

export interface CurseForgeFile {
	id: number
	gameId: number
	modId: number
	isAvailable: boolean
	displayName: string
	fileName: string
	releaseType: number
	fileStatus: number
	hashes: { sha1?: string; sha512?: string; md5?: string }
	fileDate: string
	fileLength: number
	downloadCount: number
	downloadUrl?: string | null
	gameVersions: string[]
	dependencies: CurseForgeDependency[]
	alternateFileId?: number
	isServerPack?: boolean
	fileFingerprint?: number
}

export interface CurseForgePagination {
	index: number
	pageSize: number
	resultCount: number
	totalCount: number
}

export interface CurseForgeSearchResponse {
	data: CurseForgeMod[]
	pagination: CurseForgePagination
}

export interface CurseForgeFilesResponse {
	data: CurseForgeFile[]
	pagination?: CurseForgePagination
}

export interface CurseForgePreparedPack {
	mrpackPath: string
	name: string
	version: string
	gameVersion: string
	loader: string
	loaderVersion?: string | null
	fileCount: number
	skippedFiles: Array<{
		name: string
		url?: string | null
		projectId: number
		fileId: number
	}>
}

export interface CurseForgeSearchParams {
	searchFilter?: string
	classId?: number
	gameVersion?: string
	modLoaderType?: number
	categoryId?: number
	index?: number
	pageSize?: number
	sortField?: number
	sortOrder?: 'asc' | 'desc'
}

function integration<T>(command: string, args?: Record<string, unknown>): Promise<T> {
	return invoke<T>(`plugin:integrations|${command}`, args)
}

export function searchCurseForge(
	params: CurseForgeSearchParams,
): Promise<CurseForgeSearchResponse> {
	return integration('curseforge_search', { request: params })
}

export function getCurseForgeProject(modId: number): Promise<{ data: CurseForgeMod }> {
	return integration('curseforge_get_mod', { modId })
}

export function getCurseForgeProjects(modIds: number[]): Promise<CurseForgeMod[]> {
	return integration('curseforge_get_mods', { modIds })
}

/** The changelog of a file as HTML. */
export function getCurseForgeChangelog(modId: number, fileId: number): Promise<string> {
	return integration('curseforge_get_changelog', { modId, fileId })
}

export function getCurseForgeCategories(classId?: number): Promise<{ data: CurseForgeCategory[] }> {
	return integration('curseforge_get_categories', { classId: classId ?? null })
}

export function getCurseForgeFiles(
	modId: number,
	options: {
		gameVersion?: string | null
		modLoaderType?: number | null
		index?: number
		pageSize?: number
	} = {},
): Promise<CurseForgeFilesResponse> {
	return integration('curseforge_get_files', {
		modId,
		gameVersion: options.gameVersion ?? null,
		modLoaderType: options.modLoaderType ?? null,
		index: options.index ?? null,
		pageSize: options.pageSize ?? null,
	})
}

export function getCurseForgeFile(modId: number, fileId: number): Promise<CurseForgeFile> {
	return integration('curseforge_get_file', { modId, fileId })
}

export function installCurseForgeFile(
	instanceId: string,
	modId: number,
	fileId: number,
	projectType: CurseForgeProjectType,
): Promise<string> {
	return integration('curseforge_install_file', {
		instanceId,
		modId,
		fileId,
		projectType,
	})
}

const MAX_PARALLEL_INSTALLS = 4

/** Installs several CurseForge files at once. Fails if any of them could not be installed. */
export async function installCurseForgeFiles(
	instanceId: string,
	files: Array<{ modId: number; fileId: number; projectType: CurseForgeProjectType }>,
): Promise<void> {
	const queue = [...files]
	const errors: unknown[] = []
	async function worker(): Promise<void> {
		for (let file = queue.shift(); file; file = queue.shift()) {
			try {
				await installCurseForgeFile(instanceId, file.modId, file.fileId, file.projectType)
			} catch (error) {
				errors.push(error)
			}
		}
	}
	await Promise.all(Array.from({ length: MAX_PARALLEL_INSTALLS }, worker))
	if (errors.length > 0) throw errors[0]
}

export function prepareCurseForgeModpack(
	modId: number,
	fileId: number,
): Promise<CurseForgePreparedPack> {
	return integration('curseforge_prepare_modpack', { modId, fileId })
}

export function getCurseForgeMcVersion(file: CurseForgeFile): string | null {
	for (let index = file.gameVersions.length - 1; index >= 0; index--) {
		if (/^\d+\.\d+(?:\.\d+)?$/.test(file.gameVersions[index])) {
			return file.gameVersions[index]
		}
	}
	return null
}

export function getCurseForgeLoader(file: CurseForgeFile): string | null {
	const loaders = file.gameVersions.map((value) => value.toLowerCase())
	if (loaders.includes('neoforge')) return 'neoforge'
	if (loaders.includes('fabric')) return 'fabric'
	if (loaders.includes('quilt')) return 'quilt'
	if (loaders.includes('forge')) return 'forge'
	return null
}

export function getCurseForgeLoaderType(loader: string): number | undefined {
	return CURSEFORGE_LOADER_TYPES[loader]
}

/** Loaders whose CurseForge files an instance can run. Quilt runs Fabric mods too. */
export function getCompatibleCurseForgeLoaders(loader: string): string[] {
	switch (loader) {
		case 'quilt':
			return ['quilt', 'fabric']
		case 'forge':
		case 'neoforge':
		case 'fabric':
			return [loader]
		default:
			return []
	}
}

/** Whether a CurseForge file runs on the given game version and loader. */
export function isCurseForgeFileCompatible(
	file: CurseForgeFile,
	gameVersion: string,
	loader: string,
	projectType: CurseForgeProjectType,
): boolean {
	if (!file.isAvailable || file.isServerPack) return false
	const versions = file.gameVersions.map((value) => value.toLowerCase())
	if (!versions.includes(gameVersion.toLowerCase())) return false
	if (projectType !== 'mod') return true
	const fileLoaders = Object.keys(CURSEFORGE_LOADER_TYPES).filter((name) => versions.includes(name))
	if (fileLoaders.length === 0) return true
	const compatible = getCompatibleCurseForgeLoaders(loader)
	return fileLoaders.some((name) => compatible.includes(name))
}

/**
 * Finds the best file of a CurseForge project for an instance: the newest
 * release if there is one, otherwise the newest beta or alpha.
 */
export async function findCompatibleCurseForgeFile(
	modId: number,
	projectType: CurseForgeProjectType,
	gameVersion: string,
	loader: string,
): Promise<CurseForgeFile | null> {
	const loaderType =
		projectType === 'mod' && loader !== 'quilt' ? getCurseForgeLoaderType(loader) : undefined
	const response = await getCurseForgeFiles(modId, {
		gameVersion,
		modLoaderType: loaderType,
		pageSize: 50,
	})
	const candidates = (response.data ?? []).filter((file) =>
		isCurseForgeFileCompatible(file, gameVersion, loader, projectType),
	)
	candidates.sort((a, b) => a.releaseType - b.releaseType || b.id - a.id)
	return candidates[0] ?? null
}

export async function resolveCurseForgeInstallPlan(
	modId: number,
	file: CurseForgeFile,
	gameVersion: string,
	loader: string,
	installedProjectIds: ReadonlySet<number> = new Set(),
	visited = new Set<number>(),
): Promise<Array<{ modId: number; file: CurseForgeFile; name: string }>> {
	if (visited.has(modId)) return []
	visited.add(modId)

	const plan: Array<{ modId: number; file: CurseForgeFile; name: string }> = [
		{ modId, file, name: file.displayName || file.fileName },
	]

	const required = file.dependencies.filter(
		(dependency) =>
			dependency.relationType === CURSEFORGE_RELATION_TYPES.requiredDependency &&
			!visited.has(dependency.modId) &&
			!installedProjectIds.has(dependency.modId),
	)
	const nestedPlans = await Promise.all(
		required.map(async (dependency) => {
			try {
				const [{ data: project }, compatible] = await Promise.all([
					getCurseForgeProject(dependency.modId),
					findCompatibleCurseForgeFile(dependency.modId, 'mod', gameVersion, loader),
				])
				if (!compatible) return []
				const nested = await resolveCurseForgeInstallPlan(
					dependency.modId,
					compatible,
					gameVersion,
					loader,
					installedProjectIds,
					visited,
				)
				return nested.map((entry) => ({
					...entry,
					name: entry.modId === dependency.modId ? project.name || entry.name : entry.name,
				}))
			} catch {
				// A dependency that cannot be resolved is reported by the caller.
				return []
			}
		}),
	)
	for (const entry of nestedPlans.flat()) {
		if (!plan.some((existing) => existing.modId === entry.modId)) plan.push(entry)
	}

	return plan
}

export interface CurseForgeInstallTarget {
	id: string
	game_version: string
	loader: string
}

/**
 * Installs a CurseForge project into an instance in one step: picks the file
 * that fits the instance and installs its required dependencies that are not
 * installed yet.
 */
export async function installCurseForgeProject(
	modId: number,
	projectType: CurseForgeProjectType,
	instance: CurseForgeInstallTarget,
	installedProjectIds: ReadonlySet<number> = new Set(),
): Promise<CurseForgeFile> {
	const file = await findCompatibleCurseForgeFile(
		modId,
		projectType,
		instance.game_version,
		instance.loader,
	)
	if (!file) {
		throw new Error(
			`No file of this project supports Minecraft ${instance.game_version}${
				projectType === 'mod' ? ` with ${instance.loader}` : ''
			}.`,
		)
	}
	const plan =
		projectType === 'mod'
			? await resolveCurseForgeInstallPlan(
					modId,
					file,
					instance.game_version,
					instance.loader,
					installedProjectIds,
				)
			: [{ modId, file, name: file.displayName }]
	await installCurseForgeFiles(
		instance.id,
		plan.map((entry, index) => ({
			modId: entry.modId,
			fileId: entry.file.id,
			projectType: index === 0 ? projectType : 'mod',
		})),
	)
	return file
}

/** CurseForge projects already installed in an instance, by CurseForge project id. */
export async function getInstalledCurseForgeProjectIds(instanceId: string): Promise<Set<number>> {
	try {
		const items = await get_content_items(instanceId)
		return new Set(items.flatMap((item) => (item.curseforge ? [item.curseforge.project_id] : [])))
	} catch {
		return new Set()
	}
}

export interface CurseForgeInstalledFile {
	hash: string
	projectId: number
	fileId: number
	projectType: string
	releaseType: number | null
}

export interface CurseForgeAvailableUpdate {
	hash: string
	projectId: number
	fileId: number
	displayName: string
	fileName: string
	releaseType: number
	fileDate: string | null
}

/** Checks CurseForge itself for newer files of installed CurseForge projects. */
export function findCurseForgeUpdates(
	gameVersion: string,
	loader: string,
	files: CurseForgeInstalledFile[],
): Promise<CurseForgeAvailableUpdate[]> {
	return integration('curseforge_find_updates', { gameVersion, loader, files })
}

/** Replaces an installed CurseForge file with another file of the same project. */
export function updateCurseForgeFile(
	instanceId: string,
	projectPath: string,
	modId: number,
	fileId: number,
	projectType: string,
): Promise<string> {
	return integration('curseforge_update_file', {
		instanceId,
		projectPath,
		modId,
		fileId,
		projectType,
	})
}

const AUTHORS_STORAGE_KEY = 'curseforge-project-authors'

/** The main author of each known CurseForge project, by project id. */
export type CurseForgeProjectAuthors = Record<string, CurseForgeAuthor>

export function getCachedCurseForgeAuthors(): CurseForgeProjectAuthors {
	try {
		return JSON.parse(localStorage.getItem(AUTHORS_STORAGE_KEY) ?? '{}')
	} catch {
		return {}
	}
}

/** Loads the main authors of the given projects and keeps them for offline use. */
export async function loadCurseForgeAuthors(modIds: number[]): Promise<CurseForgeProjectAuthors> {
	const projects = await getCurseForgeProjects(modIds)
	const authors = getCachedCurseForgeAuthors()
	for (const project of projects) {
		const author = project.authors?.[0]
		if (author) {
			const { id, name, url, avatarUrl } = author
			authors[project.id] = { id, name, url, avatarUrl }
		}
	}
	localStorage.setItem(AUTHORS_STORAGE_KEY, JSON.stringify(authors))
	return authors
}

const RELEASE_CHANNELS: Record<number, Labrinth.Versions.v2.VersionChannel> = {
	1: 'release',
	2: 'beta',
	3: 'alpha',
}

/** Describes a CurseForge file the way the version switcher expects versions. */
function toSwitcherVersion(
	file: CurseForgeFile,
	gameVersion: string,
	loader: string,
	projectType: CurseForgeProjectType,
): Labrinth.Versions.v2.Version {
	const values = file.gameVersions.map((value) => value.toLowerCase())
	const loaders =
		projectType === 'datapack'
			? ['datapack']
			: Object.keys(CURSEFORGE_LOADER_TYPES).filter((name) => values.includes(name))
	if (
		projectType === 'mod' &&
		!loaders.includes(loader) &&
		isCurseForgeFileCompatible(file, gameVersion, loader, projectType)
	) {
		loaders.push(loader)
	}
	const gameVersions = file.gameVersions.filter((value) => /^\d+\.\d+/.test(value))
	return {
		id: String(file.id),
		project_id: String(file.modId),
		author_id: '',
		name: file.displayName || file.fileName,
		version_number: file.displayName || file.fileName,
		dependencies: [],
		game_versions: gameVersions.includes(gameVersion)
			? [gameVersion, ...gameVersions.filter((value) => value !== gameVersion)]
			: gameVersions,
		version_type: RELEASE_CHANNELS[file.releaseType] ?? 'release',
		loaders,
		featured: false,
		status: 'listed',
		date_published: file.fileDate,
		downloads: file.downloadCount,
		files: [],
	}
}

/**
 * Lists the files of a CurseForge project for the version switcher, newest
 * first: files for this instance, the latest files for other setups, and the
 * installed file even when it is old.
 */
export async function getCurseForgeSwitcherVersions(
	modId: number,
	installedFileId: number,
	gameVersion: string,
	loader: string,
	projectType: CurseForgeProjectType,
): Promise<Labrinth.Versions.v2.Version[]> {
	const loaderType =
		projectType === 'mod' && loader !== 'quilt' ? getCurseForgeLoaderType(loader) : undefined
	const [matching, latest] = await Promise.all([
		getCurseForgeFiles(modId, { gameVersion, modLoaderType: loaderType, pageSize: 50 }),
		getCurseForgeFiles(modId, { pageSize: 50 }).catch(() => null),
	])
	const files = new Map(
		[...(matching.data ?? []), ...(latest?.data ?? [])]
			.filter((file) => file.isAvailable && !file.isServerPack)
			.map((file) => [file.id, file]),
	)
	if (!files.has(installedFileId)) {
		const installed = await getCurseForgeFile(modId, installedFileId).catch(() => null)
		if (installed) files.set(installed.id, installed)
	}
	return [...files.values()]
		.sort((a, b) => b.id - a.id)
		.map((file) => toSwitcherVersion(file, gameVersion, loader, projectType))
}
