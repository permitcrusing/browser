# Прототип Servo и Slint

Отдельный Cargo workspace фиксирует зависимости эксперимента. Основной workspace и его CI собираются отдельно.

Прототип загружает локальный HTML через Servo, считывает RGBA-кадр и передаёт его в Slint с бэкендом Winit. Размер страницы фиксирован. Адресная строка, передача ввода в Servo, пользовательские профили и сетевые политики пока отсутствуют.

На Windows x64 требуются Rust 1.100.0, инструменты MSVC и зависимости из [руководства Servo](https://book.servo.org/building/windows.html). Прототип использует `js_jit`, чтобы сборка mozjs могла взять готовый SpiderMonkey. Полностью автономная сборка требует отдельно подготовленных артефактов и инструментов.

```powershell
cargo +1.100.0 check --manifest-path prototypes/servo-slint/Cargo.toml --locked
cargo +1.100.0 run --manifest-path prototypes/servo-slint/Cargo.toml --locked -- --smoke
```

Без `--smoke` окно остаётся открытым. Режим `--smoke` проверяет цвет пикселя из HTML-кадра и завершает запуск ошибкой, если кадр не поступит за 30 секунд.
