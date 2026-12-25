<div align="center">

<a href="https://youtu.be/j8WiTKbJ338"><img src="docs/images/goat-packer.png" width="860" alt="Goat Packer: одна модель, целый стол, без ручной расстановки"></a>

<h1>Goat Packer</h1>

<p><strong>Одна модель. Целый стол. Без ручной расстановки.</strong><br>
Упаковка по контуру в 2D для серийной FDM-печати. На входе одна деталь, на выходе — редактируемый стол в 3MF.</p>

<p><a href="README.md">English</a> · Русский</p>

<p><a href="https://goatpacker.top/pack"><strong>Начать бесплатно</strong></a> &nbsp; · &nbsp; <a href="https://youtu.be/j8WiTKbJ338"><strong>Смотреть демо</strong></a> &nbsp; · &nbsp; <a href="https://goatpacker.top/printers"><strong>Принтеры</strong></a></p>

</div>

**Auto Arrange** — встроенная в слайсер авторасстановка. Goat Packer поворачивает копии с учётом их формы и заполняет промежутки между ними.

Я сделал упаковщик для серийной печати брелоков и ёлочных игрушек. На Snapmaker U1 я вручную расставил **44 фигурки**. С Goat Packer на том же столе поместились **52**. Для сравнения я запустил Auto Arrange в OrcaSlicer 2.5.1 на готовом проекте из 52 фигурок: с разрешённым поворотом и стандартными отступами слайсера получилось три стола (19, 19 и 14).

Это один пример, а не предел возможностей слайсера. Результат зависит от формы модели, поддержек и настроек зазора. [Сравнить раскладки и рассмотреть поддержки](https://goatpacker.top/ru/pack?sample=goat) или [упаковать брелок и скачать 3MF](https://goatpacker.top/ru/pack?sample=tag).

- Учитывает контуры деталей на разной высоте, поддержки, зазоры и башню очистки.
- Сохраняет покраску, модификаторы и назначение филаментов в 3MF.
- Оценивает время печати и расход материала. Планирует дневные и ночные партии.

## Наглядные результаты

| Укладка с подбором угла | Упакованный стол | Реальный напечатанный стол Snapmaker U1 |
| --- | --- | --- |
| ![Схема укладки с подбором угла](docs/images/angles-diagram.png) | ![Пример упакованного стола Goat Packer](docs/images/goat-packer.png) | ![Реальный напечатанный стол внутри Snapmaker U1](docs/images/printed-plate.jpg) |

## Что входит в проект

| Компонент | Для чего |
| --- | --- |
| [Веб-приложение](https://goatpacker.top/pack) | Упаковка STL и 3MF без регистрации и отправки моделей. Расчёт в браузере на WebAssembly. |
| [Консольные утилиты](docs/usage.ru.md) | Упаковка, проверка раскладки и расписание из терминала или скрипта. |
| [Библиотека Rust](crates/packer) | Движок упаковки для интеграции в свои приложения. |
| [Свой сервер](deploy/README.ru.md) | Фоновые задачи, пробная нарезка и расписание для нескольких принтеров. |

В браузерной версии — [197 профилей](https://goatpacker.top/printers). На реальных тиражах я подробно проверил Snapmaker U1, Bambu Lab A2L и P1S. Перед печатью проверьте нарезку в слайсере.

## Сборка и запуск

### CLI

Установите Rust. В корне репозитория выполните команды со своим 3MF и профилем принтера:

```sh
cargo build --release --locked -p goat-cli
./target/release/colored_3mf_packer --source input.3mf --profile profiles/snapmaker_u1.json --output packed.3mf
```

### Веб-приложение на своём компьютере

Нужны Rust и Bun. Выполните две команды в разных терминалах — аккаунт и база данных не нужны:

```sh
# терминал 1
GOAT_MODE=local cargo run --release --locked -p goat-server
```

```sh
# терминал 2
cd frontend && bun install --frozen-lockfile && VITE_SERVER_MODE=false bun run dev
```

Откройте <http://localhost:3007/pack>. Здесь нативный движок работает через локальный API.

---

[Инструкция и параметры](docs/usage.ru.md) · [Архитектура](docs/architecture.md) · [Лицензия GPL-3.0-only](LICENSE)
