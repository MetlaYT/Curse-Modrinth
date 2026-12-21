import { queryOptions } from '@tanstack/vue-query'
import { invoke } from '@tauri-apps/api/core'

export type MinecraftNewsKind =
	| 'release'
	| 'snapshot'
	| 'pre_release'
	| 'release_candidate'
	| 'bedrock'
	| 'announcement'

export interface MinecraftNewsItem {
	id: string
	kind: MinecraftNewsKind
	title: string
	summary: string
	date: string
	url: string
	image: string | null
	first_seen: string
}

export type CriticalIssueSeverity = 'critical' | 'high'
export type CriticalIssueSource = 'bug_tracker' | 'vulnerability'

export type CriticalIssueFix =
	| { type: 'fixed_in'; versions: string[] }
	| { type: 'update_to'; versions: string[] }
	| { type: 'vendor_advisory' }

export interface CriticalIssue {
	id: string
	source: CriticalIssueSource
	title: string
	summary: string
	severity: CriticalIssueSeverity
	status: string | null
	affected_versions: string[]
	cause: string | null
	fix: CriticalIssueFix | null
	url: string
	date: string
	updated: string
	first_seen: string
}

export interface MinecraftNewsFeed {
	news: MinecraftNewsItem[]
	issues: CriticalIssue[]
	fetched_at: string | null
	offline: boolean
}

const REFRESH_INTERVAL = 30 * 60 * 1000

export const newsKeys = {
	cached: ['minecraft-news', 'cached'] as const,
	fresh: ['minecraft-news', 'fresh'] as const,
}

async function getMinecraftNews(refresh: boolean): Promise<MinecraftNewsFeed> {
	return await invoke<MinecraftNewsFeed>('plugin:utils|get_minecraft_news', { refresh })
}

/** The feed saved on disk, available instantly and without internet. */
export function cachedMinecraftNewsQueryOptions() {
	return queryOptions({
		queryKey: newsKeys.cached,
		queryFn: () => getMinecraftNews(false),
		staleTime: Infinity,
		retry: false,
		refetchOnWindowFocus: false,
		refetchOnReconnect: false,
	})
}

/** Checks the sources for new publications every half hour. */
export function freshMinecraftNewsQueryOptions() {
	return queryOptions({
		queryKey: newsKeys.fresh,
		queryFn: () => getMinecraftNews(true),
		staleTime: REFRESH_INTERVAL,
		refetchInterval: REFRESH_INTERVAL,
		refetchIntervalInBackground: true,
		retry: false,
		refetchOnWindowFocus: false,
		refetchOnReconnect: true,
	})
}
