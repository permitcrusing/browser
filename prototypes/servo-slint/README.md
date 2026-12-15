# Прототип Servo и Slint

Отдельный Cargo workspace фиксирует зависимости эксперимента. Основной workspace и его CI собираются отдельно.

При запуске Servo открывает встроенную страницу. New tab или Ctrl+T открывает вкладку, а Close tab или Ctrl+W закрывает активную вкладку. Закрытие последней вкладки завершает работу окна. Переключение по панели восстанавливает адрес, содержимое и историю вкладки. Вкладки одного окна используют общий профиль Servo. Для отдельного профиля запусти второй процесс с аргументом `--profile work`. При запуске без аргументов используется профиль `default`. Каталоги находятся в `%LOCALAPPDATA%\ROUTE Browser\profiles`. Одновременно можно открыть только один процесс на профиль. В адресной строке можно ввести домен, например `example.com`, или полный HTTP(S)-адрес. Домен без схемы открывается через HTTPS. Для сайта, который работает по HTTP, укажи `http://` явно. Адрес открывается клавишей Enter или кнопкой Go. Кнопки Back, Forward и Reload управляют историей текущего окна Servo и перезагрузкой страницы. Back и Forward доступны, когда в истории есть запись в нужном направлении. Alt+← и Alt+→ переходят по истории, Ctrl+R и F5 перезагружают страницу. Пока Servo загружает страницу, под панелью видна синяя полоска и меняется заголовок окна. Кадр Servo передаётся в Slint с бэкендом Winit. При изменении размера окна Servo пересчитывает раскладку по доступной области страницы. Масштаб экрана учитывается при выделении поверхности, а её длинная сторона ограничена 4096 физическими пикселями. В видимой области страницы работают перемещение указателя, левый клик и прокрутка. После клика по полю страницы можно вводить текст и использовать основные клавиши редактирования. Ctrl+L переводит фокус в адресную строку и выделяет адрес. Slint передаёт события композиции IME из Winit в Servo. В Privacy Center можно открыть именованный профиль отдельным окном. Принудительные политики прокси пока не реализованы.

На Windows x64 требуются Rust 1.100.0, инструменты MSVC и зависимости из [руководства Servo](https://book.servo.org/building/windows.html). Прототип использует `js_jit`, чтобы сборка mozjs могла взять готовый SpiderMonkey. Полностью автономная сборка требует отдельно подготовленных артефактов и инструментов.

```powershell
cargo +1.100.0 run --manifest-path prototypes/servo-slint/Cargo.toml --locked
cargo +1.100.0 run --manifest-path prototypes/servo-slint/Cargo.toml --locked -- --smoke
cargo +1.100.0 run --manifest-path prototypes/servo-slint/Cargo.toml --locked -- --smoke-navigation
cargo +1.100.0 run --manifest-path prototypes/servo-slint/Cargo.toml --locked -- --smoke-pointer
cargo +1.100.0 run --manifest-path prototypes/servo-slint/Cargo.toml --locked -- --smoke-keyboard
cargo +1.100.0 run --manifest-path prototypes/servo-slint/Cargo.toml --locked -- --smoke-resize
cargo +1.100.0 run --manifest-path prototypes/servo-slint/Cargo.toml --locked -- --smoke-tabs
```

Режим `--smoke` проверяет цвет пикселя встроенной страницы. Режим `--smoke-navigation` вызывает тот же обработчик, что и адресная строка. Servo получает встроенный тестовый HTTP-ответ для `https://route.invalid/smoke` через API перехвата ресурсов и отрисовывает страницу с зелёным фоном без сетевого соединения. Затем тест использует Alt+← и Alt+→, перезагружает страницу через Ctrl+R и F5 и проверяет, что Servo отрисовал новые ответы, а индикатор загрузки включился и погас. Режим `--smoke-pointer` отправляет клик и прокрутку через окно Slint. Тест проверяет изменение цвета HTML-кнопки после клика и появление следующей секции после прокрутки. Режим `--smoke-keyboard` проверяет ввод латинской и кириллической букв в поле Servo, удаление клавишей Backspace и перенос фокуса в адресную строку через Ctrl+L. Режим `--smoke-resize` растягивает и сужает окно, проверяет смену оформления по CSS media query и нажимает кнопку у правого края после растягивания. Режим `--smoke-tabs` открывает две вкладки с разными страницами, переключается по панели, закрывает одну вкладку и проверяет адрес, кадр и историю оставшейся вкладки. Все режимы завершают запуск ошибкой, если ожидаемые кадры не поступят за 30 секунд.

## Проверенный результат

На Windows x64 с Rust 1.100.0 прошли `cargo check --locked` и полный запуск с `--smoke`. Тест подтвердил цвет пикселя из кадра Servo, переданного в Slint. При полной сборке использовались `CARGO_PROFILE_DEV_DEBUG=0` и `CARGO_PROFILE_DEV_INCREMENTAL=false`. Surfman предупредил об отсутствии символов выбора дискретного GPU. Проверка кадра завершилась успешно. Выбор GPU и WGPU-композицию этот тест не проверяет.

Проверка адресной строки включает два модульных теста проверки URL и запуск `--smoke-navigation`. На Windows x64 оба теста и оба режима запуска прошли. Проверку соединения с локальным HTTP-сервером ограничение среды остановило на открытии сокета.

## Privacy Center и восстановление вкладок

Кнопка **Privacy** показывает текущий профиль. **Clear cookies** удаляет cookies этого профиля и показывает результат, когда Servo подтвердит операцию. **Clear HTTP cache** отправляет Servo команду очистки HTTP-кэша.

Включи **Restore tabs on next launch**, чтобы при обычном закрытии окна сохранить до 32 вкладок и выбранную вкладку. Настройка выключена по умолчанию. Сохраняются HTTP(S)-адреса без параметров запроса и фрагментов. При открытии сохранённые страницы загружаются заново. Отключение настройки удаляет файл сохранённой сессии из текущего профиля. На Windows Route Vault шифрует этот файл AES-256-GCM и оборачивает ключ через DPAPI текущего пользователя. В Linux тестовая сборка использует обычный файл.

**Open profile** открывает существующий или новый именованный профиль отдельным процессом. Для переключения вкладок доступны Ctrl+Tab, Ctrl+Shift+Tab и Ctrl+1–9. Ctrl+9 выбирает последнюю вкладку. **Private window** или Ctrl+Shift+N запускает отдельный процесс с временным хранилищем Servo. Сессия вкладок в таком окне не сохраняется.

## Блокировка рекламы

Для HTTP(S)-ресурсов страницы используется [adblock-rust 0.13.6](https://github.com/brave/adblock-rust/tree/v0.13.6). Встроенный список охватывает несколько рекламных доменов. Дополнительные правила можно положить в файл `adblock.txt` текущего профиля и перезапустить профиль. Переключатель **Block ads and trackers** меняет режим на время работы окна. Network Inspector помечает остановленную загрузку как **Blocked**.

## Network Inspector

Кнопка **Network** открывает журнал запросов. Пока панель открыта, браузер собирает события загрузки HTTP(S)-ресурсов активной вкладки, которые сообщает Servo. Строка показывает метод, схему, хост, порт при его наличии и тип события. Журнал хранит до 100 последних событий на вкладку в памяти. **Clear** очищает активную вкладку, а закрытие вкладки удаляет её журнал.

Пути, параметры, фрагменты, учётные данные, заголовки и тела запросов исключены из журнала. Этот этап показывает события начала загрузки. Коды ответов, длительность и фоновые запросы service workers остаются следующими возможностями.

## Сетевые проверки в CI

Workflow **Servo network integration** собирает и тестирует прототип на Windows и Linux. Сетевой сценарий использует Linux с Xvfb и Mesa: хостинг Windows CI не предоставляет расширение WGL, нужное Servo. Сценарий запускает браузер против временных HTTP(S)-серверов и CONNECT-прокси на loopback. У тестовых серверов собственный CA, который браузер получает только в тестовом режиме. Проверяются прямой HTTP, прямой HTTPS с адресом без схемы, прохождение TLS через прокси, отсутствие прямого запроса после отказа или недоступности прокси, сохранение cookie между запусками одного профиля и отсутствие этого cookie в другом профиле. Сценарий также проверяет, что запрос появляется в Network Inspector, а параметр URL остаётся за пределами записи. Данные и тестовые сертификаты хранятся во временном каталоге.

Windows CI публикует исполняемый файл **ROUTE-Browser-Windows-x64**. Отдельный macOS workflow собирает экспериментальный неподписанный архив. Linux и macOS используют стандартные каталоги данных пользователя для своих профилей.

## Downloads

In a persistent profile, open **Downloads**, enter an HTTP(S) URL and select **Download**.
Completed files appear in the profile's `downloads` directory with a unique prefix.
The download connection uses Servo's HTTP connector and does not send page cookies.
The panel supports up to three concurrent transfers, each up to 256 MiB or 120 seconds. Use **Cancel all** to stop active transfers. Closing the window cancels active transfers and waits for cleanup before releasing the profile lock.
Incomplete transfers are removed and existing files are preserved. The profile disk must support hard links. On Windows, downloads are marked as coming from the internet before being saved, which also requires support for alternate data streams (for example, on NTFS).
Private windows disable the panel's save operation. Page-initiated downloads and authenticated downloads are pending.


## Оформление

В верхней строке выбери **System**, **Light** или **Dark**. В режиме **System** оболочка следует теме операционной системы. Именованный профиль запоминает выбор между запусками, приватное окно использует **System** при открытии. Новая вкладка оформляется в цветах оболочки. Цвета веб-страниц определяются самими сайтами.

Внизу окна видны текущий профиль и режим подключения. Кнопка **Network Inspector** открывает журнал активной вкладки.

## Цикл событий и рендеринг

В рабочем режиме оболочка запускает обработку событий по сигналам Servo, при смене вкладки, изменении области просмотра и завершении загрузки. Повторные сигналы объединяются до следующего прохода в главном потоке. На встроенной новой вкладке оболочка не копирует скрытый кадр Servo. Сценарий CI проверяет загрузку страницы и сохранение файла без периодического опроса.

## Прокси именованного профиля

Чтобы задать прокси для профиля, положи в его каталог файл `proxy.txt` с одной строкой, например `http://proxy.example:8080`, и запусти профиль заново. На Windows каталог профиля **work** находится в `%LOCALAPPDATA%\ROUTE Browser\profiles\profile-work`. Файл можно сохранить в ASCII или UTF-8 без BOM. При отсутствии файла используются обычные настройки. Пустой и некорректный файл останавливает запуск профиля.

HTTP(S)-запросы через коннектор Servo, включая явные загрузки файлов, используют заданный HTTP CONNECT-прокси. В CI проверяются успешный туннель, отсутствие прямого подключения при отказе прокси и независимость второго профиля. Это настройка сетевого коннектора. Системное ограничение всех исходящих соединений, контроль DNS и UDP, SOCKS и авторизация прокси остаются отдельными задачами.

### Cookies и режим подключения

Именованные профили сохраняют постоянные cookies между запусками. В **Privacy Center** включи **Clear cookies when this profile closes**, чтобы очищать их при штатном выходе. При следующем открытии профиль также удалит сохранённый cookie jar, если браузер завершился аварийно. Это настройка cookies. Данные сайтов в других хранилищах очищаются отдельно.

Прокси включается только для профиля с файлом `proxy.txt`. Стандартный профиль без такого файла использует прямое подключение. Ошибки запуска Windows записываются в `%LOCALAPPDATA%\ROUTE Browser\last-error.txt`.
### Contact autofill на Windows

В именованном профиле открой **Privacy → Contact autofill** и сохрани имя и email.
На HTTPS-странице поставь курсор в поле формы и нажми **Fill focused form**.
Поддерживаются незаполненные поля с `autocomplete="name"` и `autocomplete="email"` в основной странице. Оболочка проверяет, что адрес отправки формы относится к тому же сайту. Форма остаётся открытой для проверки и отправки пользователем.
**Delete** удаляет сохранённый контакт. Файл `route-autofill.dpapi` защищён AES-256-GCM и Windows DPAPI.

## Медиасборка GStreamer

Сборка с `--features media` подключает медиабэкенд Servo. На Windows CI использует GStreamer MSVC x64 1.28.9 и публикует отдельный архив **ROUTE-Browser-Windows-x64-GStreamer**. Распакуй весь архив и запусти `bin/route-servo-slint-spike.exe` внутри него. Сохрани структуру каталогов рядом с исполняемым файлом, чтобы GStreamer нашёл свои плагины.

На Linux для сборки нужны пакеты разработки GStreamer и плагины для нужных форматов. Сценарий `smoke_media.py` генерирует WebM с VP8 и Ogg с Vorbis, затем проверяет воспроизведение обоих файлов до конца в Servo. В Windows CI проверяется работа этих декодеров из упакованного runtime.

### Замер задержек

Оптимизированная медиасборка Windows публикуется как **ROUTE-Browser-Windows-x64-GStreamer-Optimized**.
Для диагностики задай переменную `ROUTE_PERF_LOG` с путём к отчёту перед запуском. После штатного закрытия окна в отчёте будут количество, среднее, максимум и число операций дольше 16 мс отдельно для цикла Servo, отрисовки, чтения кадров и копирования пикселей. Адреса сайтов и содержимое страниц в отчёт не записываются.

```powershell
$env:ROUTE_PERF_LOG = "$env:TEMP\route-frame-timings.txt"
& ".\bin\route-servo-slint-spike.exe"
```

### Потоковое видео

CI отдельно проверяет прямое воспроизведение VP8, VP9, Opus, Vorbis, H.264 и AAC, а также печатает ответы `canPlayType` и наличие `MediaSource` для этих форматов. Локальное воспроизведение файла проверяет декодер. Адаптивная подача сегментов требует отдельного API движка и тестирования с самим сайтом. В закреплённой версии Servo 0.8.0 обработка `MediaSource` в HTMLMediaElement отмечена как TODO.

### Новая вкладка

В центре новой вкладки находится поле **Search or enter an address** и кнопка профиля. Оба поля ввода, центральное и верхнее, открывают адрес по Enter. Поисковый запрос отправляется в DuckDuckGo при нажатии Enter. Кнопка профиля открывает компактное меню с режимом подключения, полем имени профиля и переходом в Privacy Center. Закрыть меню можно по Escape или кликом вне него. Темы, загрузки и Privacy Center также доступны через меню **⋯**, а Network Inspector — в нижней строке.

В Privacy Center можно отдельно очистить cookies текущего сайта или его localStorage и sessionStorage. **Show stored sites** показывает домены с cookies или веб-хранилищем, известные Servo. Очистка записи затрагивает эти категории для выбранного домена. Кэш, IndexedDB и данные service worker требуют отдельных операций. В Network Inspector фильтр **Blocked only** показывает только заблокированные запросы.

В **Show stored sites** для именованного профиля можно выбрать **Clear on exit** рядом с доменом. Это правило удаляет его cookies, localStorage и sessionStorage при закрытии и перед открытием вкладок после нового запуска. **Keep on exit** снимает правило и возвращает общую политику профиля.

**Contact autofill** на Windows также поддерживает телефон, улицу, город и почтовый индекс. Старые записи с именем и email остаются читаемыми. Заполнение требует действия пользователя, HTTPS и формы с адресом отправки на том же источнике.

### Пароли на Windows 11

В именованном профиле открой HTTPS-сайт и перейди в **Privacy → Passwords for this site**. Введи логин и пароль и выбери **Save or replace**. Сохранение, подстановка и удаление требуют успешного подтверждения через Windows. Если подтверждение недоступно, отменено или активная вкладка либо HTTPS-источник изменились, операция прекращается.

Для заполнения поставь курсор в пустое поле пароля нужной формы и выбери **Fill focused password**. Браузер заполняет только форму основной страницы с адресом отправки на том же HTTPS-источнике и не отправляет её. Текущая версия хранит один логин на HTTPS-источник. Запись зашифрована Route Vault, область шифрования привязана к профилю и HTTPS-источнику. Системное подтверждение защищает операции в ROUTE и не является способом защиты от кода, уже работающего от имени того же пользователя Windows.

Автоматическое предложение сохранить пароль после отправки формы, менеджер записей нескольких аккаунтов и поддержка ОС кроме Windows пока не подключены.

В Network Inspector для явных загрузок файлов появляются отдельные строки с HTTP-статусом последней попытки, общим временем передачи, результатом сохранения и количеством перенаправлений. Записи привязаны к вкладке, из которой запущена загрузка, и содержат только origin последнего сервера. При сетевом сбое до получения заголовков выводится **No HTTP response**. Коды и длительность обычных ресурсов страницы по-прежнему требуют события ответа от Servo.

В **Privacy → Permission activity** видно, какие разрешения запрашивались в активной вкладке и были отклонены. Журнал хранится в памяти и очищается при смене адреса или закрытии вкладки. Servo 0.8.0 передаёт тип разрешения и вкладку, но не origin вызывающего фрейма. Поэтому ROUTE явно отклоняет такие запросы и пока не сохраняет разрешения для отдельных сайтов.

### Зашифрованные cookies на Windows

Именованные профили Windows читают и пишут cookie jar через Route Vault. При первом запуске старый `cookie_jar.json` переносится в `cookie_jar.dpapi`. После успешной записи открытый файл удаляется. Новые записи шифруются до записи на диск. При ошибке чтения защищённый файл сохраняется для восстановления. Политики очистки cookies по-прежнему применяются.

Этот путь использует отдельную область AES-256-GCM и DPAPI для каждого профиля. Куки остаются доступны движку во время работы, а прошлые копии старого JSON и другие хранилища сайтов этим переносом не защищаются. Linux и macOS пока используют стандартное хранилище Servo.

While Network Inspector is open, it shows completed HTTP(S) fetches for the selected tab. Each entry contains an origin, a status (if available) and elapsed time through completion. Cached responses can appear here. Redirect responses appear as separate rows. For an automatically followed resource redirect, the final fetch duration includes the redirect chain. Requests without a tab are outside this view. The journal stores no paths or query strings.

The inspector filter can show HTTP errors (4xx and 5xx), requests without an HTTP response, redirect responses, or blocked requests. Clear removes the selected tab's entire journal.

Search matches part of a host or origin and combines with the outcome filter. It searches only the recorded scheme, host, and port.

Slowest first sorts matching requests by total elapsed time. Rows without a measured duration come last. Turning the option off restores newest first.

Pause freezes the existing journal while navigation and downloads continue. Search and filters remain usable. Resume records later outcomes without restoring entries skipped during the pause.

### Network cookie restriction and proxy limits

Named profiles can enable **Restrict third-party network cookies** in Privacy
Center. Top-level HTTP navigation can still establish a first-party session.
Other requests can exchange network cookies only when Servo supplies a
non-nested client on the same site as both the resource and the committed tab. Nested or unknown clients are restricted, even for
some same-site resources. The policy covers HTTP and WebSocket handshakes.
JavaScript cookie APIs still use Servo's separate script-side cookie path.

With a configured profile proxy, an HTTP(S) connector that cannot match a
proxy fails instead of dialing the origin. WebSocket connections in these
profiles use an HTTP CONNECT tunnel through the same proxy. Ordinary profiles
continue to connect directly. These are connector guarantees. Operating-system
enforcement for every process and network path remains pending.

Servo 0.8 forwards the permission feature and the top-level webview ID, but
does not identify the requesting frame's security origin. Route continues
to deny these requests. Trustworthy per-site grants require extending the
engine permission messages at their script-side call sites.

### Linux operating-system proxy isolation

For a named profile with an HTTP proxy in `proxy.txt`, create an empty
`require-os-proxy` file in the same profile directory. Launch it with
`python3 required_proxy_linux.py /path/to/route-servo-slint-spike profile-name`.
The launcher requires Linux, Python 3, util-linux `unshare`, iproute2, and
enabled unprivileged user namespaces. It starts the browser in a separate
network namespace with only loopback and relays TCP connections to the one
configured proxy. If isolation cannot start, the profile refuses to open.
Ordinary profiles can still be launched normally.

The Linux mode isolates direct IPv4/IPv6 networking. It does not sandbox
filesystem access or host-side Unix services. The host relay resolves the
proxy hostname, so use a numeric address when proxy DNS lookups must also be
avoided. macOS rejects profiles marked for OS isolation. Windows uses the WFP mode below.

### Page performance benchmark

On Windows or Linux, run the benchmark with the build you want to measure.

```powershell
python prototypes/servo-slint/tests/benchmark_page.py ./route-servo-slint-spike.exe https://www.youtube.com/
python prototypes/servo-slint/tests/benchmark_page.py ./route-servo-slint-spike.exe https://github.com/
```

Each run opens a fresh browser process with temporary storage. The report
includes the first rendered frame, Servo's load-complete event, a three-second
observation window, peak browser working set and per-stage frame timings.
Load completion measures the browser event. Page functionality and media
playback require separate checks.

### Separate content processes

Pass `--multiprocess` before other arguments to run Servo content in separate
processes. On Linux, pass `--sandboxed-content` to wrap each content process
in bubblewrap. Install `/usr/bin/bwrap` and enable unprivileged user namespaces.
The content process receives read-only system resources and the Servo bootstrap
socket. Its network, PID, IPC and mount namespaces are separate from the
browser process. The browser's network process continues to handle page loads.
The Windows multiprocess mode does not provide an operating-system sandbox.

```powershell
.\route-servo-slint-spike.exe --multiprocess --profile personal
```

### Windows required-proxy profiles

Use a separate copy of the browser named `route-protected.exe` at a stable
path. Set `proxy.txt` to an HTTP proxy with a numeric IPv4 address and create
an empty `require-os-proxy` file in the same profile directory. Register the
persistent rules once from an elevated PowerShell. Launch the browser with
your regular account.

```powershell
Start-Process -FilePath .\route-protected.exe -ArgumentList '--install-wfp-proxy','http://192.0.2.10:8080/' -Wait -PassThru
.\route-protected.exe --profile personal
```

Replace the example address with the actual proxy and check that registration
exited with code zero. Startup verifies the WFP filters against the executable
path and endpoint. The filters block outbound IPv6 and limit outbound IPv4
connections for that executable to TCP at the configured address and port.
Separate Servo content processes use the same executable identity. This is
per executable. Other programs and OS network services are outside the filter.
Use the normal browser executable for direct profiles.
