# SCPulse — Сводный аудит бэкенда и архитектуры (`BACKEND_AUDIT.md`)

**Дата:** 2026-12-13  
**Ревизия:** `7dfec0d` (`main`)  
**Охват:** весь workspace (`scpulse-core`, `scpulse-sc`, `scpulse-audio`, `scpulse-os`, `scpulse-ui`, `scpulse-app` — 30 `.rs` файлов, ~12 124 LOC, 7 `Cargo.toml`, `.github/workflows/{ci,release}.yml`).  
**Источники:** объединённые и дедуплицированные результаты аудитов Deslop, Structural, Cynical Architecture, Rust Code Doctor (`cargo check`/`clippy`/`fmt`/`test`/`tree` + 24 детектора) и Security.  
**Базовое состояние:**
- `cargo test --workspace --quiet` — проходит (`0 failed`, 15 unit-тестов на 290 функций).
- `cargo clippy --workspace --all-targets` — **падает** на `scpulse-ui` (10 deny-ошибок `clippy::eq_op` в `theme.rs`) + 9 предупреждений по workspace + 1 `unused_dependencies` (`keyring` в `scpulse-core`).
- `cargo fmt --check` — не проходят 20 из 30 `.rs` файлов.
- `cargo audit` / `cargo deny` — не установлены локально и не подключены в CI.

---

## Сводка по приоритетам

| Приоритет | Кол-во | Фокус |
|---|---:|---|
| **P0 — Critical** | 5 | RCE в CI, Windows Command Injection, потеря настроек (split-brain), порча аудиокэша, сломанный `clippy` |
| **P1 — High** | 9 | Безопасность OAuth/CDP/CAPTCHA/токенов, блокировка `CoreController`, затирание плейлистов, баг 429, утечка Win32 `HKEY`, рассинхрон `ProjectDirs` |
| **P2 — Medium** | 7 | Границы слоёв (`scpulse-ui` ↔ бэкенд), типизация событий, декомпозиция god-файлов, аудио-воркер/декодер, `unsafe` и надёжность IPC/DB |
| **P3 — Low** | 4 | `[workspace.lints]`, чистка зависимостей, мёртвый код, мелкое дублирование, тестовая сетка |

---

## P0 — Critical (исправлять в первую очередь)

### P0.1. RCE на self-hosted CI-раннере при `pull_request` с беспарольным `sudo -n` — `[x] Исправлено (подтверждено)`
- **Ось:** Security (OWASP A03 — Supply Chain / CI RCE)
- **Файлы:** `.github/workflows/ci.yml:7-8, 21, 32-36`
- **Проблема:** `on: pull_request` выполняется на `[self-hosted, linux]`, где доступен `sudo -n` и запускаются `cargo check` / `cargo test` (компиляция и исполнение произвольного кода `build.rs` и тестов из PR). В публичном репозитории любой внешний PR получает произвольное выполнение кода на хосте раннера.
- **Исправление:** Перевести `ci.yml` на GitHub-hosted `ubuntu-latest` (оставив `self-hosted` только в `release.yml` на защищённой ветке `main` / тегах `v*`); закрепить `actions/checkout` и `softprops/action-gh-release` по полным commit SHA.

### P0.2. Windows OS Command Injection при открытии URL через `cmd /C start` — `[x] Исправлено (подтверждено)`
- **Ось:** Security (OWASP A05 — Injection) + Architecture (дублирование вне `scpulse-os`)
- **Файлы:** `crates/scpulse-ui/src/lib.rs:1126-1147`, `crates/scpulse-sc/src/webview_auth.rs:129-154`
- **Проблема:** `Command::new("cmd").args(["/C", "start", "", url])` передаёт непроверенный URL (включая `track.permalink_url` из внешнего API) в `cmd.exe` без проверки схемы и экранирования метасимволов (`&`, `|`, `^`, `%`). Реализация к тому же скопирована в два не-ОС крейта.
- **Исправление:** Вынести единую функцию `open_url_in_system_browser(url: &str)` в `scpulse-os` (или `scpulse-core`), строго валидировать `url::Url::parse(url)` на схемы `https`/`http`, на Windows заменить `cmd /C start` на прямой Win32-вызов `ShellExecuteW`, а из UI вызывать через `PlayerCommand::OpenExternalUrl`.

### P0.3. Split-brain владение `AppConfig` / `LocalDb` с тихой потерей настроек — `[x] Исправлено (подтверждено)`
- **Ось:** Correctness + Architecture (Invalid Split Ownership)
- **Файлы:** `crates/scpulse-ui/src/lib.rs:152-153, 888-953`, `crates/scpulse-app/src/controller.rs:38-39, 419, 426, 535-539, 646, 846`, `crates/scpulse-os/src/lib.rs:84`
- **Проблема:** `ScPulseUi` и `CoreController` держат независимые копии `AppConfig` и оба перезаписывают весь JSON-блоб в `redb`. Изменение громкости или `client_id` в контроллере затирает настройки UI (`proxy_url`, `osd_corner`, `discord_rpc_enabled`), а сохранение в UI не обновляет `CoreController` и `scpulse-os` в рантайме (и затирает громкость). Костыль в `controller.rs:535-539` перечитывает только 3 поля при старте трека.
- **Исправление:** Убрать `db: LocalDb` из `GuiLaunchArgs` и `ScPulseUi`, удалить 8 прямых `save_config` в UI и частичный reload в `controller.rs:535-539`. Сделать `CoreController` единственным владельцем `AppConfig` через `PlayerCommand::UpdateConfig` → `CoreEvent::ConfigUpdated(AppConfig)`.

### P0.4. Порча офлайн-аудиокэша и утечка `.tmp` файлов на Windows — `[x] Исправлено (подтверждено)`
- **Ось:** Correctness (Data Integrity) + Architecture
- **Файлы:** `crates/scpulse-audio/src/hls.rs:198-251, 288-315`
- **Проблема:** `cleanup_temp_cache` вызывает `std::fs::remove_file(&t.tmp_path)` пока `cache_file: tokio::fs::File` ещё открыт (на Windows это всегда падает с sharing violation и глотается `let _ =`); ранние `?` при сетевых ошибках вообще пропускают очистку; `let _ = f.write_all(&data).await` глотает ошибки диска, но в конце всё равно вызывает `commit_temp`, сохраняя битый/усечённый файл в кэш.
- **Исправление:** Объединить логику в один RAII-хелпер `TempCacheWriter`, который фиксирует флаг ошибки записи (отменяя коммит), явно закрывает `File` перед удалением и удаляет `.tmp` в `Drop`, если не вызван `commit()`.

### P0.5. Сломанная сборка `cargo clippy --workspace` (10 ошибок `clippy::eq_op`) — `[x] Исправлено (подтверждено)`
- **Ось:** Correctness / Quality Gate
- **Файлы:** `crates/scpulse-ui/src/theme.rs:14-20, 29-30, 502, 720`
- **Проблема:** Выражения `255.0 / 255.0` вызывают deny-by-default ошибку `clippy::eq_op`, блокируя `cargo clippy --workspace`.
- **Исправление:** Заменить на `1.0` или ввести `const fn rgb(r: u8, g: u8, b: u8) -> Color` / `rgba(...)`.

---

## P1 — High (критичные баги, безопасность и стабильность)

### P1.1. Уязвимость `--remote-allow-origins=*` на локальном CDP-порту авторизации — `[x] Исправлено (подтверждено)`
- **Ось:** Security (OWASP A02 — Cross-Origin WebSocket Hijacking)
- **Файлы:** `crates/scpulse-sc/src/webview_auth.rs:61-62`
- **Проблема:** Во время входа (до 5 минут) открытый локальный CDP-порт разрешает WebSocket-подключения с любого `Origin`, позволяя сторонней вкладке браузера украсть `oauth_token` через `Network.getAllCookies`. Встроенный TCP-клиент `cdp_single_command` не шлёт заголовок `Origin` и не нуждается в этом флаге.
- **Исправление:** Удалить `.arg("--remote-allow-origins=*")`.

### P1.2. Небезопасный локальный сервер DataDome CAPTCHA + обрыв TCP POST — `[x] Исправлено (подтверждено)`
- **Ось:** Security (OWASP A05 / A08) + Correctness
- **Файлы:** `crates/scpulse-sc/src/webview_auth.rs:333-386`, `crates/scpulse-sc/src/client.rs:472-477`
- **Проблема:**
  1. `captcha_url` из 403 JSON не проверяется на `https://` и домен `*.captcha-delivery.com` (экранируются только `&` и `"`, а при сбое парсинга подставляется `"https://soundcloud.com"`, который блокируется `X-Frame-Options` и вешает окно на 180с).
  2. `window.addEventListener("message", ...)` не проверяет `ev.origin`, а `POST /done` не требует одноразового токена.
  3. Сервер читает запрос за один `stream.read(&mut buf)` — при разбиении заголовков и тела `POST /done` на два TCP-пакета кука `datadome` молча теряется.
- **Исправление:** Валидировать `captcha_url` (`https` + `*.captcha-delivery.com`, иначе `ApiStatus`), полностью экранировать HTML, сверять `ev.origin`, добавить случайный per-session токен на `POST /done` и дочитывать тело по `Content-Length`.

### P1.3. Отправка `Authorization: OAuth` без проверки схемы и хоста — `[x] Исправлено (подтверждено)`
- **Ось:** Security (OWASP A07 / A10 — Credential Leak / SSRF)
- **Файлы:** `crates/scpulse-sc/src/client.rs:176-190, 254, 519`
- **Проблема:** `api_get_json_inner` безусловно добавляет `Authorization: OAuth {token}` к любому URL, включая `page.next_href` и `transcoding.url`, без проверки `https://` и домена SoundCloud.
- **Исправление:** Перед установкой заголовка `AUTHORIZATION` проверять `parsed.scheme() == "https"` и `host_str()` в `["api-v2.soundcloud.com", "api.soundcloud.com"]`.

### P1.4. TOCTOU прав доступа при сохранении `oauth_token` на Unix — `[x] Исправлено (подтверждено)`
- **Ось:** Security (OWASP A04 / A07)
- **Файлы:** `crates/scpulse-core/src/credentials.rs:49-54`
- **Проблема:** `std::fs::write` создаёт файл с дефолтным umask (`0644`) до вызова `set_permissions(0o600)`, а ошибка `set_permissions` глотается `let _ =`.
- **Исправление:** Создавать файл атомарно через `OpenOptions::new().write(true).create(true).truncate(true).mode(0o600)` и пробрасывать ошибку.

### P1.5. Блокировка `CoreController::run_loop` на долгих/интерактивных операциях — `[x] Исправлено (подтверждено)`
- **Ось:** Correctness + Architecture (Orchestrator Gravity)
- **Файлы:** `crates/scpulse-app/src/controller.rs:130-163, 294-353, 370-416, 602-605, 787-840`
- **Проблема:** WebView-логин (до 5 мин), окно CAPTCHA (до 3 мин), синхронизация 2 000 треков, поиск и рекурсивный `sleep(350ms)` + `Box::pin(self.start_current_track())` выполняются прямо внутри `handle_command`. Всё это время пауза, переключение треков, громкость, хоткеи, `Shutdown` и автопереход полностью заморожены.
- **Исправление:** Вынести долгие сетевые/WebView/CAPTCHA задачи в `tokio::spawn` с возвратом результата во внутренний канал контроллера; убрать рекурсивный `Box::pin` + `sleep`.

### P1.6. Проглоченные ошибки `get_user_playlists` стирают кэш плейлистов и вешают CLI — `[x] Исправлено (подтверждено)`
- **Ось:** Correctness
- **Файлы:** `crates/scpulse-sc/src/client.rs:272-293`, `crates/scpulse-app/src/controller.rs:818-839`, `crates/scpulse-app/src/main.rs:122-188`
- **Проблема:** `get_user_playlists` оборачивает оба API-запроса в `if let Ok(...)` и возвращает `Ok(vec![])` при сетевой ошибке/401, после чего `controller.rs:830` перезаписывает локальную БД пустым списком. А в `sync_account` пропуск ошибки оставляет CLI-команды `login`/`token`/`sync` в вечном ожидании `CoreEvent::PlaylistsUpdated`.
- **Исправление:** Логировать `warn!` и возвращать `Err` при сбое `get_user_playlists` (пробрасывая `Unauthorized`); в `sync_account` всегда эмитить `CoreEvent::Error` или явный `CoreEvent::SyncFinished`.

### P1.7. Инвертированный обход HTTP 429 (`try_oauth_first`) и маскирование `401 Unauthorized` — `[x] Исправлено (подтверждено)`
- **Ось:** Correctness
- **Файлы:** `crates/scpulse-sc/src/client.rs:195-205, 515-522`
- **Проблема:** На `client.rs:517` условие `transcoding.quality == "hq" || self.has_oauth_token().await` противоречит комментарию: для авторизованного пользователя OAuth используется всегда, даже для не-HQ треков (ломая обход OAuth 429). На `client.rs:199` провал `refresh_client_id().await?` при реальном 401 возвращает `ClientIdNotFound`/`Http` вместо `ScError::Unauthorized`.
- **Исправление:** Заменить `||` на `&&` на строке 517; при ошибке `refresh_client_id()` логировать `warn!` и возвращать `Err(ScError::Unauthorized(status.as_u16()))`.

### P1.8. Утечка Win32 `HKEY` и проглоченная ошибка удаления автозапуска — `[x] Исправлено (подтверждено)`
- **Ось:** Correctness / Resource Leak
- **Файлы:** `crates/scpulse-os/src/autostart.rs:41-42, 62-71`
- **Проблема:** Ранний `?` на `std::env::current_exe()` выходит до `RegCloseKey(hkey)`. При удалении используется магическое `2` вместо `ERROR_FILE_NOT_FOUND`, а остальные ошибки `RegDeleteValueW` возвращают `Ok(())`.
- **Исправление:** Вызывать `current_exe()` до `RegOpenKeyExW`, сравнивать с `ERROR_FILE_NOT_FOUND` и возвращать `Err` на прочих кодах.

### P1.9. Разные qualifier'ы `ProjectDirs::from` (`"com"` vs `"io"`) — `[x] Исправлено (подтверждено)`
- **Ось:** Correctness / Architecture (Duplicate Truth)
- **Файлы:** `crates/scpulse-core/src/db.rs:26`, `crates/scpulse-core/src/credentials.rs:20`
- **Проблема:** БД открывается с `ProjectDirs::from("com", "SCPulse", "SCPulse")`, а файл токена — с `"io"` (плюс fallback на `HOME`, которого нет в `db.rs`).
- **Исправление:** Вынести единый `scpulse_core::app_data_dir()` и использовать в обоих модулях.

---

## P2 — Medium (архитектура, производительность, надёжность и `unsafe`)

### P2.1. Разгрузка `scpulse-ui` от сетевого, парсингового и теневого доменного кода — `[x] Исправлено (подтверждено)`: парсеры/модели → `scpulse-core::lyrics`, HTTP → `scpulse-sc::media`, `reqwest`/`serde`/`serde_json`/`url` убраны из `scpulse-ui`, `db` убран из UI, добавлен `CoreEvent::QueueUpdated` (UI больше не угадывает очередь), лимит истории общий (`MAX_HISTORY_ENTRIES`). Остаточное: отдельный media-клиент с тем же прокси-URL, а не общий `reqwest::Client`
- **Ось:** Architecture (Layer Separation)
- **Файлы:** `crates/scpulse-ui/Cargo.toml:13-16`, `crates/scpulse-ui/src/media.rs:1-303`, `crates/scpulse-ui/src/lib.rs:175, 966-974, 1012-1033`
- **Проблема:** `scpulse-ui` держит отдельный `reqwest::Client`, реализует LRCLIB API и парсинг SoundCloud waveform JSON (только 1 из 303 строк `media.rs` касается `iced`), а также вручную ведёт тени `active_queue` (рассинхронизируется при Track Station / `ResolveUrl`) и `history_tracks` (дублируя лимит `200`).
- **Исправление:** Перенести чистые модели/парсеры (`LyricLine`, `LyricsState`, `parse_lrc`, `normalize_track_query`, `downsample_waveform`) в `scpulse-core`, сетевые запросы — в `scpulse-sc` (на общем прокси-клиенте), эмитить `CoreEvent::QueueUpdated` из `CoreController` и удалить `reqwest`/`serde`/`serde_json`/`url` из `scpulse-ui/Cargo.toml`.

### P2.2. Типизированные события вместо строкового протокола ошибок — `[x] Исправлено (подтверждено)`: `AuthExpired`, `Notice`, `BannerAction` вместо поиска подстрок; русские строки `WebViewAuthError` вынесены в `controller::describe_webview_error`, `scpulse-sc` языково-нейтрален
- **Ось:** Architecture + Readability
- **Файлы:** `crates/scpulse-ui/src/views.rs:338-347`, `crates/scpulse-app/src/controller.rs:309-311`, `crates/scpulse-sc/src/webview_auth.rs:14-23`
- **Проблема:** `views.rs` решает, какие кнопки показать на баннере, по подстрокам `"401"`, `"expired"`, `"антибот"`, `"CAPTCHA"`, а `controller.rs:309` шлёт сообщение об успехе через `CoreEvent::Error`. Русские UI-строки зашиты в `scpulse-sc`.
- **Исправление:** Ввести типизированные события (`AuthExpired`, `CaptchaRequired`, `Notice { kind, text }`), убрать строковый парсинг из `views.rs` и локализацию из `scpulse-sc`.

### P2.3. Декомпозиция god-файлов и разрыв внутренних циклов — `[x] Исправлено частично`: `views/` (10 модулей), `update.rs`, `controller/{mod,playback,likes,sync}`, `cli.rs`, generic `widgets.rs`. Не сделано (осознанно, высокий риск/низкая отдача): группировка 44 полей `ScPulseUi` и 59 вариантов `Message`, дедупликация scrubber/транспортных кнопок, разделение `auth`/`settings` в контроллере
- **Ось:** Architecture + Readability
- **Файлы:** `crates/scpulse-ui/src/views.rs` (2 657 LOC), `crates/scpulse-ui/src/lib.rs` (1 375 LOC), `crates/scpulse-app/src/controller.rs` (876 LOC), `crates/scpulse-app/src/main.rs` (439 LOC), `crates/scpulse-ui/src/widgets.rs:2`
- **Проблема:** Файлы UI кратно превышают порог 1 000 строк (`ScPulseUi` — 44 поля, 37 `pub(crate)`; `Message` — 59 плоских вариантов; `update()` — 532 строки), `widgets.rs` циклично зависит от `crate::Message` (хотя виджеты не шлют сообщений), `views.rs` дублирует waveform-скраббер и транспортные кнопки, а `controller.rs` (CC=30) и `main.rs` смешивают по 6–8 подсистем.
- **Исправление:** Разбить `views.rs` на `views/{mod,sidebar,home,track_list,playlists,right_panel,fullscreen,settings,player_bar}.rs`; сгруппировать поля `ScPulseUi` и `Message`; сделать `widgets.rs` обобщённым `Element<'a, M>`; разделить `controller.rs` (`playback`, `sync`, `auth`, `settings`) и вынести CLI из `main.rs` в `cli.rs`.

### P2.4. Консолидация аудио-движка и оптимизация hot-loop декодера — `[x] Исправлено (подтверждено)`: `WorkerState`, `from_media_source`, переиспользуемый `SampleBuffer`, warn-логи, HLS seek, cancel в retry
- **Ось:** Performance + Correctness + Readability
- **Файлы:** `crates/scpulse-audio/src/engine.rs:142-420` (CC=35), `crates/scpulse-audio/src/decoder.rs:45-312`, `crates/scpulse-audio/src/hls.rs:176-188, 253-271`
- **Проблема:**
  - В `engine.rs` остановка `active_cancel`/`active_sink` скопирована 6 раз (и `SetOutputDevice` на строке 263 забыл выставить `active_cancel = true`), а создание `Sink` скопировано 4 раза с разной обработкой ошибок.
  - В `decoder.rs:290-295` на каждый декодированный пакет (~43 раза/сек) выделяется новый `SampleBuffer::<f32>` с двойным копированием; `try_new` и `try_new_local_file` дублируют ~75 строк; ошибки декодирования молча выставляют `finished_flag = true` без `warn!`; в `skip_initial_ms` и `hls.rs:176-188` есть off-by-one по времени; `fetch_segment_with_retry` игнорирует `cancel_flag` во время `sleep`.
- **Исправление:** Выделить `WorkerState::{stop_active, attach_sink}` в `engine.rs`; в `decoder.rs` объединить инициализацию в `from_media_source`, хранить переиспользуемый `Option<SampleBuffer<f32>>` на структуре, логировать не-EOF ошибки, починить `skip_initial_ms` и HLS seek + передавать `cancel_flag` в `fetch_segment_with_retry`.

### P2.5. Упрощение кросс-крейтовой шины, сигналов и холодного старта — `[x] Исправлено частично`: `UiWindowCommand` в core, мост удалён, один `event_rx`, `Box<PlayerSnapshot>`, фильтр событий, `Notify` вместо поллинга, двойная загрузка БД убрана; `AccountSynced` не боксировался
- **Ось:** Architecture + Performance
- **Файлы:** `crates/scpulse-core/src/events.rs:85`, `crates/scpulse-app/src/main.rs:44-69`, `crates/scpulse-app/src/controller.rs:61-74, 130-163`, `crates/scpulse-os/src/lib.rs:15-20, 83-89, 189-195, 361-367`
- **Проблема:**
  - `UiSignal` (`scpulse-os`) и `UiWindowCommand` (`scpulse-ui`) — два идентичных enum'а с лишней задачей-мостом `tokio::spawn` в `main.rs:56-69`.
  - `spawn_os_integrations` требует два `broadcast::Receiver<CoreEvent>` (`discord_rx` лишний).
  - `CoreEvent` весит ≥320 байт (`clippy::large_enum_variant`), а Win32-мост будит `PostMessageW` на все 13 вариантов вместо 3 релевантных.
  - Гонка стартового broadcast'а (`controller.rs:131-147`), двойная загрузка `LocalDb` + `AudioDiskCache::new` при старте GUI (`main.rs:44-51` и `controller.rs:61-74`), постоянный 4 Гц поллинг `track_finished` даже на паузе.
- **Исправление:** Перенести один `UiWindowCommand` в `scpulse-core` и удалить мост; принимать один `event_rx` в `spawn_os_integrations`; забоксировать крупные варианты `CoreEvent`; фильтровать события в `scpulse-os` до `PostMessageW`; заменить 4 Гц поллинг на `Arc<tokio::sync::Notify>`; убрать стартовый broadcast и двойную загрузку БД.

### P2.6. Надёжность локальных протоколов, БД, Discord IPC и фоновых потоков — `[x] Исправлено (подтверждено)`: лимит WS 16 MiB + проверка 101, async `xdg-settings`, temp-профиль 0700, `#[serde(default)]`, warn в `LocalDb`, cooldown Discord, логирование spawn
- **Ось:** Security + Correctness + Performance
- **Файлы:** `crates/scpulse-sc/src/webview_auth.rs:49-51, 188-191, 405-407, 555-645`, `crates/scpulse-core/src/db.rs:60-218`, `crates/scpulse-core/src/config.rs:34-70`, `crates/scpulse-os/src/discord.rs:98, 125-173, 233, 247`, `crates/scpulse-os/src/lib.rs:181-183`
- **Проблема:**
  - `read_unmasked_ws_frame` (`webview_auth.rs:622-633`) аллоцирует `vec![0u8; payload_len]` без верхнего лимита (OOM DoS) и не проверяет HTTP `101` / opcode; `xdg-settings` вызывается синхронно в async-контексте; `temp_profile` создаётся в `/tmp` с предсказуемым именем и дефолтным umask (даже при `browser_bin == None`).
  - `LocalDb` молча глотает ошибки чтения/JSON, а `AppConfig` без struct-level `#[serde(default)]` сбрасывается целиком при добавлении поля.
  - `discord.rs` на Unix при выключенном Discord синхронно перебирает 50–100+ сокетов без cooldown, глотает ошибки `read_ipc_frame`, а провалы `thread::Builder::spawn` в `discord.rs:98` и `scpulse-os/src/lib.rs:181` глотаются `.ok()`.
- **Исправление:** Ограничить `payload_len` (16 MiB) + проверить `101`; перевести `xdg-settings` на `tokio::process::Command`; создавать temp-профили с правами `0700` только при запуске Chromium; добавить `#[serde(default)]` на `AppConfig`/`HotkeyConfig` и `warn!` в `LocalDb`; добавить cooldown (10с) + сброс `pipe = None` при ошибке чтения в `discord.rs`; логировать ошибки `thread::Builder::spawn`.

### P2.7. Гигиена `unsafe`, unchecked-вычитаний и продакшн-`.unwrap()` — `[x] Исправлено (подтверждено)`: `# Safety` у всех `unsafe fn`, `// SAFETY:` у блоков и `zeroed()` (`clippy::undocumented_unsafe_blocks` = warn, чисто на Linux и `x86_64-pc-windows-gnu`), `.unwrap()` и `len() - 1` заменены
- **Ось:** Correctness / Safety
- **Файлы:** `crates/scpulse-os/src/{autostart,hotkeys,lib,osd,tray}.rs`, `crates/scpulse-ui/src/views.rs:847-850`, `crates/scpulse-app/src/controller.rs:194, 260`, `crates/scpulse-ui/src/lib.rs:682`, `crates/scpulse-ui/src/widgets.rs:262`
- **Проблема:** 15 `unsafe` блоков / `pub unsafe fn` без `// SAFETY:` / `# Safety`, 6 вызовов `std::mem::zeroed()`, 4× `.unwrap()` в продакшн-рендеринге сетки 2×2 (`views.rs:847-850`), 4 unchecked `.len() - 1`.
- **Исправление:** Задокументировать инварианты всех `unsafe`, заменить `std::mem::zeroed()` на `Default`/`MaybeUninit` где возможно, заменить `.unwrap()` в `views.rs:847-850` на `[Element; 4]` и `.len() - 1` на `saturating_sub(1)` / `checked_sub(1)`.

---

## P3 — Low (гигиена зависимостей, мёртвый код, полировка и ratchet)

### P3.1. Чистка зависимостей и включение `[workspace.lints]` — `[x] Исправлено (подтверждено)`: `keyring` windows-only, лишние `serde`/`symphonia-*` features убраны, `[workspace.lints.clippy]` (+`[lints] workspace = true` во всех крейтах), `rust-version = "1.87"`, в CI `clippy -D warnings` и `cargo audit`
- **Файлы:** `Cargo.toml:41`, `crates/scpulse-core/Cargo.toml:14`, `crates/scpulse-os/Cargo.toml:10`, `crates/scpulse-ui/Cargo.toml:15`, `.github/workflows/ci.yml`
- **Действия:**
  - Перенести `keyring` под `[target.'cfg(windows)'.dependencies]` в `scpulse-core/Cargo.toml`.
  - Удалить неиспользуемые `serde` (`scpulse-os/Cargo.toml`), `serde_json` (`scpulse-ui/Cargo.toml`) и `symphonia-*` фичи у `rodio` (`Cargo.toml:41`).
  - Добавить `[workspace.lints.clippy]` (`unwrap_used = "warn"`, `undocumented_unsafe_blocks = "warn"`, `large_enum_variant = "warn"`, `unused_crate_dependencies = "warn"`), `rust-version` в `[workspace.package]` и шаг `cargo audit` + `cargo clippy --workspace --all-targets -- -D warnings` в `ci.yml`.

### P3.2. Удаление подтверждённого мёртвого кода и сужение `pub`-поверхности — `[x] Исправлено (подтверждено)`: удалены `PlayTrack`, `buffered_ms`, `queue_len`, `ShowOsdToast::artwork_url`, `Serialize/Deserialize` в `events.rs`, `AudioError::Decode`, `AudioDiskCache::dir()`, `StreamFeedItem::item_type`, `select_best_transcoding`, 10 write-only полей моделей (`urn`, `artist_id`, `genre`, `streamable`, `playback_count`, `likes_count`, `is_legacy_transcoding`, `is_album`, `avatar_url`, `playlists_count`) и raw-аналоги; внутренние `pub mod` в `scpulse-sc`/`scpulse-audio` сделаны приватными. Ложные: `start_ms`, `close_browser_over_cdp`, `OsIntegrationGuard::shutdown` реально используются
- **Файлы:** `scpulse-core/src/{events,models}.rs`, `scpulse-sc/src/{lib,client,api_types}.rs`, `scpulse-audio/src/{lib,cache,engine,hls}.rs`, `scpulse-os/src/lib.rs`
- **Действия:** Удалить `PlayerCommand::PlayTrack`, write-only `buffered_ms` (включая `u64::MAX / 2`), `PlayerSnapshot::queue_len`, `ShowOsdToast::artwork_url` + `Track::artwork_small()`, `Serialize`/`Deserialize` в `events.rs`, `AudioError::Decode`, `WorkerMsg::PlayStream::start_ms`, `AudioDiskCache::dir()`, `select_best_transcoding`, мёртвый паттерн `"client_id,"` (`client.rs:627`), `StreamFeedItem::item_type`, `OsIntegrationGuard::shutdown()`, `close_browser_over_cdp`, 13 неиспользуемых полей в `models.rs`; перевести внутренние `pub mod` в приватные `mod`.

### P3.3. Устранение оставшегося дублирования, мелких UX/sec-недочётов и форматирования — `[x] Исправлено (подтверждено)`: единый `to_wide`, `TempChromiumWindow` + общая таблица Linux-браузеров, одна 32×32 иконка (`scpulse-core::icon`, `include!` в `build.rs`), `.secure(true)`, `scpulse token` через stdin/`SCPULSE_OAUTH_TOKEN`, `proxy`/`help` без `CoreController`, `apply_local_like_state(track, liked)`, LRU по `mtime`, clippy-варнинги и `cargo fmt --all`
- **Файлы:** `scpulse-os/src/{lib,autostart,osd,tray}.rs`, `scpulse-sc/src/webview_auth.rs`, `scpulse-app/src/{main,controller}.rs`, `scpulse-ui/src/views.rs:2153`, `scpulse-audio/src/cache.rs:30-40`
- **Действия:**
  - Вынести один `pub(crate) fn to_wide` в `scpulse-os/src/lib.rs` (вместо 4 копий).
  - Вынести `TempChromiumWindow` и единую таблицу Linux-браузеров в `webview_auth.rs` (устранив рассинхрон `helium`).
  - Унифицировать 32×32 иконку (сейчас 3 копии с разными цветами в `build.rs`, `tray.rs`, `scpulse-ui/src/lib.rs`).
  - Добавить `.secure(true)` на поле ввода `oauth_token` в `views.rs:2153`; поддержать `stdin`/`SCPULSE_OAUTH_TOKEN` для `scpulse token`.
  - Не запускать `CoreController::spawn` для CLI-команд `proxy` и `help` (`main.rs:107-115`); сократить сигнатуру `apply_local_like_state` до `(track: Track, target_liked: bool)` (`controller.rs:742`).
  - Починить оставшиеся clippy-варнинги (`decoder.rs:330`, `hls.rs:96,152,340`, `db.rs:261`, `client.rs:589`, `scpulse-ui/src/lib.rs:980`, `widgets.rs:233`).
  - Привести `AudioDiskCache` к реальному LRU (обновлять `mtime` при `lookup`) или переименовать в FIFO.
  - Выполнить `cargo fmt --all` отдельным коммитом без функциональных изменений.

### P3.4. Тестовая сетка безопасности (Characterization Tests) — `[x] Исправлено (подтверждено)`: тесты на `TempCacheWriter`, OAuth-хосты, `try_oauth_first`, URL капчи, `validate_external_url`, `lyrics`
- **Файлы:** `crates/scpulse-app/src/controller.rs`, `crates/scpulse-audio/src/hls.rs`, `crates/scpulse-sc/src/client.rs`
- **Действия:** Добавить unit-тесты на критические сценарии перед рефакторингом: сохранение/чтение `AppConfig`, отказ записи и drop-очистка `TempCacheWriter`, выбор `try_oauth_first` + ошибка `get_user_playlists`, валидация URL для `Authorization: OAuth` и `open_url_in_system_browser`.

---

## Исключённые (ложные и дублирующиеся) замечания

Следующие сигналы из автоматических сканеров и промежуточных проходов были проверены вручную и **исключены**:
1. **`ai_scaffolding::ignored_parameter` (14 шт. в `client.rs`, `cache.rs`, `discord.rs`, `webview_auth.rs`)** — синтаксический сканер не распознаёт inline-аргументы форматирования Rust 2021 (`format!("{track_id}")`). Параметры реально используются.
2. **`ai_scaffolding::duplicate_definition` (`scpulse-os/src/lib.rs:68, 83`)** — взаимоисключающие `#[cfg(windows)]` и `#[cfg(not(windows))]` реализации.
3. **`concurrency::blocking_recv_in_async` (`controller.rs:154`)** — `self.cmd_rx` имеет тип `tokio::sync::mpsc::UnboundedReceiver` (неблокирующий async `.recv()`).
4. **`find_cargo_issues::undeclared_dependency_candidate` (`u64::`, `u32::`, `u16::`, `f32::`, `str::`)** — примитивные типы языка.
5. **`error_handling::unwrap_in_fallible_fn` (`scpulse-ui/src/lib.rs:1233, 1235`)** — `.expect()` внутри `Fn`-замыкания `iced::daemon::run_with`, которое не возвращает `Result` по контракту фреймворка.
6. **`unchecked_length_subtraction` (`discord.rs:307`)** — находится внутри `#[cfg(test)]`.
7. **Дубли между аудитами** (split-brain `AppConfig`, `cmd /C start`, `TempCacheWriter`, `UiSignal`/`UiWindowCommand`, `ProjectDirs`, `CoreController`, `media.rs`, `keyring`) объединены в единые пункты выше с одним владельцем фикса.

---

## Поэтапный план исправлений (6 волн)

Каждая волна — отдельный небольшой проверяемый коммит/PR. После каждой волны запускаются:
`cargo check --workspace --all-targets && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

1. **Волна 1 — Зелёный baseline и безопасность периметра (P0.1, P0.2, P0.5, P1.1–P1.4, P3.1)**
   - Починить 10 `clippy::eq_op` в `theme.rs` + 9 clippy-варнингов + убрать лишние зависимости + включить `[workspace.lints]`.
   - Перевести `ci.yml` на `ubuntu-latest` + SHA-pinning + `cargo audit`.
   - Заменить `cmd /C start` на валидированный `open_url_in_system_browser` (`ShellExecuteW` на Windows).
   - Убрать `--remote-allow-origins=*`, ужесточить CAPTCHA-сервер (валидация `captcha_url`, `ev.origin`, CSRF-токен, чтение `Content-Length`), проверить хост перед отправкой `Authorization: OAuth`, атомарно создавать `oauth_token` с `0o600`.
2. **Волна 2 — Единый владелец `AppConfig`, `LocalDb` и путей (P0.3, P1.9, P2.6 частично)**
   - Перевести все настройки UI на `PlayerCommand::UpdateConfig` → `CoreController` → `CoreEvent::ConfigUpdated`; удалить `db: LocalDb` из `scpulse-ui` и частичный reload из `controller.rs:535-539`.
   - Объединить `ProjectDirs` в `scpulse_core::app_data_dir()` и повесить `#[serde(default)]` на `AppConfig`/`HotkeyConfig`.
3. **Волна 3 — Стабильность `scpulse-sc`, `scpulse-audio` и `scpulse-os` (P0.4, P1.6–P1.8, P2.4, P2.6–P2.7)**
   - Внедрить `TempCacheWriter` в `hls.rs`, `WorkerState` в `engine.rs`, переиспользуемый `SampleBuffer` и фикс `skip_initial_ms`/HLS seek в `decoder.rs`/`hls.rs`.
   - Починить `get_user_playlists`, `try_oauth_first`, маскирование `401`, утечку `HKEY` в `autostart.rs`, cooldown + обработку ошибок в `discord.rs`, лимит `payload_len` в CDP и `// SAFETY:` комментарии.
4. **Волна 4 — Неблокирующий `CoreController` и чистая шина событий (P1.5, P2.2, P2.5)**
   - Вынести долгие сетевые/WebView/CAPTCHA задачи из `handle_command` в фоновые таски; заменить 4 Гц поллинг на `Notify`; убрать стартовую гонку и двойное чтение `LocalDb`.
   - Ввести типизированные события (`AuthExpired`, `CaptchaRequired`, `Notice`), `UiWindowCommand` в `scpulse-core` (удалить мост в `main.rs`), один `event_rx` в `spawn_os_integrations`, фильтрацию до `PostMessageW` и `Box` для крупных вариантов `CoreEvent`.
5. **Волна 5 — Разделение слоёв и декомпозиция god-файлов (P2.1, P2.3)**
   - Вынести HTTP/LRCLIB/waveform из `scpulse-ui/src/media.rs` в `scpulse-core` + `scpulse-sc`; эмитить `QueueUpdated` из контроллера.
   - Разбить `views.rs` → `views/`, `scpulse-ui/src/lib.rs`, `controller.rs` и `main.rs` → `cli.rs`; сделать `widgets.rs` generic `Element<'a, M>`.
6. **Волна 6 — Чистка мёртвого кода, полировка, тесты и `cargo fmt` (P3.2–P3.4)**
   - Удалить мёртвые команды/поля/реэкспорты, унифицировать `to_wide`, `TempChromiumWindow`, иконку 32×32, добавить `.secure(true)` на поле токена и characterization-тесты; завершить отдельным коммитом `cargo fmt --all`.
