<script setup lang="ts">
import {
	CurseForgeIcon,
	DownloadIcon,
	ExternalIcon,
	LeftArrowIcon,
	SpinnerIcon,
} from '@modrinth/assets'
import {
	Button,
	DropdownSelect,
	injectNotificationManager,
	NewModal,
	ProjectSourceIcon,
	useFormatBytes,
	useFormatNumber,
} from '@modrinth/ui'
import { openUrl } from '@tauri-apps/plugin-opener'
import { computed, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'

import { toError } from '@/helpers/errors'
import {
	install_create_modpack_instance,
	installJobInstanceId,
	wait_for_install_job,
} from '@/helpers/install'
import { list as listInstances } from '@/helpers/instance'
import { get_game_versions } from '@/helpers/tags'
import type { GameInstance } from '@/helpers/types'
import { injectAppEvents } from '@/providers/app-events'
import {
	CURSEFORGE_LOADER_TYPES,
	CURSEFORGE_RELEASE_TYPES,
	type CurseForgeFile,
	type CurseForgeMod,
	type CurseForgePreparedPack,
	type CurseForgeProjectType,
	findCompatibleCurseForgeFile,
	getCompatibleCurseForgeLoaders,
	getCurseForgeFiles,
	getCurseForgeLoader,
	getCurseForgeMcVersion,
	getCurseForgeProject,
	getInstalledCurseForgeProjectIds,
	installCurseForgeFiles,
	isCurseForgeFileCompatible,
	prepareCurseForgeModpack,
	resolveCurseForgeInstallPlan,
} from '@/services/curseforge'

const route = useRoute()
const router = useRouter()
const appEvents = injectAppEvents()
const { addNotification, handleError } = injectNotificationManager()
const formatNumber = useFormatNumber()
const formatBytes = useFormatBytes()

const projectId = computed(() => Number(route.params.id))
const project = ref<CurseForgeMod | null>(null)
const files = ref<CurseForgeFile[]>([])
const instances = ref<GameInstance[]>([])
const gameVersions = ref<string[]>([])
const loading = ref(true)
const filesLoading = ref(false)
const error = ref<string | null>(null)

const instanceQueryId = computed(() => {
	const raw = route.query.i
	if (Array.isArray(raw)) return String(raw[0] ?? '')
	return typeof raw === 'string' ? raw : ''
})

const gameVersionFilter = ref('')
const loaderFilter = ref('')

const loaderLabels: Record<string, string> = {
	forge: 'Forge',
	fabric: 'Fabric',
	quilt: 'Quilt',
	neoforge: 'NeoForge',
}

const loaderOptions = computed(() => [
	{ value: '', label: 'Any loader' },
	...Object.keys(CURSEFORGE_LOADER_TYPES).map((value) => ({
		value,
		label: loaderLabels[value] ?? value,
	})),
])
const versionOptions = computed(() => [
	{ value: '', label: 'Any version' },
	...gameVersions.value.map((version) => ({ value: version, label: version })),
])

const targetFile = ref<CurseForgeFile | null>(null)
const targetModal = ref<InstanceType<typeof NewModal> | null>(null)
const selectedInstanceId = ref('')
const dependencies = ref<Array<{ modId: number; file: CurseForgeFile; name: string }>>([])
const dependenciesLoading = ref(false)
const installing = ref(false)
const installProgress = ref('')

const packModal = ref<InstanceType<typeof NewModal> | null>(null)
const preparedPack = ref<CurseForgePreparedPack | null>(null)
const preparingPack = ref(false)

const selectedInstance = computed(
	() => instances.value.find((instance) => instance.id === selectedInstanceId.value) ?? null,
)

const isModpack = computed(() => project.value?.classId === 4471)

const installProjectType = computed<CurseForgeProjectType>(() => {
	if (project.value?.classId === 4471) return 'modpack'
	if (project.value?.classId === 6552) return 'shader'
	if (project.value?.classId === 12) return 'resourcepack'
	if (project.value?.classId === 6945) return 'datapack'
	return 'mod'
})

const targetCompatibility = computed(() => {
	const file = targetFile.value
	const instance = selectedInstance.value
	if (!file || !instance) return null
	const fileVersion = getCurseForgeMcVersion(file)
	const fileLoader = getCurseForgeLoader(file)
	const issues: string[] = []
	if (fileVersion && !file.gameVersions.includes(instance.game_version)) {
		issues.push(`File targets Minecraft ${fileVersion}, instance runs ${instance.game_version}`)
	}
	if (fileLoader && instance.loader !== 'vanilla') {
		if (!getCompatibleCurseForgeLoaders(instance.loader).includes(fileLoader)) {
			issues.push(
				`File targets ${loaderLabels[fileLoader] ?? fileLoader}, instance uses ${instance.loader}`,
			)
		}
	} else if (fileLoader && instance.loader === 'vanilla') {
		issues.push('This is a mod file, but the instance has no mod loader')
	}
	const incompatible = issues.length > 0 && installProjectType.value !== 'resourcepack'
	return { issues, incompatible }
})

const canInstall = computed(
	() =>
		!!targetFile.value &&
		!!selectedInstance.value &&
		!installing.value &&
		!targetCompatibility.value?.incompatible,
)

const logoUrl = computed(
	() => project.value?.logo?.thumbnailUrl ?? project.value?.logo?.url ?? null,
)

const authorNames = computed(
	() => project.value?.authors.map((author) => author.name).join(', ') ?? '',
)

const projectUrl = computed(() => project.value?.links?.websiteUrl ?? project.value?.externalUrl)

const modDistributionAllowed = computed(() => project.value?.allowModDistribution !== false)

function displayVersion(value: string): string {
	return value || 'Any version'
}

function displayLoader(value: string): string {
	return loaderLabels[value] ?? (value || 'Any loader')
}

function releaseTypeLabel(type: number): string {
	return CURSEFORGE_RELEASE_TYPES[type] ?? 'release'
}

function downloadCount(count: number): string {
	return formatNumber(count)
}

function fileSize(size: number): string {
	return formatBytes(size)
}

function fileDate(value: string): string {
	return value ? new Date(value).toLocaleDateString() : 'Unknown'
}

function fileMetadata(file: CurseForgeFile): string {
	const parts = [releaseTypeLabel(file.releaseType)]
	const version = getCurseForgeMcVersion(file)
	if (version) parts.push(version)
	const loader = getCurseForgeLoader(file)
	if (loader) parts.push(loaderLabels[loader] ?? loader)
	return parts.join(' · ')
}

async function loadProject(): Promise<void> {
	loading.value = true
	error.value = null
	try {
		const response = await getCurseForgeProject(projectId.value)
		project.value = response.data
	} catch (err) {
		error.value = toError(err).message
	} finally {
		loading.value = false
	}
}

async function loadFiles(): Promise<void> {
	if (!project.value) return
	filesLoading.value = true
	try {
		const response = await getCurseForgeFiles(projectId.value, {
			gameVersion: gameVersionFilter.value || null,
			modLoaderType: loaderFilter.value ? CURSEFORGE_LOADER_TYPES[loaderFilter.value] : null,
			pageSize: 50,
		})
		files.value = response.data
	} catch (err) {
		handleError(err)
		files.value = []
	} finally {
		filesLoading.value = false
	}
}

async function loadInstances(): Promise<void> {
	instances.value = await listInstances()
}

async function loadGameVersions(): Promise<void> {
	try {
		const versions = (await get_game_versions()) as Array<{
			version: string
			version_type: string
		}>
		gameVersions.value = versions
			.filter((version) => version.version_type === 'release')
			.map((version) => version.version)
	} catch {
		gameVersions.value = []
	}
}

function back(): void {
	const type = project.value ? installProjectType.value : 'modpack'
	void router.push({
		path: `/curseforge/${type}`,
		query: instanceQueryId.value ? { i: instanceQueryId.value } : undefined,
	})
}

function resolvePresetInstance(preferredId?: string): string {
	const candidate = preferredId || instanceQueryId.value
	if (!candidate) return ''
	return instances.value.some((instance) => instance.id === candidate) ? candidate : ''
}

function pickBestFile(instance: GameInstance | null): CurseForgeFile | null {
	const available = files.value.filter((file) => file.isAvailable)
	const candidates = available.length ? available : files.value
	if (candidates.length === 0) return null
	if (!instance) return candidates[0]

	const match = candidates.find((file) =>
		isCurseForgeFileCompatible(
			file,
			instance.game_version,
			instance.loader,
			installProjectType.value === 'modpack' ? 'mod' : installProjectType.value,
		),
	)
	return match ?? candidates[0]
}

/** Asks CurseForge for the file that fits the instance, not only the loaded page of files. */
async function bestFileFor(instance: GameInstance | null): Promise<CurseForgeFile | null> {
	if (instance && !isModpack.value) {
		try {
			const file = await findCompatibleCurseForgeFile(
				projectId.value,
				installProjectType.value,
				instance.game_version,
				instance.loader,
			)
			if (file) return file
		} catch (error) {
			console.warn('Could not find a compatible CurseForge file', error)
		}
	}
	return pickBestFile(instance)
}

async function installBestFile(): Promise<void> {
	selectedInstanceId.value = resolvePresetInstance(instanceQueryId.value)
	const file = isModpack.value ? files.value[0] : await bestFileFor(selectedInstance.value)
	if (file) await openInstall(file, instanceQueryId.value)
}

async function openInstall(file: CurseForgeFile, preferredInstanceId?: string): Promise<void> {
	if (project.value?.classId === 4471) {
		await prepareModpack(file)
		return
	}
	targetFile.value = file
	selectedInstanceId.value = resolvePresetInstance(preferredInstanceId)
	dependencies.value = []
	targetModal.value?.show()
	if (selectedInstanceId.value) {
		await loadDependencies()
	}
}

async function handleRouteInstallRequest(): Promise<void> {
	if (route.query.install !== '1') return
	if (!project.value || files.value.length === 0) return

	selectedInstanceId.value = resolvePresetInstance()
	const file = await bestFileFor(selectedInstance.value)
	if (!file) return

	await openInstall(file, selectedInstanceId.value)

	const nextQuery = { ...route.query }
	delete nextQuery.install
	await router.replace({ path: route.path, query: nextQuery })
}

async function onInstanceChange(value: string | number | null | undefined): Promise<void> {
	selectedInstanceId.value = String(value ?? '')
	await loadDependencies()
}

async function loadDependencies(): Promise<void> {
	dependencies.value = []
	if (!targetFile.value || !selectedInstance.value) return
	if (project.value?.classId !== 6) return
	dependenciesLoading.value = true
	try {
		const plan = await resolveCurseForgeInstallPlan(
			projectId.value,
			targetFile.value,
			selectedInstance.value.game_version,
			selectedInstance.value.loader,
			await getInstalledCurseForgeProjectIds(selectedInstance.value.id),
		)
		dependencies.value = plan.filter((entry) => entry.modId !== projectId.value)
	} catch {
		dependencies.value = []
	} finally {
		dependenciesLoading.value = false
	}
}

async function installSelectedFile(): Promise<void> {
	const file = targetFile.value
	const instance = selectedInstance.value
	if (!file || !instance || !canInstall.value) return
	installing.value = true
	installProgress.value = `Installing ${project.value?.name ?? 'project'}...`
	try {
		await installCurseForgeFiles(instance.id, [
			{ modId: projectId.value, fileId: file.id, projectType: installProjectType.value },
			...dependencies.value.map((dependency) => ({
				modId: dependency.modId,
				fileId: dependency.file.id,
				projectType: 'mod' as const,
			})),
		])
		addNotification({
			type: 'success',
			title: 'Installed from CurseForge',
			text: `${project.value?.name ?? 'Project'} was added to ${instance.name}.`,
		})
		targetModal.value?.hide()
	} catch (err) {
		handleError(err)
	} finally {
		installing.value = false
		installProgress.value = ''
	}
}

async function prepareModpack(file: CurseForgeFile): Promise<void> {
	preparingPack.value = true
	preparedPack.value = null
	packModal.value?.show()
	try {
		preparedPack.value = await prepareCurseForgeModpack(projectId.value, file.id)
	} catch (err) {
		handleError(err)
		packModal.value?.hide()
	} finally {
		preparingPack.value = false
	}
}

async function installPreparedModpack(): Promise<void> {
	const prepared = preparedPack.value
	if (!prepared || installing.value) return
	installing.value = true
	try {
		const job = await install_create_modpack_instance({
			type: 'fromFile',
			path: prepared.mrpackPath,
		})
		const instanceId = installJobInstanceId(job)
		addNotification({
			type: 'success',
			title: 'Modpack install started',
			text: prepared.name,
		})
		packModal.value?.hide()
		await wait_for_install_job(appEvents, job.job_id)
		if (instanceId) {
			await router.push(`/instance/${encodeURIComponent(instanceId)}`)
		}
	} catch (err) {
		handleError(err)
	} finally {
		installing.value = false
	}
}

async function openExternal(url: string | null | undefined): Promise<void> {
	if (!url) return
	await openUrl(url).catch(handleError)
}

onMounted(async () => {
	await Promise.all([loadGameVersions(), loadInstances()])
	await loadProject()
	await loadFiles()
	await handleRouteInstallRequest()
})

watch(
	() => route.params.id,
	async (value, previous) => {
		if (!value || value === previous || route.name !== 'CurseForgeProject') return
		await loadProject()
		await loadFiles()
		await handleRouteInstallRequest()
	},
)

watch(
	() => [gameVersionFilter.value, loaderFilter.value],
	() => {
		void loadFiles()
	},
)
</script>

<template>
	<div class="flex h-full flex-col gap-4 overflow-auto p-6">
		<div class="flex items-center gap-2">
			<Button type="quiet" @click="back">
				<LeftArrowIcon class="size-4" />
				Back to CurseForge
			</Button>
		</div>

		<div v-if="loading" class="flex items-center gap-2 text-secondary">
			<SpinnerIcon class="size-4 animate-spin" />
			Loading project...
		</div>

		<div v-else-if="error" class="rounded-xl border border-solid border-red bg-bg-raised p-4">
			<p class="m-0 font-semibold text-red">Unable to load this project</p>
			<p class="m-0 mt-1 text-secondary">{{ error }}</p>
		</div>

		<template v-else-if="project">
			<div
				class="flex flex-wrap gap-4 rounded-xl border border-solid border-divider bg-bg-raised p-5"
			>
				<img
					v-if="logoUrl"
					:src="logoUrl"
					:alt="project.name"
					class="size-24 shrink-0 rounded-2xl object-cover"
				/>
				<div
					v-else
					class="flex size-24 shrink-0 items-center justify-center rounded-2xl bg-surface-3"
				>
					<CurseForgeIcon class="size-10 text-secondary" />
				</div>
				<div class="min-w-0 flex-1">
					<div class="flex items-center gap-2">
						<h1 class="m-0 text-2xl font-semibold text-contrast">{{ project.name }}</h1>
						<ProjectSourceIcon source="curseforge" />
					</div>
					<p class="m-0 mt-1 text-secondary">by {{ authorNames }}</p>
					<p class="m-0 mt-3 max-w-3xl text-secondary">{{ project.summary }}</p>
					<div class="mt-3 flex flex-wrap items-center gap-4 text-sm text-secondary">
						<span class="flex items-center gap-1">
							<DownloadIcon class="size-4" />
							{{ downloadCount(project.downloadCount) }} downloads
						</span>
						<span v-if="project.categories.length">
							{{ project.categories.map((category) => category.name).join(', ') }}
						</span>
						<button
							v-if="projectUrl"
							class="flex cursor-pointer items-center gap-1 border-0 bg-transparent p-0 text-brand"
							@click="openExternal(projectUrl)"
						>
							<ExternalIcon class="size-4" />
							Official page
						</button>
					</div>
				</div>
				<div class="flex shrink-0 flex-col items-end gap-2">
					<Button
						v-if="files.length"
						type="colored"
						color="brand"
						:disabled="!modDistributionAllowed || preparingPack"
						@click="installBestFile"
					>
						{{ isModpack ? 'Install modpack' : 'Install' }}
					</Button>
					<p
						v-if="!modDistributionAllowed"
						class="m-0 max-w-[220px] text-right text-xs text-secondary"
					>
						The author disabled third-party downloads. Use the official page to download this file
						manually.
					</p>
				</div>
			</div>

			<div class="flex flex-wrap items-center gap-3">
				<h2 class="m-0 text-lg font-semibold text-contrast">Files</h2>
				<div class="flex items-center gap-2">
					<span class="text-sm text-secondary">Version</span>
					<DropdownSelect
						:model-value="gameVersionFilter"
						:options="versionOptions.map((option) => option.value)"
						name="curseforge-detail-version"
						:display-name="displayVersion"
						@update:model-value="(value) => (gameVersionFilter = String(value ?? ''))"
					/>
				</div>
				<div class="flex items-center gap-2">
					<span class="text-sm text-secondary">Loader</span>
					<DropdownSelect
						:model-value="loaderFilter"
						:options="loaderOptions.map((option) => option.value)"
						name="curseforge-detail-loader"
						:display-name="displayLoader"
						@update:model-value="(value) => (loaderFilter = String(value ?? ''))"
					/>
				</div>
				<span v-if="filesLoading" class="flex items-center gap-1 text-sm text-secondary">
					<SpinnerIcon class="size-4 animate-spin" /> Loading
				</span>
				<span class="ml-auto text-sm text-secondary">{{ files.length }} files</span>
			</div>

			<div v-if="!filesLoading && files.length === 0" class="p-6 text-secondary">
				No files match these filters. Try another game version or loader.
			</div>

			<div class="flex flex-col gap-2 pb-8">
				<div
					v-for="file in files"
					:key="file.id"
					class="flex flex-wrap items-center gap-3 rounded-xl border border-solid border-divider bg-bg-raised p-4"
				>
					<div class="min-w-0 flex-1">
						<div class="flex flex-wrap items-center gap-2">
							<span class="font-semibold text-contrast">{{
								file.displayName || file.fileName
							}}</span>
							<span class="rounded-full bg-surface-3 px-2 py-0.5 text-xs text-secondary">
								{{ releaseTypeLabel(file.releaseType) }}
							</span>
							<span
								v-if="!file.isAvailable"
								class="rounded-full bg-highlight-red px-2 py-0.5 text-xs text-red"
							>
								Unavailable
							</span>
						</div>
						<div class="mt-1 flex flex-wrap gap-x-3 gap-y-1 text-xs text-secondary">
							<span>{{ fileMetadata(file) }}</span>
							<span>{{ fileSize(file.fileLength) }}</span>
							<span>{{ fileDate(file.fileDate) }}</span>
							<span>{{ downloadCount(file.downloadCount) }} downloads</span>
							<span v-if="file.dependencies.length">
								{{ file.dependencies.length }} dependencies
							</span>
						</div>
					</div>
					<Button
						type="outlined"
						:disabled="!file.isAvailable || !modDistributionAllowed"
						@click="openInstall(file, instanceQueryId)"
					>
						{{ isModpack ? 'Install pack' : 'Install' }}
					</Button>
				</div>
			</div>
		</template>

		<NewModal ref="targetModal" header="Install file" width="560px">
			<div class="flex flex-col gap-4">
				<div>
					<label class="mb-1 block text-sm font-semibold text-contrast">Target instance</label>
					<DropdownSelect
						:model-value="selectedInstanceId"
						:options="['', ...instances.map((instance) => instance.id)]"
						:display-name="
							(id) => {
								const instance = instances.find((entry) => entry.id === id)
								return instance
									? `${instance.name} — ${instance.game_version} ${instance.loader}`
									: 'Select an instance'
							}
						"
						name="curseforge-install-instance"
						@update:model-value="onInstanceChange"
					/>
				</div>

				<div v-if="targetFile" class="rounded-lg bg-surface-2 p-3 text-sm text-secondary">
					<p class="m-0 font-semibold text-contrast">{{ targetFile.displayName }}</p>
					<p class="m-0 mt-1">
						{{ fileMetadata(targetFile) }} · {{ fileSize(targetFile.fileLength) }}
					</p>
				</div>

				<div
					v-if="targetCompatibility"
					class="rounded-lg p-3 text-sm"
					:class="
						targetCompatibility.incompatible
							? 'bg-highlight-red text-red'
							: 'bg-surface-2 text-secondary'
					"
				>
					<p v-if="targetCompatibility.incompatible" class="m-0 font-semibold">
						This file is not compatible with the selected instance.
					</p>
					<ul v-if="targetCompatibility.issues.length" class="m-0 mt-1 list-disc pl-5">
						<li v-for="issue in targetCompatibility.issues" :key="issue">{{ issue }}</li>
					</ul>
					<p v-else class="m-0">Compatible with the selected instance.</p>
				</div>

				<div v-if="dependenciesLoading" class="flex items-center gap-2 text-sm text-secondary">
					<SpinnerIcon class="size-4 animate-spin" />
					Resolving required dependencies...
				</div>
				<div v-else-if="dependencies.length" class="rounded-lg bg-surface-2 p-3">
					<p class="m-0 text-sm font-semibold text-contrast">Required dependencies</p>
					<ul class="m-0 mt-1 list-disc pl-5 text-sm text-secondary">
						<li v-for="dependency in dependencies" :key="dependency.modId">
							{{ dependency.name }}
						</li>
					</ul>
				</div>
			</div>

			<template #actions>
				<div class="flex items-center justify-end gap-2">
					<span v-if="installProgress" class="mr-auto text-sm text-secondary">
						{{ installProgress }}
					</span>
					<Button :disabled="installing" @click="targetModal?.hide()">Cancel</Button>
					<Button type="colored" color="brand" :disabled="!canInstall" @click="installSelectedFile">
						<SpinnerIcon v-if="installing" class="size-4 animate-spin" />
						Install
					</Button>
				</div>
			</template>
		</NewModal>

		<NewModal ref="packModal" header="Install CurseForge modpack" width="640px">
			<div v-if="preparingPack" class="flex items-center gap-2 text-secondary">
				<SpinnerIcon class="size-4 animate-spin" />
				Preparing modpack: downloading the manifest and converting it to Modrinth format...
			</div>
			<div v-else-if="preparedPack" class="flex flex-col gap-3">
				<div class="rounded-lg bg-surface-2 p-3">
					<p class="m-0 font-semibold text-contrast">{{ preparedPack.name }}</p>
					<p class="m-0 mt-1 text-sm text-secondary">
						Minecraft {{ preparedPack.gameVersion }} · {{ preparedPack.loader }}
						<span v-if="preparedPack.loaderVersion"> {{ preparedPack.loaderVersion }}</span>
						· {{ preparedPack.fileCount }} files
					</p>
				</div>
				<div v-if="preparedPack.skippedFiles.length" class="rounded-lg bg-highlight-orange p-3">
					<p class="m-0 text-sm font-semibold text-orange">
						{{ preparedPack.skippedFiles.length }} files could not be included automatically
					</p>
					<p class="m-0 mt-1 text-sm text-secondary">
						Authors can restrict third-party downloads. The pack will still install, but you may
						need to download these files manually:
					</p>
					<ul class="m-0 mt-2 max-h-40 list-disc overflow-auto pl-5 text-sm text-secondary">
						<li v-for="file in preparedPack.skippedFiles" :key="`${file.projectId}-${file.fileId}`">
							{{ file.name }}
							<button
								v-if="file.url"
								class="cursor-pointer border-0 bg-transparent p-0 text-brand underline"
								@click="openExternal(file.url)"
							>
								download
							</button>
						</li>
					</ul>
				</div>
				<p class="m-0 text-sm text-secondary">
					The modpack will be converted to an .mrpack and installed as a new instance. Existing
					instances are not modified.
				</p>
			</div>
			<template #actions>
				<div class="flex justify-end gap-2">
					<Button :disabled="installing" @click="packModal?.hide()">Cancel</Button>
					<Button
						type="colored"
						color="brand"
						:disabled="!preparedPack || installing"
						@click="installPreparedModpack"
					>
						<SpinnerIcon v-if="installing" class="size-4 animate-spin" />
						Install modpack
					</Button>
				</div>
			</template>
		</NewModal>
	</div>
</template>
