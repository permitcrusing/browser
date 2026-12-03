# ADR 0001 — Servo и оболочка Slint

Статус — Servo выбран. Передача RGBA-кадра в Slint подтверждена на Windows x64. GPU-композиция требует проверки.

Servo остаётся единственным движком. Оболочка управляет окном и вводом через Slint с бэкендом Winit. Сначала передаём RGBA-кадр из `SoftwareRenderingContext` в изображение Slint. Servo создаёт `WebView` через `WebViewBuilder`, получает события через `spin_event_loop` и сигнализирует о новом кадре через `WebViewDelegate`. После сигнала оболочка вызывает `paint` и считывает кадр. Первый прогон использовал локальную страницу `data:` и одно окно. Теперь размер поверхности Servo следует за областью страницы, а масштаб вычисляется из коэффициента DPI окна. Каждая вкладка использует собственные WebView и поверхность, а все вкладки разделяют один экземпляр Servo. Оболочка рисует активную вкладку и обновляет её адрес и навигационные кнопки.

Проверены [Servo 0.8.0](https://docs.rs/crate/servo/0.8.0), [Slint 1.19.1](https://docs.rs/crate/slint/1.19.1), [Winit 0.30.13](https://docs.rs/winit/0.30.13/winit/application/trait.ApplicationHandler.html) и [WGPU 30.0.2](https://docs.rs/wgpu/30.0.2/wgpu/). [Интеграция WGPU в Slint](https://docs.rs/slint/1.19.1/slint/wgpu_30/) использует совпадающие устройство и очередь. Совместное использование текстур Servo и Slint не подтверждено. Переход на GPU требует проверки взаимодействия графических API на Windows, измерений и проверки поведения при потере устройства.

## Воспроизведение конфликта зависимостей

В отдельном бинарном crate добавить зависимости и выполнить `cargo check`:

```toml
[dependencies]
servo = { version = "=0.8.0", default-features = false, features = ["baked-in-resources"] }
slint = { version = "=1.19.1", default-features = false, features = ["std", "compat-1-2", "backend-winit", "renderer-software"] }
```

На Windows x64 с Rust 1.100.0 Cargo завершился до компиляции. Servo через `mozjs_sys → icu_capi` требует `icu_normalizer ~2.1.1`, а Slint через `parley_engine` требует `^2.3.0`. Для Slint 1.16.1 Cargo разрешил зависимости с ICU 2.1.1. При отключённом JIT сборка `mozjs_sys` потребовала MozillaBuild. Включение `js_jit` позволило использовать готовый SpiderMonkey и завершить `cargo check --locked` для [отдельного прототипа](../../prototypes/servo-slint/README.md). Если общий процесс требует несовместимых зависимостей, отдельные Cargo workspace для движка и оболочки позволят независимо фиксировать их версии. Такой вариант потребует ограниченного протокола IPC для кадров и событий.

Успех прототипа означает, что HTML, отрисованный Servo, виден в окне Slint. Сначала проверяем программный рендер, затем ввод, масштабирование, закрытие окна и только после этого GPU-композицию.
