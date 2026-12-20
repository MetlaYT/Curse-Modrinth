<template>
	<div
		class="curse-modrith-logo inline-flex shrink-0 items-center gap-2 font-extrabold leading-none tracking-tight text-contrast pointer-events-none select-none"
		role="img"
		aria-label="Curse Modrith"
	>
		<span class="logo-mark" aria-hidden="true" />
		<span>Curse Modrith</span>
	</div>
</template>

<style scoped>
.curse-modrith-logo {
	font-family: inherit;
}

.logo-mark {
	display: block;
	flex: none;
	width: 1.45em;
	height: 1.45em;
	background-color: var(--color-brand);
	-webkit-mask: url('../../assets/curse-modrith-icon.png') center / contain no-repeat;
	mask: url('../../assets/curse-modrith-icon.png') center / contain no-repeat;
}
</style>
