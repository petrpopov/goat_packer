# goat-server

HTTP и нативный воркер на стеке `inbot`: Rust 2024, Axum 0.8, Tokio, tower-http, Serde, tracing, SQLx 0.8/PostgreSQL. Очередь и сессии намеренно используют существующие таблицы Goat Packer, а не новые схемы Apalis и tower-sessions: сохраняются история, аренды, аккаунты, cookie и общие ссылки. Файлы — в S3-совместимом object storage (`object_store`). Фронтенд — [React/TypeScript](../../frontend/README.md).

## Запуск

Все команды ниже — из корня репозитория. **Локальный режим** не требует БД, S3, Docker и бинарников CLI:

```sh
cargo run --release -p goat-server       # 127.0.0.1:19190, /api
```

Для включённого Tree Hybrid и при отказе модели упаковка измеряет поддержки пробными нарезками одной детали. Окно времени, расписание и калибровка остаются расчётными. Для приёма STL локально укажите `GOAT_STL_TEMPLATES` — каталог готовых шаблонов из образа worker (`/opt/goat/templates`, подкаталоги `bambu/` и `orca/`). Готовые данные выпускаются также архивом `goat-packer-stl-templates-<версия>.tar.gz`. Из локального образа: `id=$(docker create goat-packer-worker:dev); docker cp "$id:/opt/goat/templates" var/templates; docker rm "$id"`. Для 3MF шаблоны не нужны. История локального API живёт в памяти процесса, не предназначена для публикации в сети.

Для [Tree Hybrid](../../docs/tree-hybrid.md) загрузите обычный однообъектный 3MF. Локальный API использует установленный слайсер из доверенного профиля; путь можно переопределить абсолютным `GOAT_BAMBU_SLICER` или `GOAT_ORCA_SLICER`. В Compose воркер вызывает клиент sandbox: бинарник слайсера видит только каталог этой задачи, не получает сеть, Docker, БД или S3. Ни браузерный WASM, ни планировщик не запускают слайсер.

**Кабинет с регистрацией**: `./deploy/dev-portal-api.sh` запускает отдельный PostgreSQL через Docker Compose и API с воркером на `127.0.0.1:19191`. В другом терминале выполните `cd frontend && bun install --frozen-lockfile && bun run dev`. Локальный API на `19190` можно оставить включённым: у него нет маршрутов `/api/v2/auth/*`.

**Со своей PostgreSQL** вместо скрипта:

```sh
GOAT_MODE=server GOAT_ROLE=all GOAT_BIND=127.0.0.1:19191 DATABASE_URL=postgresql://localhost/goat \
  STORAGE_MODE=file LOCAL_STORAGE_ROOT=var/objects cargo run --release -p goat-server
# фронтенд: cd frontend && VITE_SERVER_MODE=true bun run dev
```

Нужна существующая пустая БД либо база предыдущего сервиса, обновлённая до Flyway V9. SQLx применяет миграции из `migrations/` при старте. Файловое хранилище — **только для разработки**. Не давайте разработочному процессу недоверенные задания; для публичного сервиса используйте [штатный Compose](../../deploy/README.md).

| Параметр | Назначение |
|---|---|
| `GOAT_MODE`, `GOAT_ROLE` | `local` / `server`; в публичном режиме `all`, `api` или `worker` |
| `GOAT_BIND`, `GOAT_PROFILES_DIR`, `GOAT_JOBS_ROOT` | Адрес, каталог JSON-профилей (`profiles`), рабочие каталоги (`var/jobs`) |
| `DATABASE_URL`, `DATABASE_USER`, `DATABASE_PASSWORD` | PostgreSQL; логин и пароль можно передать отдельно от URL |
| `STORAGE_MODE`, `S3_ENDPOINT`, `S3_PUBLIC_ENDPOINT`, `S3_BUCKET`, `S3_ACCESS_KEY`, `S3_SECRET_KEY` | `s3`; для подписи ссылок укажите адрес, доступный браузеру |
| `ADMIN_LOGIN`, `ADMIN_PASSWORD` | Создать первого администратора (новый пароль не короче 12 символов). Существующий пароль не меняется |
| `WORKER_ID`, `WORKER_CPUS`, `MAX_PARALLEL`, `JOB_TIMEOUT_SECONDS` | Уникальное имя воркера, потоки одного расчёта, слоты, срок задачи |
| `ADMISSION_LIMITS`, `COOKIE_SECURE`, `PRODUCTION_MODE` | Квоты, HTTPS-cookie, production-настройки |

## Как выполняется задача

`local.rs` и `public/jobs.rs` проверяют `JobRequest`, геометрию стола и снимок профиля. `engine::Task` передаёт типизированные параметры в `goat_jobs::{pack,schedule,source,calibration}` в собственном Rayon-пуле. Отдельный каталог, события `progress` и кооперативная отмена принадлежат конкретной задаче: нет смены cwd, глобального перехвата stdout и запуска `colored_3mf_packer` через CLI. Выходные 3MF/CSV/XLSX остаются файлами — они нужны для скачивания и настоящего слайсера.

В публичном API инструменты, загрузки, профили, чужие задачи по ссылке и скачивания требуют зарегистрированного аккаунта. `GET /auth/session` показывает текущий аккаунт или `null` без создания сессии. Новых гостевых сессий нет; при регистрации старая действующая гостевая cookie по-прежнему переносит данные в аккаунт.

В режиме `server`: `public/uploads` валидирует файлы, `public/auth` ведёт сессии, `public/worker` арендует задачу в PostgreSQL и публикует результат только с действующей арендой, `public/cache` хранит кэш владельца, `public/maintenance` освобождает резервы и удаляет файлы без ссылок. Новые пароли — Argon2id, чтение старых bcrypt-хешей сохранено.

## Проверка

`cargo test --release -p goat-server` — автономные тесты HTTP-контракта через Axum, без сети, базы, слайсера и production-каталога. После задания `SMOKE_LOGIN` и `SMOKE_PASSWORD` тестового аккаунта `python3 deploy/smoke.py --url http://127.0.0.1:8088` — явная интеграционная проверка работающего стека, включая подписанные ссылки и нарезку. Это не часть автономной тестовой сборки.

Отдельная CI-проверка всего публичного API без слайсера: создайте **пустую временную** базу с именем `goat_contract_*`, задайте `DATABASE_URL`, соберите `goat-server` в release и запустите `python3 deploy/test-api.py`. Тест сам поднимает сервер на loopback, использует тестовый профиль, проверяет права доступа и две реальные упаковки (холодный и тёплый кэш).
