<script setup lang="ts">
import { BugIcon, ExternalIcon, NewspaperIcon, ShieldAlertIcon } from '@modrinth/assets'
import { Button, Chips, defineMessages, useFormatDateTime, useVIntl } from '@modrinth/ui'
import { useQuery } from '@tanstack/vue-query'
import { openUrl } from '@tauri-apps/plugin-opener'
import { computed, ref, watch } from 'vue'

import {
	cachedMinecraftNewsQueryOptions,
	type CriticalIssue,
	type CriticalIssueFix,
	freshMinecraftNewsQueryOptions,
} from './queries'

type Tab = 'news' | 'issues'

const NEWS_LIMIT = 4
const ALL_NEWS_URL = 'https://www.minecraft.net/en-us/articles'
const LAST_VIEWED_KEY = 'minecraft-news-last-viewed'

const { formatMessage } = useVIntl()
const formatDate = useFormatDateTime({ dateStyle: 'long' })

const messages = defineMessages({
	newsTab: {
		id: 'app.news.minecraft-news',
		defaultMessage: 'Minecraft News',
	},
	issuesTab: {
		id: 'app.news.critical-issues',
		defaultMessage: 'Critical Issues',
	},
	viewAllNews: {
		id: 'app.news.view-all-minecraft',
		defaultMessage: 'Все новости',
	},
	newBadge: {
		id: 'app.news.new',
		defaultMessage: 'Новое',
	},
	offline: {
		id: 'app.news.offline',
		defaultMessage: 'Нет подключения, показаны сохранённые публикации.',
	},
	empty: {
		id: 'app.news.empty',
		defaultMessage: 'Новости появятся, когда лаунчер подключится к интернету.',
	},
	loading: {
		id: 'app.news.loading',
		defaultMessage: 'Загружаем новости Minecraft…',
	},
	noIssues: {
		id: 'app.news.no-issues',
		defaultMessage: 'Серьёзных проблем в актуальных версиях Minecraft сейчас не известно.',
	},
	issuesHint: {
		id: 'app.news.issues-hint',
		defaultMessage:
			'Только подтверждённые Mojang крупные ошибки актуальных версий и опасные уязвимости.',
	},
	criticalCount: {
		id: 'app.news.critical-count',
		defaultMessage:
			'{count, plural, one {# критическая проблема} few {# критические проблемы} other {# критических проблем}} в Minecraft',
	},
	severityCritical: {
		id: 'app.news.severity.critical',
		defaultMessage: 'Критично',
	},
	severityHigh: {
		id: 'app.news.severity.high',
		defaultMessage: 'Серьёзно',
	},
	sourceBugTracker: {
		id: 'app.news.source.bug-tracker',
		defaultMessage: 'Баг-трекер Mojang',
	},
	sourceVulnerability: {
		id: 'app.news.source.vulnerability',
		defaultMessage: 'Уязвимость, NVD',
	},
	status: {
		id: 'app.news.issue.status',
		defaultMessage: 'Статус',
	},
	versions: {
		id: 'app.news.issue.versions',
		defaultMessage: 'Версии',
	},
	cause: {
		id: 'app.news.issue.cause',
		defaultMessage: 'Причина',
	},
	unknownCause: {
		id: 'app.news.issue.unknown-cause',
		defaultMessage: 'пока не установлена',
	},
	fix: {
		id: 'app.news.issue.fix',
		defaultMessage: 'Исправление',
	},
	unknownFix: {
		id: 'app.news.issue.unknown-fix',
		defaultMessage: 'пока не подтверждено',
	},
	fixedIn: {
		id: 'app.news.issue.fixed-in',
		defaultMessage: 'исправлено в {versions}',
	},
	updateTo: {
		id: 'app.news.issue.update-to',
		defaultMessage: 'обновиться до {versions} или новее',
	},
	vendorAdvisory: {
		id: 'app.news.issue.vendor-advisory',
		defaultMessage: 'описано в бюллетене производителя по ссылке',
	},
	statusConfirmed: {
		id: 'app.news.issue.status.confirmed',
		defaultMessage: 'подтверждено Mojang',
	},
	statusCommunityConsensus: {
		id: 'app.news.issue.status.community-consensus',
		defaultMessage: 'подтверждено многими игроками',
	},
	statusPlausible: {
		id: 'app.news.issue.status.plausible',
		defaultMessage: 'вероятно, проверяется',
	},
	statusAnalyzed: {
		id: 'app.news.issue.status.analyzed',
		defaultMessage: 'проанализировано NVD',
	},
	statusAwaitingAnalysis: {
		id: 'app.news.issue.status.awaiting-analysis',
		defaultMessage: 'ожидает анализа NVD',
	},
	details: {
		id: 'app.news.issue.details',
		defaultMessage: 'Подробнее',
	},
})

const { data: cachedFeed } = useQuery(cachedMinecraftNewsQueryOptions())
const { data: freshFeed, error, isFetching } = useQuery(freshMinecraftNewsQueryOptions())

watch(error, (error) => {
	if (error) console.error('Failed to fetch Minecraft news', error)
})

const feed = computed(() => freshFeed.value ?? cachedFeed.value)
const news = computed(() => feed.value?.news.slice(0, NEWS_LIMIT) ?? [])
const issues = computed(() => feed.value?.issues ?? [])
const criticalIssues = computed(() => issues.value.filter((issue) => issue.severity === 'critical'))

const storedLastViewed = localStorage.getItem(LAST_VIEWED_KEY)
const lastViewed = storedLastViewed ? Date.parse(storedLastViewed) : null

function isNew(firstSeen: string) {
	return lastViewed !== null && Date.parse(firstSeen) > lastViewed
}

watch(
	feed,
	(feed) => {
		if (feed?.fetched_at) localStorage.setItem(LAST_VIEWED_KEY, new Date().toISOString())
	},
	{ immediate: true },
)

const tabs: Tab[] = ['news', 'issues']
const tab = ref<Tab>('news')
const tabChosen = ref(false)
watch(
	criticalIssues,
	(critical) => {
		if (!tabChosen.value && critical.some((issue) => isNew(issue.first_seen))) {
			tab.value = 'issues'
		}
	},
	{ immediate: true },
)

const tabModel = computed({
	get: () => tab.value,
	set: (value: Tab | null) => {
		tabChosen.value = true
		tab.value = value ?? 'news'
	},
})

function formatTab(item: Tab) {
	if (item === 'news') return formatMessage(messages.newsTab)
	const count = issues.value.length
	return count > 0
		? `${formatMessage(messages.issuesTab)} (${count})`
		: formatMessage(messages.issuesTab)
}

function issueSourceLabel(issue: CriticalIssue) {
	return formatMessage(
		issue.source === 'bug_tracker' ? messages.sourceBugTracker : messages.sourceVulnerability,
	)
}

const statusMessages: Record<string, (typeof messages)[keyof typeof messages]> = {
	Confirmed: messages.statusConfirmed,
	'Community Consensus': messages.statusCommunityConsensus,
	Plausible: messages.statusPlausible,
	Analyzed: messages.statusAnalyzed,
	Modified: messages.statusAnalyzed,
	'Awaiting Analysis': messages.statusAwaitingAnalysis,
	'Undergoing Analysis': messages.statusAwaitingAnalysis,
	Received: messages.statusAwaitingAnalysis,
}

function formatStatus(status: string) {
	const message = statusMessages[status]
	return message ? formatMessage(message) : status
}

function formatFix(fix: CriticalIssueFix | null) {
	if (!fix) return formatMessage(messages.unknownFix)
	switch (fix.type) {
		case 'fixed_in':
			return formatMessage(messages.fixedIn, { versions: fix.versions.join(', ') })
		case 'update_to':
			return formatMessage(messages.updateTo, { versions: fix.versions.join(', ') })
		case 'vendor_advisory':
			return formatMessage(messages.vendorAdvisory)
	}
}

function open(url: string) {
	void openUrl(url)
}
</script>

<template>
	<div class="p-4 flex flex-col gap-3">
		<Chips
			v-model="tabModel"
			:items="tabs"
			:format-label="formatTab"
			:capitalize="false"
			hide-checkmark-icon
			size="small"
		/>

		<p v-if="feed?.offline" class="m-0 text-xs text-secondary">
			{{ formatMessage(messages.offline) }}
		</p>

		<button
			v-if="tab === 'news' && criticalIssues.length > 0"
			class="flex items-center gap-2 rounded-xl border border-solid border-red bg-bg-red px-3 py-2 text-left text-sm font-medium text-red cursor-pointer"
			@click="tabModel = 'issues'"
		>
			<ShieldAlertIcon class="shrink-0" />
			{{ formatMessage(messages.criticalCount, { count: criticalIssues.length }) }}
		</button>

		<template v-if="tab === 'news'">
			<p v-if="!feed && isFetching" class="m-0 text-sm text-secondary">
				{{ formatMessage(messages.loading) }}
			</p>
			<p v-else-if="news.length === 0" class="m-0 text-sm text-secondary">
				{{ formatMessage(messages.empty) }}
			</p>
			<div v-if="news.length > 0" class="mt-1 flex w-full flex-col items-center gap-4">
				<a
					v-for="item in news"
					:key="item.id"
					:href="item.url"
					class="group flex w-full cursor-pointer flex-col gap-4 text-primary no-underline transition-all ease-in-out hover:brightness-125 active:scale-[0.99]"
					@click.prevent="open(item.url)"
				>
					<div v-if="item.image" class="relative">
						<img
							:src="item.image"
							alt=""
							loading="lazy"
							class="block aspect-video w-full rounded-xl border-[1px] border-solid border-button-border object-cover"
						/>
						<span
							v-if="isNew(item.first_seen)"
							class="absolute left-2 top-2 rounded-full bg-brand px-2 py-0.5 text-xs font-semibold text-brand-inverted"
						>
							{{ formatMessage(messages.newBadge) }}
						</span>
					</div>
					<div class="flex flex-col gap-2">
						<h3 class="m-0 text-base font-bold leading-tight text-contrast group-hover:underline">
							{{ item.title }}
						</h3>
						<p v-if="item.summary" class="m-0 text-sm leading-tight text-primary line-clamp-3">
							{{ item.summary }}
						</p>
						<div class="flex flex-wrap items-center gap-x-2 text-sm text-secondary">
							<span v-if="!item.image && isNew(item.first_seen)" class="font-semibold text-brand">
								{{ formatMessage(messages.newBadge) }}
							</span>
							{{ formatDate(item.date) }}
						</div>
					</div>
				</a>
				<Button type="colored" color="brand" size="xl" class="my-4" @click="open(ALL_NEWS_URL)">
					<NewspaperIcon />
					{{ formatMessage(messages.viewAllNews) }}
				</Button>
			</div>
		</template>

		<template v-else>
			<p class="m-0 text-xs text-secondary">{{ formatMessage(messages.issuesHint) }}</p>
			<p v-if="issues.length === 0" class="m-0 text-sm text-secondary">
				{{ formatMessage(messages.noIssues) }}
			</p>
			<article
				v-for="issue in issues"
				:key="issue.id"
				class="flex flex-col gap-2 rounded-xl border border-solid p-3"
				:class="issue.severity === 'critical' ? 'border-red' : 'border-orange'"
			>
				<div class="flex flex-wrap items-center gap-2 text-xs">
					<span
						class="rounded-full px-2 py-0.5 font-semibold"
						:class="
							issue.severity === 'critical' ? 'bg-bg-red text-red' : 'bg-bg-orange text-orange'
						"
					>
						{{
							formatMessage(
								issue.severity === 'critical' ? messages.severityCritical : messages.severityHigh,
							)
						}}
					</span>
					<span
						v-if="isNew(issue.first_seen)"
						class="rounded-full bg-brand-highlight px-1.5 font-semibold text-brand"
					>
						{{ formatMessage(messages.newBadge) }}
					</span>
					<span class="flex items-center gap-1 text-secondary">
						<BugIcon v-if="issue.source === 'bug_tracker'" class="size-3.5" />
						<ShieldAlertIcon v-else class="size-3.5" />
						{{ issueSourceLabel(issue) }}
					</span>
				</div>
				<h4 class="m-0 text-sm font-semibold leading-tight text-contrast">{{ issue.title }}</h4>
				<p v-if="issue.summary" class="m-0 text-xs leading-snug text-secondary line-clamp-4">
					{{ issue.summary }}
				</p>
				<dl class="m-0 grid grid-cols-[auto_1fr] gap-x-2 gap-y-1 text-xs">
					<template v-if="issue.status">
						<dt class="text-secondary">{{ formatMessage(messages.status) }}</dt>
						<dd class="m-0">{{ formatStatus(issue.status) }}</dd>
					</template>
					<template v-if="issue.affected_versions.length > 0">
						<dt class="text-secondary">{{ formatMessage(messages.versions) }}</dt>
						<dd class="m-0">{{ issue.affected_versions.join(', ') }}</dd>
					</template>
					<dt class="text-secondary">{{ formatMessage(messages.cause) }}</dt>
					<dd class="m-0">{{ issue.cause ?? formatMessage(messages.unknownCause) }}</dd>
					<dt class="text-secondary">{{ formatMessage(messages.fix) }}</dt>
					<dd class="m-0">{{ formatFix(issue.fix) }}</dd>
				</dl>
				<div class="flex items-center justify-between gap-2 text-xs text-secondary">
					<span>{{ formatDate(issue.date) }}</span>
					<a
						:href="issue.url"
						class="flex items-center gap-1 font-medium text-link"
						@click.prevent="open(issue.url)"
					>
						{{ formatMessage(messages.details) }}
						<ExternalIcon class="size-3.5" />
					</a>
				</div>
			</article>
		</template>
	</div>
</template>
