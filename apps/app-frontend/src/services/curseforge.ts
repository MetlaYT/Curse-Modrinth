import { invoke } from '@tauri-apps/api/core'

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
	dateUploaded: string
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

export function hasCurseForgeApiKey(): Promise<boolean> {
	return integration('curseforge_has_api_key')
}

export function hasCustomCurseForgeApiKey(): Promise<boolean> {
	return integration('curseforge_has_custom_api_key')
}

export function setCurseForgeApiKey(apiKey: string): Promise<void> {
	return integration('curseforge_set_api_key', { apiKey })
}

export function clearCurseForgeApiKey(): Promise<void> {
	return integration('curseforge_clear_api_key')
}

export function searchCurseForge(
	params: CurseForgeSearchParams,
): Promise<CurseForgeSearchResponse> {
	return integration('curseforge_search', { request: params })
}

export function getCurseForgeProject(modId: number): Promise<{ data: CurseForgeMod }> {
	return integration('curseforge_get_mod', { modId })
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

export function getCurseForgeFile(
	modId: number,
	fileId: number,
): Promise<{ data: CurseForgeFile }> {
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

export async function resolveCurseForgeInstallPlan(
	modId: number,
	file: CurseForgeFile,
	gameVersion: string,
	loaderType?: number,
	visited = new Set<number>(),
): Promise<Array<{ modId: number; file: CurseForgeFile; name: string }>> {
	if (visited.has(modId)) return []
	visited.add(modId)

	const plan: Array<{ modId: number; file: CurseForgeFile; name: string }> = [
		{ modId, file, name: file.displayName || file.fileName },
	]

	for (const dependency of file.dependencies) {
		if (dependency.relationType !== CURSEFORGE_RELATION_TYPES.requiredDependency) continue
		if (visited.has(dependency.modId)) continue

		try {
			const [{ data: project }, filesResponse] = await Promise.all([
				getCurseForgeProject(dependency.modId),
				getCurseForgeFiles(dependency.modId, {
					gameVersion,
					modLoaderType: loaderType,
					pageSize: 50,
				}),
			])
			const compatible = filesResponse.data.find((candidate) => {
				if (!candidate.isAvailable) return false
				const candidateVersion = getCurseForgeMcVersion(candidate)
				const candidateLoader = getCurseForgeLoader(candidate)
				return (
					(!candidateVersion || candidateVersion === gameVersion) &&
					(!loaderType ||
						!candidateLoader ||
						getCurseForgeLoaderType(candidateLoader) === loaderType)
				)
			})
			if (!compatible) continue
			const nested = await resolveCurseForgeInstallPlan(
				dependency.modId,
				compatible,
				gameVersion,
				loaderType,
				visited,
			)
			for (const entry of nested) {
				if (!plan.some((existing) => existing.modId === entry.modId)) {
					plan.push({ ...entry, name: project.name || entry.name })
				}
			}
		} catch {
			// A dependency that cannot be resolved is reported by the caller.
		}
	}

	return plan
}
