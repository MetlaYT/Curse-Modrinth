<div align="center">
  <img src="icon-assets/Curse%20modrinth%20icon.png" alt="Curse modrinth" width="160">
  <h1>Curse modrinth</h1>
  <p><strong>Лаунчер Minecraft на основе Modrinth App с поддержкой CurseForge</strong></p>

[![Последний релиз](https://img.shields.io/github/v/release/MetlaYT/Curse-Modrinth?style=for-the-badge&label=release&color=ff6b35)](https://github.com/MetlaYT/Curse-Modrinth/releases/latest)
[![Последний коммит](https://img.shields.io/github/last-commit/MetlaYT/Curse-Modrinth/main?style=for-the-badge&label=last%20commit&color=22c55e)](https://github.com/MetlaYT/Curse-Modrinth/commits/main)
[![Лицензия](https://img.shields.io/badge/license-GPL--3.0--only-ff6b35?style=for-the-badge)](COPYING.md)

</div>

<p align="center">
  <img src="icon-assets/preview-color-dark.png" alt="Curse modrinth" width="760">
</p>

## О проекте

**Curse modrinth** — это форк [Modrinth App](https://github.com/modrinth/code) для Minecraft, в котором объединены каталоги **Modrinth** и **CurseForge**. Лаунчер работает на Linux и Windows, поддерживает аккаунты Microsoft и Ely.by и обновляется напрямую из GitHub Releases этого репозитория.

## Возможности

| Возможность | Описание |
| --- | --- |
| **Каталог CurseForge** | Поиск, фильтры и установка модов, модпаков и других проектов работают сразу: API-ключ уже встроен. Подходящий файл и зависимости подбираются автоматически. |
| **Моды CurseForge в сборке** | Лаунчер помнит, откуда скачан проект, показывает автора и значок источника, находит обновления и позволяет сменить версию так же, как для Modrinth. |
| **Две цветовые темы** | Зелёная тема в режиме Modrinth и оранжевая в режиме CurseForge. Переключение — в сайдбаре, логотип подстраивается под активный источник. |
| **Аккаунты Microsoft и Ely.by** | Стандартный OAuth-вход Microsoft и вход в Ely.by по логину и паролю. Можно хранить несколько аккаунтов. |
| **Скины Ely.by** | Скины Ely.by видны в разделе скинов и на аватарках аккаунтов. С аккаунтом Microsoft их можно включить и в самой игре, в сборках на Fabric и Quilt: «Настройки → Поведение → Скины». |
| **Новости Minecraft** | В боковой панели — официальные новости игры и список критических проблем из баг-трекера Mojang и базы уязвимостей NVD. Последние загруженные новости доступны без интернета. |
| **Без рекламы и телеметрии** | Рекламные блоки, предложения Modrinth+, отправка статистики и отчётов об ошибках удалены. |
| **Автообновления** | Лаунчер проверяет обновления на GitHub Releases этого репозитория, а не на официальном сервере Modrinth. |

## Установка

Скачайте подходящий файл со страницы [GitHub Releases](https://github.com/MetlaYT/Curse-Modrinth/releases):

| Платформа | Файлы |
| --- | --- |
| **Windows x64** | `Curse-Modrinth_<версия>_x64-setup.exe` — установщик (NSIS) |
| **Linux x86_64** | `Curse-Modrinth_<версия>_amd64.AppImage`, `Curse-Modrinth_<версия>_amd64.deb` |
| **Arch Linux** | `Curse-Modrinth_<версия>_x86_64.pkg.tar.zst` |

Файлы `*.AppImage.tar.gz`, `*.nsis.zip`, их подписи `.sig` и манифест `updates.json` используются механизмом автообновления лаунчера.

## Ветки

| Ветка | Назначение |
| --- | --- |
| `main` | Основная ветка проекта |
| `windows` | Сборки для Windows |
| `linux` | Сборки для Linux |

Актуальный код находится в `main`: из неё выпускаются релизы. Ветки `windows` и `linux` могут отставать.

## Сборка и релизы

Релизы собираются в GitHub Actions workflow [`curse-modrinth-release.yml`](.github/workflows/curse-modrinth-release.yml) при пуше тега вида `v*` или через ручной запуск `workflow_dispatch` с указанием версии:

```bash
git tag v1.1.0
git push origin v1.1.0
```

Workflow выполняет следующие шаги:

1. Собирает Linux-пакеты AppImage и `.deb` на Ubuntu 22.04 (Java 17, Rust, Node.js и pnpm).
2. Собирает установщик Windows `.exe` (NSIS) на `windows-latest`.
3. Упаковывает Arch Linux пакет `.pkg.tar.zst` на основе `.deb`.
4. Формирует манифест `updates.json`.
5. Публикует установщики, архивы автообновления и `updates.json` в GitHub Release.

## Разработка

Для локальной разработки нужны Node.js (версия из `.nvmrc`), pnpm, Rust (версия из `rust-toolchain.toml`) и Java 17. На Linux также требуются системные библиотеки:

```bash
sudo apt-get install libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev patchelf
```

Запуск приложения в режиме разработки:

```bash
pnpm install --frozen-lockfile
cp packages/app-lib/.env.prod packages/app-lib/.env
pnpm app:dev
```

Основные каталоги:

| Каталог | Назначение |
| --- | --- |
| `apps/app` | Оболочка приложения на Tauri (Rust) |
| `apps/app-frontend` | Пользовательский интерфейс на Vue 3 |
| `packages/app-lib` | Основная библиотека лаунчера: экземпляры, аккаунты, обновления |
| `packages/ui` | Общие компоненты интерфейса |
| `apps/` и `packages/` | Остальные проекты исходного Modrinth Monorepo |

## Основа и лицензии

Проект основан на исходном коде [Modrinth Monorepo](https://github.com/modrinth/code). Пакеты распространяются под своими лицензиями (например, `apps/app` — GPL-3.0-only); условия лицензий и использования брендинга приведены в [COPYING.md](COPYING.md).

Проект не является официальным продуктом Modrinth или CurseForge.

Сообщения об ошибках и предложения можно оставить в [GitHub Issues](https://github.com/MetlaYT/Curse-Modrinth/issues).
