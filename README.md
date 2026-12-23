# 26.3-rust-ios — Minecraft Java 26.3 (Horizon) на iOS

<p align="center">
  <img src="docs/media/brand/icon-1024.png" alt="26.3-rust-ios" width="128">
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Minecraft-Java%2026.3-5D9C3F" alt="Minecraft Java 26.3">
  <img src="https://img.shields.io/badge/iOS-15.0%2B-2A2470" alt="iOS 15.0 or later">
  <img src="https://img.shields.io/badge/Language-Rust-orange" alt="Rust">
  <img src="https://img.shields.io/badge/JIT-Not%20required-success" alt="JIT not required">
  <a href="https://github.com/Beb3ix/26.3-rust-ios/actions/workflows/ios-build.yml"><img src="https://github.com/Beb3ix/26.3-rust-ios/actions/workflows/ios-build.yml/badge.svg?branch=main" alt="iOS IPA build"></a>
  <img src="https://img.shields.io/badge/License-MIT-blue" alt="MIT License">
</p>

**26.3-rust-ios** — независимый нативный порт клиентской части [Horizon](https://github.com/horizon-rust/horizon), написанный на **Rust** и адаптированный для запуска **Minecraft: Java Edition 26.3** на iPhone и iPad. Проект собирается под iOS/iPadOS для устройств arm64, использует графический API **Metal** и не требует Java Virtual Machine (JVM) или JIT-компиляции.

> **English summary:** 26.3-rust-ios is an independent native Rust port of the Horizon client for Minecraft: Java Edition 26.3 on iPhone and iPad. It targets arm64 iOS devices, uses Apple Metal, and does not require a Java VM or JIT compilation.

> **Дисклеймер:** проект не является официальным продуктом Minecraft, Mojang, Microsoft или Horizon. Игровые файлы Minecraft не входят в состав приложения. Используйте только игровые ресурсы, на которые у вас есть законное право.

## Возможности

- **Нативный Rust-клиент:** сборка для архитектуры arm64 (aarch64-apple-ios).
- **Графика Metal:** использование графического API Apple Metal на совместимых устройствах.
- **Без JVM и JIT:** клиент компилируется в нативный машинный код; Java VM и JIT-компиляция для его запуска не требуются.
- **Сенсорное управление:** экранные игровые контролы и обработка мультитач-ввода.
- **Ориентация экрана:** поддержка портретной и альбомной ориентации на iPhone; на iPad заявлена альбомная ориентация.
- **Профили сборок:** отдельные конфигурации для запуска и хранения данных.
- **Офлайн-профиль:** возможность использовать локальное имя игрока без обязательного входа в Microsoft Account.
- **Microsoft Account:** дополнительный способ авторизации для сценариев, где требуется учётная запись Microsoft.
- **Загрузка ресурсов по запросу:** игровые ресурсы Minecraft 26.3 загружаются отдельно после создания или выбора сборки.
- **Пакеты модификаций:** импорт и управление совместимыми пакетами формата .hmod.
- **GitHub Actions:** автоматические проверки и сборка неподписанного IPA.

Сейчас поддерживается только **Minecraft: Java Edition 26.3**. Совместимость с другими версиями не заявлена.

## Установка на iPhone и iPad

### 1. Получение IPA

Готовый IPA можно получить из [GitHub Releases](https://github.com/Beb3ix/26.3-rust-ios/releases), если опубликован релиз, либо скачать артефакт из GitHub Actions:

1. Откройте [workflow iOS IPA build](https://github.com/Beb3ix/26.3-rust-ios/actions/workflows/ios-build.yml).
2. Выберите успешный запуск workflow для нужного коммита.
3. На странице запуска найдите раздел **Artifacts**.
4. Скачайте архив **Horizon-Launcher-iOS-unsigned-IPA**.
5. Распакуйте архив. Внутри должен находиться файл Horizon-Launcher-iOS.ipa.

Артефакты GitHub Actions хранятся ограниченное время; срок хранения, заданный workflow, — 14 дней. Для установки выбирайте успешную сборку, соответствующую нужной версии исходного кода.

### 2. Подпись и установка

IPA, собранный GitHub Actions, является **неподписанным**. Перед установкой его необходимо подписать способом, совместимым с вашим устройством и версией iOS.

- **Feather:** импортируйте IPA, выберите доступный сертификат и выполните подпись.
- **ESign:** импортируйте IPA, настройте подпись доступным сертификатом и установите приложение.
- **TrollStore:** применяйте только на устройствах и версиях iOS, которые поддерживаются вашей версией TrollStore.
- **AltStore / SideStore / Sideloadly:** могут использоваться для установки IPA с Apple ID в пределах ограничений выбранного способа установки.

Наличие приложения для подписи само по себе не гарантирует установку: требования к сертификатам, профилям и совместимости зависят от выбранного инструмента и версии iOS. Используйте только доверенные сертификаты и источники.

### 3. Загрузка ресурсов Minecraft 26.3

Игровые ресурсы **не включены** в IPA. Лаунчер может запускаться без предварительно загруженных игровых файлов.

1. Откройте раздел **Builds**.
2. Создайте новую сборку или выберите существующую.
3. Перейдите на вкладку **Home** и нажмите **Play**.
4. Дождитесь загрузки и установки ресурсов Minecraft 26.3.

Первичная загрузка составляет примерно **895 МБ**. Дополнительно потребуется место для распаковки, миров и пользовательских данных. Если загрузка прервалась, повторите запуск через **Play**. Также загрузку можно запустить вручную через **Settings → Install Minecraft 26.3 resources**.

## Сборка из исходного кода

Для локальной сборки потребуется компьютер с **macOS**, установленными **Xcode** и iOS SDK, а также Rust toolchain.

Добавьте целевую платформу Rust:

```bash
rustup target add aarch64-apple-ios
```

Соберите клиент:

```bash
cargo build --release --locked \
  --target aarch64-apple-ios \
  -p horizon-client \
  --bin horizon-client \
  --no-default-features \
  --features audio
```

Эта команда компилирует arm64-клиент. Для получения IPA дополнительно необходимы упаковка приложения, метаданные Info.plist, иконки и подготовка .app-пакета. Эталонный процесс упаковки описан в [workflow iOS IPA build](.github/workflows/ios-build.yml).

GitHub Actions выполняет настроенные проверки, собирает клиент и упаковывает **unsigned IPA**. Успешная CI-сборка подтверждает прохождение соответствующих этапов автоматической сборки, но сама по себе не подтверждает установку, производительность или полноценную работу приложения на физическом iPhone или iPad.

## Системные требования

- **Устройство:** iPhone или iPad с архитектурой arm64 и поддержкой Metal.
- **Операционная система:** iOS/iPadOS 15.0 или новее.
- **Свободное место:** размер загружаемого архива ресурсов (около 895 МБ) плюс дополнительное пространство для распаковки, миров и пользовательских данных.
- **Интернет:** необходим для первоначальной загрузки ресурсов и использования Microsoft sign-in.
- **Установка:** требуется совместимый способ установки и подписи IPA; исключение — устройства и версии системы, поддерживаемые TrollStore.

Фактическая совместимость и производительность зависят от модели устройства и версии iOS/iPadOS. Успешная сборка не заменяет тестирование на реальном устройстве.

## Ограничения и FAQ

**Нужен ли JIT для запуска?**  
Нет. Клиент написан на Rust и компилируется в нативный машинный код. Java VM и JIT-компиляция для запуска этого клиента не требуются.

**Работают ли обычные Java-моды Forge и Fabric?**  
Нет. Модификации в формате .jar, которым необходима JVM или JIT-компиляция, этим нативным клиентом не поддерживаются. Предусмотрена работа с совместимыми пакетами формата .hmod.

**Что делать, если не обнаруживаются LAN-миры?**  
Автоматическое обнаружение локальных игр может зависеть от сетевых разрешений iOS и конфигурации сети. Если автопоиск не срабатывает, попробуйте подключиться напрямую через **Direct Connect**, указав IP-адрес и порт сервера.

## Структура репозитория

- crates/horizon-client — клиент игры, интерфейс лаунчера, профили и загрузчик ресурсов.
- crates/horizon-ios — интеграция с UIKit и системными API iOS.
- crates/horizon-client-input — обработка ввода и сенсорное управление.
- packaging/ios — конфигурация iOS-приложения, метаданные и ресурсы упаковки.
- docs/ — техническая документация и заметки по платформе.
- .github/workflows/ — автоматические проверки и сборка IPA.

## TAD Project

<p align="center">
  <img src="docs/media/tad-project-logo.svg" alt="TAD Project — The Axioma Dev Project" width="420">
</p>

**The Axioma Dev Project (TAD Project)** — объединяющее название независимых разработок и творческих проектов под руководством **Beb3ix**.

### Команда и участники TAD

- [@Beb3ix](https://t.me/Beb3ix) — руководитель проекта
- [@Cassreed](https://t.me/Cassreed)
- [@Rinakuro](https://t.me/Rinakuro)
- [@Ketayashi](https://t.me/Ketayashi)
- [@Qwwsp1ch](https://t.me/Qwwsp1ch)
- [@Kirizumu](https://t.me/Kirizumu)
- [@Futoyaba](https://t.me/Futoyaba)
- [@fuji_koba](https://t.me/fuji_koba)
- [@Hinata_Koba](https://t.me/Hinata_Koba)
- [@N1samoki](https://t.me/N1samoki)
- [@Samotash](https://t.me/Samotash)
- [@Takoyaba](https://t.me/Takoyaba)
- [@Sakomori](https://t.me/Sakomori)
- [@Yominoshi](https://t.me/Yominoshi)
- [@Nisamori](https://t.me/Nisamori)

## Оригинальный проект и лицензия

Проект основан на открытом исходном коде [Horizon](https://github.com/horizon-rust/horizon). Авторы Horizon и сторонних компонентов сохраняют авторские права на свои разработки и соответствующие условия лицензирования.

Код этого репозитория распространяется на условиях лицензии **MIT**. Подробности и сведения о сторонних компонентах приведены в файлах [LICENSE](LICENSE) и [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
