# HP iPAQ 214. Проверка Privileged Execution Trust

На КПК уже установлен постоянный `wince-development-ca` в машинном
`ROOT`. В этой проверке используется публичный DER существующего
подписывающего сертификата `wince-development`. Его SHA-256:

```text
39735301713b2e930b8eab5937dc9d025e8863185b0cd6fc04d0f42d6dd4f973
```

В последующем физическом тесте leaf появился после прямого импорта и
исчез после soft reset. Для проверки границы сохранения используйте
[комплект диагностики persistence](privileged-persistence.md).

Certificate Manager уже умеет импортировать DER в указанное системное
хранилище через CryptoAPI. Для Windows Mobile опубликован пример
`CertOpenStore(CERT_STORE_PROV_SYSTEM, …, CERT_STORE_OPEN_EXISTING_FLAG |
CERT_SYSTEM_STORE_LOCAL_MACHINE, L"Privileged Execution Trust Authorities")`.
В проекте используется Unicode-провайдер и режим добавления нового
сертификата. Существующее хранилище открывается по имени. Импорт и
удаление зависят от прав вызывающего процесса и реализации ROM.
[Пример CryptoAPI для Windows Mobile](https://wiki.opticonusa.com/techsupport/en/Windows_Mobile_Code_Signing).

## Установка файлов на КПК

Распакуйте ZIP и проверьте `shasum -a 256 -c SHA256SUMS` из каталога
распаковки. Скопируйте **содержимое** `Deploy\` в каталог из
`WINCE_DEVICE_DEPLOY_DIR` в `.env`. Для этого ZIP это `\WinceTrust`.
Сохраните вложенный путь `WiFiDriverValidation\`. Замените старые копии
`cert-manager-signed.exe`, `WiFi-Device-Diagnostic.exe` и ярлыка Wi-Fi.
`Host\` содержит материалы только для проверки на хосте.

## Последовательность проверки

1. Сохраните сведения о ROM и времени на КПК. Откройте **List Privileged**.
   Он покажет список сертификатов и строку `Exact input DER match`. Если
   она уже равна `true`, сохраните это как исходное состояние.
2. Если исходный результат `false`, откройте **Import Privileged**.
   Проверьте имя хранилища, subject и issuer в диалоге. Подтвердите **Yes**
   только для проверяемого leaf. По умолчанию выбран **No**. После записи
   менеджер заново открывает хранилище и ищет точное совпадение DER.
3. Откройте **List Privileged** в новом процессе. Зафиксируйте `true`.
   Сделайте мягкий сброс и повторите проверку, чтобы подтвердить
   сохранение записи. При ошибке сохраните полное сообщение менеджера,
   этап и исходный код Win32. Например, отказ на `CertOpenStore` и отказ
   на добавлении DER означают разные результаты.
4. Для проверки изменения поведения можно повторить существующий
   **Run All Tests** до и после импорта с теми же файлами. Успешный запуск
   и прежнее значение `OEM_CERTIFY_TRUST` сами по себе не устанавливают
   источник авторизации. `ROOT`, Privileged Execution Trust и издательское
   хранилище SPC дают разные наблюдения.
   [Модель безопасности Windows Mobile](https://www.commoncriteriaportal.org/nfs/ccpfiles/files/epfiles/WM6.1_EAL4_ST_1.1.pdf#page=33).
5. Для отката запустите **Remove Privileged**, только если сертификат
   был добавлен в этом прогоне. Проверьте диалог и подтвердите удаление
   точного DER. Затем **List Privileged** должен показать `false`.
   Повторите после мягкого сброса. Запись, которая существовала до теста,
   оставьте на месте.

Точные команды для стандартного пути `\WinceTrust`:

```text
"\WinceTrust\cert-manager-signed.exe" list machine "Privileged Execution Trust Authorities" "\WinceTrust\wince-development.der"
"\WinceTrust\cert-manager-signed.exe" import machine "Privileged Execution Trust Authorities" "\WinceTrust\wince-development.der"
"\WinceTrust\cert-manager-signed.exe" remove machine "Privileged Execution Trust Authorities" "\WinceTrust\wince-development.der"
```

## Резервный штатный путь

Если CryptoAPI на конкретной ROM не открывает нужное хранилище или
возвращает отказ в записи, сохраните исходное состояние. На Windows Mobile
6 локальный клиент штатно обращается к `DMProcessConfigXML` из AYGSHELL
с `CFGFLAG_PROCESS`. Используется WAP provisioning XML с узлом
`CertificateStore / Privileged Execution Trust Authorities`. Сначала
делают `characteristic-query`. Поддерживаемая форма добавления адресует
запись по отпечатку DER и передаёт публичный DER в `EncodedCertificate`.
Config Manager применяет права вызывающего контекста и возвращает
`HRESULT` и XML с результатами отдельных узлов. Отказ означает, что для
дальнейшей проверки нужен уже авторизованный канал управления
OEM или администратора. Штатный CSP сам по себе этих прав не выдаёт.
В ZIP для текущего теста предусмотрены ручные ярлыки CryptoAPI.
[Пример CertificateStore CSP для WM6](https://www.ptsmobile.com/MC67/mc67-integrator-guide.pdf#page=91) ·
[Объявление API из WM6 SDK](https://fossies.org/linux/fpcbuild/fpcsrc/packages/winceunits/src/devmgmt.pp).

## Record Wi-Fi Device State

Запустите **Record Wi-Fi Device State** из `WiFiDriverValidation`.
Можно также открыть сам `WiFi-Device-Diagnostic.exe` без аргументов.
Программа сама выбирает фильтр `NDL*` и проверяет метаданные файла
`\Windows\SDIO8686.dll`. Функции перечисления Device Manager
разрешаются при запуске запроса. При отсутствующей функции её имя и
нативный код записываются в отчёт вместе с результатом проверки файла.
Сохраните `TrustResults\<run>\report.txt` и `report.json`. Для сравнения
сделайте по одному снимку при выключенном и включённом Wi-Fi.
Снимок фиксирует наблюдаемое состояние и не устанавливает причину
авторизации драйвера.

Если ярлык не открывается, сначала проверьте абсолютный путь и запустите
EXE напрямую. Запишите точный текст сообщения оболочки или имя каталога
отчёта. Пустой результат поиска `NDL*` сам по себе не доказывает
отсутствие драйвера. Драйверы и CAB в этот комплект обновления не входят.

## Сборка комплекта

```sh
bash tools/package-privileged-trust.sh <isolated-check-ce-output> target/wm6-privileged-trust
```

Скрипт использует локальную `.env`, прежний ключ и
`WINCE_SIGN_PASSWORD_FILE`. Обе подписи проверяются на хосте в профиле
`legacy-ce-sha1`, включая совпадение вложенного сертификата с DER.
