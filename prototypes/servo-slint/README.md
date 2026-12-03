# Прототип Servo и Slint

Отдельный Cargo workspace фиксирует зависимости эксперимента. Основной workspace и его CI собираются отдельно.

Прототип загружает локальный HTML через Servo, считывает RGBA-кадр и передаёт его в Slint с бэкендом Winit. Размер страницы фиксирован. Адресная строка, передача ввода в Servo, пользовательские профили и сетевые политики пока отсутствуют.

На Windows x64 требуются Rust 1.100.0, инструменты MSVC и зависимости из [руководства Servo](https://book.servo.org/building/windows.html). Прототип использует `js_jit`, чтобы сборка mozjs могла взять готовый SpiderMonkey. Полностью автономная сборка требует отдельно подготовленных артефактов и инструментов.

```powershell
cargo +1.100.0 check --manifest-path prototypes/servo-slint/Cargo.toml --locked
cargo +1.100.0 run --manifest-path prototypes/servo-slint/Cargo.toml --locked -- --smoke
```

Без `--smoke` окно остаётся открытым. Режим `--smoke` проверяет цвет пикселя из HTML-кадра и завершает запуск ошибкой, если кадр не поступит за 30 секунд.

## Проверенный результат

На Windows x64 с Rust 1.100.0 прошли `cargo check --locked` и полный запуск с `--smoke`. Тест подтвердил цвет пикселя из кадра Servo, переданного в Slint. При полной сборке использовались `CARGO_PROFILE_DEV_DEBUG=0` и `CARGO_PROFILE_DEV_INCREMENTAL=false`. Surfman предупредил об отсутствии символов выбора дискретного GPU. Проверка кадра завершилась успешно. Выбор GPU и WGPU-композицию этот тест не проверяет.
