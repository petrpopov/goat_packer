# Веб-интерфейс

React, TypeScript (strict), Vite и Bun. Код интерфейса — в `src/`, тесты — в `tests/`. Один клиент работает с двумя режимами [Rust-сервера](../apps/server/README.md). Локальный API и расчёт **в браузере** — разные вещи: первый выполняет задачу в нативном процессе на этой машине, второй не отправляет 3MF на сервер.

Из корня репозитория в двух терминалах:

```sh
cargo run --release -p goat-server
```
```sh
cd frontend
bun install --frozen-lockfile
bun run dev
```

Открыть <http://localhost:3007>. Vite проксирует `/api` на `http://localhost:19190`; другой адрес можно задать через `GOAT_API_TARGET`. По умолчанию клиент использует локальный API. Для публичного сервера запустить `VITE_SERVER_MODE=true bun run dev`; для production переменная нужна **при сборке**, а не при раздаче статики.

Для кнопки расчёта на этом устройстве из корня выполнить `sh deploy/build-wasm.sh frontend/public/wasm`. Нужен target `wasm32-wasip1-threads`; Vite и production nginx выставляют COOP/COEP для потоков WASM. При локальном расчёте исходная модель, история и результат остаются в IndexedDB браузера. Окно печати в браузере использует ту же модель времени, что и сервер. Для STL (шаблоны), расписания и калибровки используется нативный воркер, также без внешнего слайсера.

```sh
cd frontend
bun test tests
bun run typecheck
bun run lint
bun run build
```

HTTP-контракты: `src/api/{types,services,server}.ts`; браузерные задачи — `src/compute/`, интерфейс упаковки — `src/pages/pack/`. [Развёртывание](../deploy/README.md).
