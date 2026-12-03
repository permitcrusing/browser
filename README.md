# ROUTE Browser

ROUTE — проект браузера на Rust с движком Servo. Первая целевая платформа — Windows x64 (MSVC), затем Linux и macOS.

В репозитории есть Cargo workspace и библиотека `route-core`. Она проверяет решение о маршруте для профиля. Режим обязательного прокси возвращает блокировку, когда прокси недоступен. Политика пока не подключена к сетевому стеку.

## Сборка и тесты

Нужны Rust 1.85+ и инструменты MSVC для Windows x64.

```powershell
cargo fmt --all -- --check
cargo build --workspace --locked
cargo clippy --workspace --locked --all-targets -- -D warnings
cargo test --workspace --locked
```

GitHub Actions выполняет эти проверки на Windows.

## Прототип Servo и Slint

[Экспериментальный прототип](prototypes/servo-slint/README.md) находится в отдельном Cargo workspace. Связка Servo 0.8.0 и Slint 1.16.1 прошла `cargo check --locked`, полную сборку и тестовый запуск на Windows x64. В адресной строке можно открыть HTTP(S)-адрес или набрать домен без схемы. По умолчанию используется HTTPS. Вкладки сохраняют независимую историю и открываются через Ctrl+T. Кнопки Back, Forward и Reload управляют историей и перезагрузкой страницы. Те же команды доступны через Alt+←, Alt+→, Ctrl+R и F5. Индикатор показывает, когда Servo загружает страницу. Servo отрисовывает страницу, а прототип передаёт её RGBA-кадр в Slint. Клики, прокрутка и базовый ввод с клавиатуры на странице передаются в Servo. Ctrl+L выделяет адрес в адресной строке. При изменении размера окна Servo пересчитывает раскладку страницы.

## Архитектура

- [Servo, Slint, Winit и WGPU](docs/adr/0001-engine-and-shell.md)
- [Процессы, профили и сетевые политики](docs/adr/0002-processes-and-network.md)
- [Route Vault](docs/adr/0003-route-vault.md)
- [Модель угроз](docs/threat-model.md)

Прототип поддерживает отдельный каталог для каждого именованного профиля. Управление профилями из интерфейса, Privacy Center, Network Inspector, изолированные контейнеры, загрузки, индивидуальные прокси и adblock-rust запланированы. Стандартные сочетания клавиш будут реализованы в оболочке. Поддержка расширений отложена.
