# Curse Modrith

> **Curse Modrith** — это форк [Modrinth App](https://github.com/modrinth/code) с поддержкой каталога **CurseForge**, оранжевой темой для CurseForge, AI-ассистентом, оптимизированным разделом скинов и автообновлением из этого репозитория.

- **Основная ветка:** `main`
- **Ветки для платформ:** `windows` и `linux`
- **Обновления лаунчера:** [GitHub Releases](https://github.com/MetlaYT/Curse-Modrith/releases) этого репозитория, а не официальный сервер Modrinth
- **CurseForge:** каталог, поиск, фильтры и установка работают сразу, без настройки — API-ключ уже встроен; свой ключ можно указать в настройках при желании
- **Темы:** зелёная для Modrinth и оранжевая для CurseForge, переключение в сайдбаре
- **Вход в Minecraft:** OAuth-вход Microsoft и аккаунты Ely.by (вход по логину/паролю, несколько аккаунтов, показ скинов Ely.by для лицензионных игроков)
- **Без рекламы:** рекламные блоки и предложения Modrinth+ удалены
- **Windows и Linux:** установщик Windows (NSIS `.exe`) и сборки Linux (AppImage, `.deb`) собираются автоматически
- **Основа:** исходный код Modrinth Monorepo; условия лицензий и брендинга см. в [COPYING.md](COPYING.md)

Проект не является официальным продуктом Modrinth или CurseForge.

## Как выходят обновления

Релиз собирается автоматически при пуше тега вида `v1.0.0`:

```bash
git tag v1.0.0
git push origin v1.0.0
```

После сборки Windows- и Linux-версий в GitHub Releases публикуются установщики и файл `updates.json`, который лаунчер использует для автообновления.

---

<picture>
	<source media="(prefers-color-scheme: light)" srcset=".github/assets/monorepo_cover_light.png">
	<img alt="Modrinth Monorepo Cover" src=".github/assets/monorepo_cover.png">
</picture>

![Issues](https://img.shields.io/github/issues-raw/Modrinth/code?color=c78aff&label=issues&style=for-the-badge)
![Pull Requests](https://img.shields.io/github/issues-pr-raw/Modrinth/code?color=c78aff&label=PRs&style=for-the-badge)
![Contributors](https://img.shields.io/github/contributors/Modrinth/code?color=c78aff&label=contributors&style=for-the-badge)
![Lines of Code](https://img.shields.io/endpoint?url=https://loctopus.creeperkatze.dev/github/modrinth/code/badge?style=flat&logoColor=white&color=c78aff&style=for-the-badge)
![Commit Activity](https://img.shields.io/github/commit-activity/m/Modrinth/code?color=c78aff&label=commits&style=for-the-badge)
![Last Commit](https://img.shields.io/github/last-commit/Modrinth/code?color=c78aff&label=last%20commit&style=for-the-badge)

## Modrinth Monorepo

Welcome to the Modrinth Monorepo, the primary codebase for the Modrinth website, app, API and documentation. It contains ![Lines of code](https://img.shields.io/endpoint?url=https://loctopus.creeperkatze.dev/github/modrinth/code/badge%3Fformat%3Dhuman&logoColor=white&color=black&label=) lines of code and has ![Contributors](https://img.shields.io/github/contributors/Modrinth/code?color=black&label=) contributors!

If you're not a developer and you've stumbled upon this repository, you can access the web interface on the [Modrinth website](https://modrinth.com) and download the latest release of the app [here](https://modrinth.com/app).

## Development

This repository contains several projects. For detailed development information, please refer to their respective guides:

| Project       | Directory              | Guide                                                     |
| ------------- | ---------------------- | --------------------------------------------------------- |
| Website       | `apps/frontend`        | [Guide](https://docs.modrinth.com/contributing/knossos/)  |
| App           | `apps/app`             | [Guide](https://docs.modrinth.com/contributing/theseus/)  |
| API           | `apps/labrinth`        | [Guide](https://docs.modrinth.com/contributing/labrinth/) |
| Documentation | `apps/docs`            | [Guide](https://docs.modrinth.com/contributing/docs/)     |

Shared libraries live in `packages/`.

## Contributing

We welcome contributions! Before submitting any contributions, please read our [contributing guidelines](https://docs.modrinth.com/contributing/getting-started/).

If you plan to fork this repository for your own purposes, please review our [copying guidelines](COPYING.md).

## Security

If you discover a security vulnerability within our codebase, please follow our [responsible disclosure guidelines](https://modrinth.com/legal/security).

## Support

If you need help with the Modrinth web interface or app, please visit our [support page](https://support.modrinth.com). For general inquiries, you can also join our [Discord server](https://discord.modrinth.com).

## License

All packages in this repository are licensed under their respective licenses. See the [copying guidelines](COPYING.md) for details, including restrictions on Modrinth branding.
