# Luciveho

Luciveho переносит доступные по USB фотографии и видео с iPhone в выбранную папку Windows. Исходные ресурсы открываются для чтения. Копии проверяются по длине и SHA-256. Задания и история хранятся локально.

## macOS

Для разработки нужны Rust, Node.js и Xcode Command Line Tools. Приложение использует тестовые ресурсы из этого репозитория.

```sh
npm ci
./scripts/mac-dev.sh
```

Проверки из корня:

```sh
cargo test --locked --workspace --exclude luciveho --features luciveho-device/fake-source,luciveho-probe/fake-source
npm run check
npm test
npx playwright install chromium
npm run test:browser
```

Для отдельного тестового профиля задайте `LUCIVEHO_TEST_PROFILE` с путём к новой папке перед запуском. `LUCIVEHO_MASS=100000` включает синтетический каталог. `LUCIVEHO_CHECKPOINT=writing`, `prepared` или `published` аварийно завершает тестовое приложение на указанном этапе. Для восстановления запустите приложение с тем же профилем без этой переменной.

## Windows 11 x64

Нужны Rust с целью `x86_64-pc-windows-msvc`, Node.js, Visual Studio Build Tools с компонентом «Разработка классических приложений на C++», Windows SDK и WebView2 для режима разработки.

```powershell
.\scripts\windows.ps1 -Action Test
.\scripts\windows.ps1 -Action Fake
.\scripts\windows.ps1 -Action Probe -Sample
.\scripts\windows.ps1 -Action Live
.\scripts\windows.ps1 -Action Bundle
```

Сначала выполните `Test` и импорт с `Fake` в отдельную пустую папку. Для `Probe` подключите разблокированный iPhone с контрольной медиатекой. Если устройств несколько, задайте `-Device` с индексом от нуля. Сценарий не меняет драйверы и не устанавливает Apple Devices.

`Live` запускает окно разработки с комплектным WPD-помощником и отдельным профилем. Перед `Probe` закройте окно приложения, чтобы освободить телефон.

`Bundle` создаёт два файла. `Luciveho-Setup.exe` устанавливается без сети, если WebView2 уже есть. На компьютере без WebView2 он загружает среду через штатный загрузчик. Для компьютера без сети и без WebView2 используйте `Luciveho-Offline-Setup.exe`.

Перед выпуском требуются аппаратные прогоны чтения WPD, оценка миниатюр JPEG и HEIC, проверка переподключения и съёмных томов, проверка Prism в WebView2 и установка пакета на чистой Windows.

## Демонстрационные материалы

Фотографии эталонной сцены получены из [Lorem Picsum](https://picsum.photos/) по [лицензии Unsplash](https://unsplash.com/license). Синтетический видеоролик и демонстрационные фотографии используются в тестах.
