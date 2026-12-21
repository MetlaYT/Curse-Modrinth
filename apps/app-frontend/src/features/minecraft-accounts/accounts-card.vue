<template>
	<div
		v-if="accounts.length === 0"
		class="flex flex-col gap-3 bg-button-bg border border-solid border-surface-5 rounded-xl p-3 mt-2"
	>
		<span>{{ formatMessage(messages.notSignedIn) }}</span>
		<Button type="colored" color="brand" :disabled="loginDisabled" @click="login()">
			<LogInIcon v-if="!loginDisabled" />
			<SpinnerIcon v-else class="animate-spin" />
			{{ formatMessage(messages.signInMicrosoft) }}
		</Button>
		<Button
			type="base"
			class="w-full !bg-button-bg !text-primary ![box-shadow:var(--shadow-button)]"
			:disabled="loginDisabled || elyByLoading"
			@click="openElyByModal"
		>
			<GlobeIcon />
			{{ formatMessage(messages.signInElyBy) }}
		</Button>
	</div>
	<Accordion
		v-else
		class="w-full mt-2 bg-button-bg border border-solid border-surface-5 rounded-xl overflow-clip"
		button-class="button-base w-full bg-transparent px-3 py-2 border-0 cursor-pointer"
		:open-by-default="false"
	>
		<template #title>
			<div class="flex gap-2 w-full min-w-0">
				<span class="relative inline-flex shrink-0">
					<Avatar
						size="36px"
						:src="
							selectedAccount
								? avatarUrl
								: 'https://launcher-files.modrinth.com/assets/steve_head.png'
						"
					/>
					<span
						class="pointer-events-none absolute -bottom-1 -right-1 flex size-4 items-center justify-center rounded-full bg-[#161a1d] p-[2px] shadow"
					>
						<CurseModrinthIcon class="size-full" />
					</span>
				</span>
				<div class="flex flex-col items-start w-full min-w-0">
					<span class="truncate w-full text-left">{{
						selectedAccount ? selectedAccount.profile.name : formatMessage(messages.selectAccount)
					}}</span>
					<span class="text-secondary text-xs">
						{{
							selectedAccount?.provider === 'elyby'
								? formatMessage(messages.elyByAccount)
								: formatMessage(messages.minecraftAccount)
						}}
					</span>
				</div>
			</div>
		</template>
		<div class="bg-button-bg pt-1 pb-2 border-0 border-t border-solid border-surface-5">
			<template v-if="accounts.length > 0">
				<div v-for="account in accounts" :key="account.profile.id" class="flex gap-1 items-center">
					<button
						class="flex items-center flex-shrink flex-grow overflow-clip gap-2 p-2 border-0 bg-transparent cursor-pointer button-base min-w-0"
						@click="setAccount(account)"
					>
						<RadioButtonCheckedIcon
							v-if="selectedAccount && selectedAccount.profile.id === account.profile.id"
							class="w-5 h-5 text-brand shrink-0"
						/>
						<RadioButtonIcon v-else class="w-5 h-5 text-secondary shrink-0" />
						<span class="relative inline-flex shrink-0">
							<Avatar :src="getAccountAvatarUrl(account)" size="24px" />
							<span
								class="pointer-events-none absolute -bottom-0.5 -right-0.5 flex size-3 items-center justify-center rounded-full bg-[#161a1d] p-[1.5px] shadow"
							>
								<CurseModrinthIcon class="size-full" />
							</span>
						</span>
						<p
							class="m-0 truncate min-w-0"
							:class="
								selectedAccount && selectedAccount.profile.id === account.profile.id
									? 'text-contrast font-semibold'
									: 'text-primary'
							"
						>
							{{ account.profile.name }}
						</p>
						<span
							v-if="account.provider === 'elyby'"
							class="ml-auto shrink-0 rounded-full bg-surface-4 px-2 py-0.5 text-[11px] font-semibold text-secondary"
						>
							Ely.by
						</span>
					</button>
					<IconButton
						v-tooltip="formatMessage(messages.removeAccount)"
						type="quiet"
						color="red"
						:label="formatMessage(messages.removeAccount)"
						class="mr-2 !bg-button-bg !text-primary ![box-shadow:var(--shadow-button)] hover:!bg-red focus-visible:!bg-red hover:!text-[var(--color-accent-contrast)] focus-visible:!text-[var(--color-accent-contrast)]"
						@click="logout(account.profile.id)"
					>
						<TrashIcon />
					</IconButton>
				</div>
			</template>
			<div v-if="accounts.length > 0" class="flex flex-col gap-2 px-2 pt-2">
				<Button
					class="w-full !bg-button-bg !text-primary ![box-shadow:var(--shadow-button)]"
					:disabled="loginDisabled"
					@click="login()"
				>
					<PlusIcon v-if="!loginDisabled" />
					<SpinnerIcon v-else class="animate-spin" />
					{{ formatMessage(messages.signInMicrosoft) }}
				</Button>
				<Button
					class="w-full !bg-button-bg !text-primary ![box-shadow:var(--shadow-button)]"
					:disabled="loginDisabled || elyByLoading"
					@click="openElyByModal"
				>
					<PlusIcon />
					{{ formatMessage(messages.signInElyBy) }}
				</Button>
			</div>
		</div>
	</Accordion>

	<NewModal
		ref="elyByModal"
		:header="formatMessage(messages.elyByModalTitle)"
		max-width="460px"
		:disable-close="elyByLoading"
	>
		<div class="flex flex-col gap-4">
			<p class="m-0 text-sm leading-5 text-secondary">
				{{ formatMessage(messages.elyByModalDescription) }}
			</p>
			<label class="flex flex-col gap-1.5">
				<span class="text-sm font-semibold text-contrast">
					{{ formatMessage(messages.elyByUsernameLabel) }}
				</span>
				<Input
					v-model="elyByUsername"
					class="w-full"
					autocomplete="username"
					:disabled="elyByLoading"
					:placeholder="formatMessage(messages.elyByUsernamePlaceholder)"
					@keydown.enter.prevent="submitElyByLogin"
				/>
			</label>
			<label class="flex flex-col gap-1.5">
				<span class="text-sm font-semibold text-contrast">
					{{ formatMessage(messages.elyByPasswordLabel) }}
				</span>
				<Input
					v-model="elyByPassword"
					class="w-full"
					type="password"
					autocomplete="current-password"
					:disabled="elyByLoading"
					@keydown.enter.prevent="submitElyByLogin"
				/>
			</label>
			<label v-if="elyByTotpStep" class="flex flex-col gap-1.5">
				<span class="text-sm font-semibold text-contrast">
					{{ formatMessage(messages.elyByTotpLabel) }}
				</span>
				<Input
					v-model="elyByTotp"
					class="w-full"
					inputmode="numeric"
					maxlength="7"
					autocomplete="one-time-code"
					:disabled="elyByLoading"
					:placeholder="formatMessage(messages.elyByTotpPlaceholder)"
					@keydown.enter.prevent="submitElyByLogin"
				/>
			</label>
			<p v-if="elyByError" class="m-0 text-sm font-medium leading-5 text-red" role="alert">
				{{ elyByError }}
			</p>
			<div class="flex justify-end gap-2 pt-1">
				<Button type="base" :disabled="elyByLoading" @click="closeElyByModal">
					{{ formatMessage(messages.cancel) }}
				</Button>
				<Button type="colored" color="brand" :disabled="elyByLoading" @click="submitElyByLogin">
					<SpinnerIcon v-if="elyByLoading" class="animate-spin" />
					<LogInIcon v-else />
					{{ formatMessage(messages.elyBySignIn) }}
				</Button>
			</div>
		</div>
	</NewModal>
</template>

<script setup lang="ts">
import {
	GlobeIcon,
	LogInIcon,
	PlusIcon,
	RadioButtonCheckedIcon,
	RadioButtonIcon,
	SpinnerIcon,
	TrashIcon,
} from '@modrinth/assets'
import {
	Accordion,
	Avatar,
	Button,
	defineMessages,
	IconButton,
	injectNotificationManager,
	Input,
	NewModal,
	useVIntl,
} from '@modrinth/ui'
import { arrayBufferToBase64 } from '@modrinth/utils'
import type { Ref } from 'vue'
import { computed, onUnmounted, ref } from 'vue'

import CurseModrinthIcon from '@/components/brand/CurseModrinthIcon.vue'
import { useAppEvent } from '@/composables/use-app-event'
import { handleSevereError } from '@/composables/use-error.js'
import { trackEvent } from '@/helpers/analytics'
import {
	elyby_login,
	get_default_user,
	login as login_flow,
	remove_user,
	set_default_user,
	users,
} from '@/helpers/auth'
import { generatePlayerHeadBlob, getPlayerHeadUrl } from '@/helpers/rendering/player-head'
import type { Skin } from '@/helpers/skins'
import { get_available_skins, normalize_skin_texture } from '@/helpers/skins'

const { formatMessage } = useVIntl()
const { handleError } = injectNotificationManager()

const emit = defineEmits<{
	change: []
}>()

type MinecraftCredential = {
	profile: {
		id: string
		name: string
	}
	provider?: 'microsoft' | 'elyby'
}

const STEVE_HEAD_URL = 'https://launcher-files.modrinth.com/assets/steve_head.png'

const accounts: Ref<MinecraftCredential[]> = ref([])
const loginDisabled = ref(false)
const elyByModal = ref<InstanceType<typeof NewModal>>()
const elyByUsername = ref('')
const elyByPassword = ref('')
const elyByTotp = ref('')
const elyByTotpStep = ref(false)
const elyByLoading = ref(false)
const elyByError = ref('')
const defaultUser = ref<string | undefined>()
const equippedSkin = ref<Skin | null>(null)
const equippedHeadUrl = ref<string>()
const elyByHeadUrls = ref<Record<string, string>>({})
let headRequest = 0
let elyByHeadsRequest = 0

async function updateHeadUrl(skin: Skin | null) {
	const request = ++headRequest
	if (equippedHeadUrl.value) URL.revokeObjectURL(equippedHeadUrl.value)
	equippedHeadUrl.value = undefined
	if (!skin) return
	const url = await getPlayerHeadUrl(skin)
	if (request !== headRequest) URL.revokeObjectURL(url)
	else equippedHeadUrl.value = url
}

function revokeElyByHeads() {
	Object.values(elyByHeadUrls.value).forEach((url) => URL.revokeObjectURL(url))
	elyByHeadUrls.value = {}
}

async function getElyByHeadUrl(account: MinecraftCredential) {
	const name = encodeURIComponent(account.profile.name)
	const texture = await normalize_skin_texture(`https://skinsystem.ely.by/skins/${name}.png`)
	const blob = await generatePlayerHeadBlob(`data:image/png;base64,${arrayBufferToBase64(texture)}`)
	return URL.createObjectURL(blob)
}

/**
 * Renders the heads of Ely.by accounts through the app backend, since Ely.by
 * textures cannot be read by the webview directly.
 */
async function updateElyByHeads(list: MinecraftCredential[]) {
	const request = ++elyByHeadsRequest
	const heads: Record<string, string> = {}
	await Promise.all(
		list
			.filter((account) => account.provider === 'elyby')
			.map(async (account) => {
				try {
					heads[account.profile.id] = await getElyByHeadUrl(account)
				} catch (error) {
					console.debug(`No Ely.by skin for ${account.profile.name}:`, error)
				}
			}),
	)
	if (request !== elyByHeadsRequest) {
		Object.values(heads).forEach((url) => URL.revokeObjectURL(url))
		return
	}
	revokeElyByHeads()
	elyByHeadUrls.value = heads
}

onUnmounted(() => {
	headRequest++
	elyByHeadsRequest++
	if (equippedHeadUrl.value) URL.revokeObjectURL(equippedHeadUrl.value)
	revokeElyByHeads()
})

async function refreshValues() {
	defaultUser.value = await get_default_user().catch(handleError)
	const userList = await users().catch(handleError)
	accounts.value = Array.isArray(userList) ? [...userList] : []
	accounts.value.sort((a, b) => (a.profile?.name ?? '').localeCompare(b.profile?.name ?? ''))
	void updateElyByHeads(accounts.value)

	try {
		const skins = await get_available_skins()
		equippedSkin.value = skins.find((skin) => skin.is_equipped) ?? null

		await updateHeadUrl(equippedSkin.value)
	} catch {
		equippedSkin.value = null
		void updateHeadUrl(null)
	}
}

async function setEquippedSkin(skin: Skin) {
	equippedSkin.value = skin

	try {
		await updateHeadUrl(skin)
	} catch (error) {
		console.warn('Failed to get head render for equipped skin:', error)
	}
}

function setLoginDisabled(value: boolean) {
	loginDisabled.value = value
}

defineExpose({
	refreshValues,
	setEquippedSkin,
	setLoginDisabled,
	login,
	loginDisabled,
})

await refreshValues()

const selectedAccount = computed(() =>
	accounts.value.find((account) => account.profile.id === defaultUser.value),
)

const avatarUrl = computed(() => {
	if (equippedSkin.value?.texture_key) {
		const cachedUrl = equippedHeadUrl.value
		if (cachedUrl) {
			return cachedUrl
		}
		if (selectedAccount.value?.provider !== 'elyby') {
			return `https://mc-heads.net/avatar/${equippedSkin.value.texture_key}/128`
		}
	}
	if (selectedAccount.value?.provider === 'elyby') {
		return elyByHeadUrls.value[selectedAccount.value.profile.id] ?? STEVE_HEAD_URL
	}
	if (selectedAccount.value?.profile?.id) {
		return `https://mc-heads.net/avatar/${selectedAccount.value.profile.id}/128`
	}
	return STEVE_HEAD_URL
})

function getAccountAvatarUrl(account: MinecraftCredential) {
	if (account.profile.id === selectedAccount.value?.profile?.id) {
		if (equippedSkin.value?.texture_key && equippedHeadUrl.value) {
			return equippedHeadUrl.value
		}
	}
	if (account.provider === 'elyby') {
		return elyByHeadUrls.value[account.profile.id] ?? STEVE_HEAD_URL
	}
	return `https://mc-heads.net/avatar/${account.profile.id}/128`
}

async function setAccount(account: MinecraftCredential) {
	defaultUser.value = account.profile.id
	await set_default_user(account.profile.id).catch(handleError)
	await refreshValues()
	emit('change')
}

async function login() {
	loginDisabled.value = true
	const loggedIn = await login_flow().catch(handleSevereError)

	if (loggedIn) {
		await setAccount(loggedIn)
	}

	trackEvent('AccountLogIn')
	loginDisabled.value = false
}

async function logout(id: string) {
	await remove_user(id).catch(handleError)
	await refreshValues()
	if (!selectedAccount.value && accounts.value.length > 0) {
		await setAccount(accounts.value[0])
	} else {
		emit('change')
	}
	trackEvent('AccountLogOut')
}

function openElyByModal() {
	elyByUsername.value = ''
	elyByPassword.value = ''
	elyByTotp.value = ''
	elyByTotpStep.value = false
	elyByError.value = ''
	elyByModal.value?.show()
}

function closeElyByModal() {
	if (elyByLoading.value) return
	elyByModal.value?.hide()
}

function getElyByErrorMessage(error: unknown) {
	const code =
		typeof error === 'object' && error !== null && 'code' in error
			? String((error as { code?: unknown }).code)
			: undefined

	switch (code) {
		case 'minecraft_auth_elyby_2fa_required':
			elyByTotpStep.value = true
			return formatMessage(messages.elyBy2faRequired)
		case 'minecraft_auth_elyby_invalid_2fa':
			return formatMessage(messages.elyByInvalid2fa)
		case 'minecraft_auth_elyby_invalid_credentials':
			return formatMessage(messages.elyByInvalidCredentials)
		case 'minecraft_auth_elyby_no_profile':
			return formatMessage(messages.elyByNoProfile)
		default: {
			const message =
				typeof error === 'object' && error !== null && 'message' in error
					? String((error as { message?: unknown }).message)
					: ''
			return message || formatMessage(messages.elyByGenericError)
		}
	}
}

async function submitElyByLogin() {
	if (elyByLoading.value) return

	const username = elyByUsername.value.trim()
	const password = elyByPassword.value

	if (!username || !password) {
		elyByError.value = formatMessage(messages.elyByMissingCredentials)
		return
	}

	const totp = elyByTotpStep.value ? elyByTotp.value.trim() : undefined
	if (elyByTotpStep.value && !totp) {
		elyByError.value = formatMessage(messages.elyByMissingTotp)
		return
	}

	elyByLoading.value = true
	elyByError.value = ''

	try {
		const loggedIn = await elyby_login(username, password, totp)

		if (loggedIn) {
			await setAccount(loggedIn)
		}

		trackEvent('AccountLogIn')
		elyByModal.value?.hide()
	} catch (error) {
		elyByError.value = getElyByErrorMessage(error)
	} finally {
		elyByLoading.value = false
	}
}

useAppEvent('process', async (e) => {
	if (e.event === 'launched') {
		await refreshValues()
	}
})

const messages = defineMessages({
	notSignedIn: {
		id: 'minecraft-account.not-signed-in',
		defaultMessage: 'Not signed in',
	},
	removeAccount: {
		id: 'minecraft-account.remove-account',
		defaultMessage: 'Remove account',
	},
	selectAccount: {
		id: 'minecraft-account.select-account',
		defaultMessage: 'Select account',
	},
	minecraftAccount: {
		id: 'minecraft-account.label',
		defaultMessage: 'Minecraft account',
	},
	elyByAccount: {
		id: 'minecraft-account.elyby.label',
		defaultMessage: 'Аккаунт Ely.by',
	},
	signInMicrosoft: {
		id: 'minecraft-account.sign-in-microsoft',
		defaultMessage: 'Войти через Microsoft',
	},
	signInElyBy: {
		id: 'minecraft-account.sign-in-elyby',
		defaultMessage: 'Войти через Ely.by',
	},
	elyByModalTitle: {
		id: 'minecraft-account.elyby.modal-title',
		defaultMessage: 'Вход через Ely.by',
	},
	elyByModalDescription: {
		id: 'minecraft-account.elyby.modal-description',
		defaultMessage:
			'Введите логин и пароль от аккаунта Ely.by. Подходит для пиратских (нелицензионных) аккаунтов.',
	},
	elyByUsernameLabel: {
		id: 'minecraft-account.elyby.username-label',
		defaultMessage: 'Логин или email',
	},
	elyByUsernamePlaceholder: {
		id: 'minecraft-account.elyby.username-placeholder',
		defaultMessage: 'Никнейм или email',
	},
	elyByPasswordLabel: {
		id: 'minecraft-account.elyby.password-label',
		defaultMessage: 'Пароль',
	},
	elyByTotpLabel: {
		id: 'minecraft-account.elyby.totp-label',
		defaultMessage: 'Код двухфакторной аутентификации',
	},
	elyByTotpPlaceholder: {
		id: 'minecraft-account.elyby.totp-placeholder',
		defaultMessage: '6 цифр',
	},
	elyBySignIn: {
		id: 'minecraft-account.elyby.sign-in',
		defaultMessage: 'Войти',
	},
	cancel: {
		id: 'minecraft-account.cancel',
		defaultMessage: 'Отмена',
	},
	elyByMissingCredentials: {
		id: 'minecraft-account.elyby.missing-credentials',
		defaultMessage: 'Введите логин и пароль.',
	},
	elyByMissingTotp: {
		id: 'minecraft-account.elyby.missing-totp',
		defaultMessage: 'Введите код двухфакторной аутентификации.',
	},
	elyBy2faRequired: {
		id: 'minecraft-account.elyby.2fa-required',
		defaultMessage:
			'Аккаунт защищён двухфакторной аутентификацией. Введите код из приложения-аутентификатора.',
	},
	elyByInvalid2fa: {
		id: 'minecraft-account.elyby.invalid-2fa',
		defaultMessage: 'Неверный код двухфакторной аутентификации. Попробуйте ещё раз.',
	},
	elyByInvalidCredentials: {
		id: 'minecraft-account.elyby.invalid-credentials',
		defaultMessage: 'Неверный логин или пароль Ely.by.',
	},
	elyByNoProfile: {
		id: 'minecraft-account.elyby.no-profile',
		defaultMessage: 'У этого аккаунта Ely.by нет игрового профиля Minecraft.',
	},
	elyByGenericError: {
		id: 'minecraft-account.elyby.generic-error',
		defaultMessage: 'Не удалось войти через Ely.by. Попробуйте ещё раз.',
	},
})
</script>
