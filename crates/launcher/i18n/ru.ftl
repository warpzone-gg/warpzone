### The launcher's own text. Keys start with lc-; the kit's keys start with wz-.
### Every language has every key (a test checks). Placeholders stay as they are.
### Corrections are welcome: these are ordinary files.

lc-downloading = Загрузка: { $what }…
lc-download-failed = Не удалось загрузить «{ $what }»: { $error }
lc-self-updated = Warpzone { $version } установлен — запустится в следующий раз
lc-offline-because = Не в сети: { $error }
lc-art-nothing-found = На SteamGridDB ничего не найдено по запросу «{ $query }»
lc-art-no-portrait = На SteamGridDB пока нет вертикальных обложек для этой игры. Поищите другую или выберите файл.
lc-art-file-title = Изображение для плитки в библиотеке (вертикальное, 2:3)
lc-art-bad-file = Лаунчер не может прочитать { $file } как изображение (нужен PNG, JPEG или WebP)
lc-no-file-dialog = В этой системе нет диалога выбора файла (zenity или kdialog)
lc-downloading-files = Загрузка файлов игры…
lc-no-downloads = Нет загрузок
lc-no-release = Релиза пока нет
lc-not-for-platform = Недоступно для { $platform }
lc-updating = Обновление…
lc-installing = Установка…
lc-download-queued = Ожидание другой загрузки…
lc-game-ready = { $game } { $version } — готово
lc-copy-failed = Не удалось скопировать «{ $what }»: { $error }
lc-game-updated = Игра обновлена
lc-warp-unreachable = Нет связи с сервером Warpzone: не удаётся установить { $game }
lc-warp-unknown-game = { $game } нет в каталоге
lc-warp-no-release = { $game }: пока нет релиза для установки
lc-warp-needs-files = { $game }: сначала нужны файлы игры
lc-starting = Запуск { $game }…
lc-exit-code = код выхода { $code }
lc-exit-killed = процесс был принудительно завершён
lc-stopped-at-start = Игра { $game } завершилась сразу после запуска ({ $why }).
lc-start-failed = Не удалось запустить { $game }: { $error }
lc-feedback-sent = Отправлено разработчикам Warpzone; их ИИ-инструменты могут это прочитать. Спасибо.
lc-feedback-failed = Не удалось отправить: { $error }
lc-join-no-game = Этой игры нет в каталоге
lc-join-install-first = Сначала установите { $game }, затем подключитесь снова
lc-join-no-online = { $game } пока не может подключаться к онлайн-комнатам
lc-joining = Подключение…
lc-join-failed = Не удалось подключиться: { $error }
lc-join-no-answer = хост не ответил
lc-join-declined = хост отказал
lc-steam-added =
    Добавлено в Steam: «{ $name }» (для { $count ->
        [one] { $count } пользователя
        [few] { $count } пользователей
        [many] { $count } пользователей
       *[other] { $count } пользователей
    }). Запустите Steam, чтобы увидеть.
lc-steam-added-restart =
    Добавлено в Steam: «{ $name }» (для { $count ->
        [one] { $count } пользователя
        [few] { $count } пользователей
        [many] { $count } пользователей
       *[other] { $count } пользователей
    }). Steam остаётся открытым, так как Warpzone работает в нём: перезапустите Steam, чтобы увидеть ярлык (кнопка Steam → Питание → Перезапустить Steam).
lc-steam-failed = Добавление в Steam: { $error }
lc-code-looking = Поиск кода…
lc-code-failed = Код: { $error }
lc-invite-failed = Приглашение: { $error }
lc-queue-waiting = В этой очереди: { $count }
lc-match-found = Матч найден
lc-match-starting = Запуск игры…
lc-keyboard-hint = Нет клавиатуры? Steam + X открывает экранную клавиатуру.
lc-warp = Warp
lc-warp-tip = Warp: сразу в игру — продолжить с того места, где остановились эти игроки, или начать новую игру с прошлыми настройками
lc-cap-single = Один игрок на одном экране
lc-cap-local =
    { $count ->
        [one] До { $count } игрока на одном экране, у каждого свой геймпад
        [few] До { $count } игроков на одном экране, у каждого свой геймпад
        [many] До { $count } игроков на одном экране, у каждого свой геймпад
       *[other] До { $count } игроков на одном экране, у каждого свой геймпад
    }
lc-cap-online =
    { $count ->
        [one] Онлайн до { $count } игрока через Warpzone
        [few] Онлайн до { $count } игроков через Warpzone
        [many] Онлайн до { $count } игроков через Warpzone
       *[other] Онлайн до { $count } игроков через Warpzone
    }
lc-cap-online-soon = Скоро онлайн-игра (до { $count })
lc-cap-mods = Моды из архива Warpzone
lc-cap-mods-soon = Поддержка модов скоро появится
lc-cap-ladder = Рейтинговые матчи с сезонами
lc-cap-ladder-soon = Рейтинговые матчи скоро появятся
lc-tab-library = Библиотека
lc-tab-rooms = Комнаты
lc-tab-friends = Друзья
lc-tab-achievements = Достижения
lc-tab-replays = Реплеи
lc-tab-ladder = Рейтинг
lc-tab-mods = Моды
lc-tab-moderation = Модерация
lc-tab-feedback = Отзывы
lc-tab-players = Игроки
lc-tab-settings = Настройки
lc-hint-move = Навигация
lc-hint-choose = Выбрать
lc-close = Закрыть
lc-hint-open = Открыть
lc-hint-play-install = Играть / Установить
lc-hint-artwork = Обложка
lc-hint-installed-only = Только установленные
lc-all-games = Все игры
lc-hint-select = Выбрать
lc-hint-back = Назад
lc-hint-tab = Вкладка
lc-refresh = Обновить
lc-quit = Выйти
lc-status-online = в сети
lc-status-offline = не в сети
lc-status-connecting = подключение
lc-choose-player-name = Выберите имя игрока
lc-choose-username = Выберите имя пользователя
lc-feedback-warpzone = Warpzone (лаунчер, онлайн)
lc-feedback-problem = Проблема
lc-feedback-idea = Идея
lc-feedback-hint-idea = Что можно улучшить?
lc-feedback-hint-bar = Что пошло не так? (отправится с последними строками журнала игры)
lc-feedback-hint-tab = Что пошло не так?
lc-send = Отправить
lc-feedback-about = Расскажите о проблеме или идее. Сообщение получат разработчики Warpzone, и его могут прочитать их ИИ-инструменты. К сообщению о проблеме с игрой прилагаются последние строки её журнала.
lc-feedback-subject = Тема
lc-quit-title = Выйти из Warpzone?
lc-quit-about = Пока вы снова не запустите Warpzone, он не обновляет игры и не сообщает о матчах. Запущенная игра продолжит работать.
lc-quit-background = Фоновое обновление игр остановится, пока вы снова не запустите Warpzone.
lc-quit-stay = Остаться
lc-filter-installed = Установленные ({ $count })
lc-filter-all = Все игры ({ $count })
lc-show-hidden = Показать скрытые игры ({ $count })
lc-library-unreachable = Нет связи с сервером Warpzone. Установленные игры работают.
lc-library-loading = Загрузка игр…
lc-more-to-install =
    { $count ->
        [one] Установить ещё { $count } игру
        [few] Установить ещё { $count } игры
        [many] Установить ещё { $count } игр
       *[other] Установить ещё { $count } игр
    }
lc-library-legend = На каждой плитке: числа — игроки на одном экране (геймпад) и онлайн (глобус), кубок — рейтинговая лестница, кусочек пазла — моды (бледный: скоро); красные значки — функции Warpzone, которых в игре пока нет (наведите на плитку или выберите её, чтобы увидеть названия).
lc-chip-playing = В игре
lc-update = Обновить
lc-chip-not-installed = Не установлена
lc-chip-installed = Установлена
lc-chip-files-needed = Нужны файлы
lc-warp-tile-tip = Warp: сразу в игру с игроками из прошлого раза
lc-tile-installed = { $game } — установлена версия { $version }
lc-play = Играть
lc-install = Установить
lc-open-game-page = Открыть страницу игры
lc-change-artwork = Сменить обложку…
lc-show-in-library = Показывать в библиотеке
lc-hide-from-library = Скрыть из библиотеки
lc-hidden-toast = Скрыто — вернуть можно через «Показать скрытые игры» или в настройках
lc-change-artwork-tip = Сменить обложку
lc-badge-lobby = лобби лаунчера
lc-badge-support-coming = Скоро поддержка Warpzone
lc-badge-online = онлайн
lc-badge-ranked = рейтинг
lc-badge-leaderboards = таблицы лидеров
lc-badge-mods = моды
lc-install-size = Установить  ({ $size })
lc-files-needed-first = Сначала нужны файлы вашей игры (см. ниже)
lc-code-hint = Код, например K7QM3X
lc-running = Запущена
lc-data-in-place = на месте
lc-data-found = найдено
lc-data-free = бесплатная загрузка
lc-data-optional = необязательно
lc-data-needed = нужно
lc-data-verified = проверено: { $version }
lc-data-not-usable = не подходит: { $version }
lc-data-unknown = неизвестная версия
lc-data-will-fetch = Не найдено на этом компьютере. Лаунчер сам загрузит это при установке или запуске ({ $size }, источник: { $source }). { $license }
lc-data-not-found = Не найдено в Steam, GOG, Heroic, Lutris, Wine, папке «Загрузки» и на дисках.
lc-data-search-again = Искать снова
lc-data-download-now = Загрузить сейчас
lc-data-free-link = Бесплатно: { $label }
lc-data-buy-link = Купить: { $label }
lc-data-elsewhere = Файлы в другом месте?
lc-data-browse = Обзор…
lc-data-browse-tip = Выберите папку с файлами игры; скачанный .zip в ней тоже будет найден
lc-data-or-type = или введите путь:
lc-data-path-hint = /путь/к/папке
lc-data-add-search = Добавить и искать
lc-data-send = Отправить на мои другие устройства
lc-data-send-tip = Другие твои устройства, где выполнен вход в твой аккаунт, получат эти файлы прямо с этого по домашней сети; через сервер они не идут.
lc-data-preparing = Файлы готовятся к отправке…
lc-data-offered = Предложено твоим другим устройствам: открой там { $game } в Warpzone и выбери «Получить с { $device }». Оба устройства должны быть в одной сети.
lc-data-offer-status = получили: { $done } · получают: { $active }
lc-data-offer-stop = Остановить отправку
lc-data-get = Получить с { $device } ({ $size })
lc-data-get-tip = Копирует твои файлы с другого твоего устройства по домашней сети.
lc-data-getting = Получение файлов с { $device }…
lc-data-got = { $what }: получено с { $device }.
lc-needs = Нужно: { $what }
lc-plays = Движок для файлов игры { $what }
lc-whats-new = Что нового
lc-badge-preview = предварительная
lc-badge-new = новое для вас
lc-online-title = Онлайн
lc-host-friends-needs-name = Сначала выберите имя игрока: друзья привязаны к аккаунту
lc-host-game = Создать игру
lc-host-own-screen = Открывает экран создания игры в самой игре; выбранные параметры подставляются, если игра их принимает
lc-rooms-none-for-game = Сейчас нет открытых комнат для этой игры.
lc-room-line = { $name }  { $players }/{ $max }
lc-join = Войти
lc-room-install = Установить
lc-room-files = Добавить файлы игры…
lc-rooms-host = Создать комнату…
lc-watch = Наблюдать
lc-watch-full = Мест для наблюдателей больше нет
lc-vis-public = Публичная
lc-vis-unlisted = Закрытая (код/ссылка)
lc-vis-friends = Только для друзей
lc-entry-open = Вход свободный
lc-entry-open-friends = Друзья входят сразу
lc-entry-code = Нужен код
lc-entry-approve = Вход по моему подтверждению
lc-spectators-nobody = Без наблюдателей
lc-spectators-friends = Наблюдать могут друзья
lc-spectators-everyone = Наблюдать могут все
lc-steam-update = В Steam (обновить ярлык)
lc-steam-add = Добавить в Steam
lc-project-page = Страница проекта
lc-open-folder = Открыть папку установки
lc-previous-version = Предыдущая версия
lc-uninstall = Удалить
lc-data-folder-title = Папка с файлами для { $game }
lc-no-folder-dialog = В этой системе нет диалога выбора папки (zenity или kdialog): введите путь вручную
lc-back-on = Снова версия { $version }
lc-rooms-title = Открытые комнаты
lc-rooms-join-code = Войти по коду или ссылке-приглашению:
lc-rooms-game = Игра:
lc-rooms-empty = Сейчас нет публичных комнат. Создайте комнату на странице игры или войдите в закрытую игру по коду.
lc-room-details = { $game } · игроки: { $players }/{ $max } · v{ $version }
lc-room-on-server = на сервере { $server }
lc-room-on-lan = в этой сети (без сервера)
lc-room-member-since = { $name } (с { $month })
lc-skill-beginners = новички
lc-skill-mixed = разный уровень
lc-skill-experienced = опытные
lc-style-casual = казуально
lc-style-serious = серьёзно
lc-style-learning = обучение
lc-badge-friends-only = только друзья
lc-badge-host-approves = с одобрения хоста
lc-badge-modded = с модами
lc-badge-spectators =
    { $count ->
        [one] { $count } наблюдает
        [few] { $count } наблюдают
        [many] { $count } наблюдают
       *[other] { $count } наблюдают
    }
lc-ladder-about = Рейтинговые матчи необязательны. Сезоны идут по календарю (раз в квартал, если в игре не указано иное); рейтинг переносится с мягким сбросом.
lc-ladder-failed = Рейтинг: { $error }
lc-ladder-searching = Поиск матча { $queue }… { $status } ({ $seconds } с)
lc-cancel = Отмена
lc-ladder-find = Найти матч
lc-ladder-you = вы
lc-ladder-not-yet = Рейтинговые матчи станут доступны, когда игра начнёт поддерживать онлайн-режим Warpzone.
lc-season = Сезон { $season }
lc-season-placing = Сезон { $season } · на калибровке: { $count }
lc-ladder-empty = В этом сезоне ещё никто не завершил калибровочные матчи.
lc-ladder-player = Игрок
lc-ladder-rating = Рейтинг
lc-ladder-games = Игры
lc-ladder-record = { $games } (побед: { $wins })
lc-mods-about = Каждую версию проверяет модератор, прежде чем она появится. Зависимости устанавливаются автоматически; при входе в комнату с модами устанавливается в точности её набор.
lc-choose-game = Выберите игру
lc-mods-search-hint = поиск
lc-search = Найти
lc-mods-failed = Моды: { $error }
lc-mods-none = Для этой игры пока нет опубликованных модов.
lc-mod-line = { $version } · { $category } · автор: { $author } · скачиваний: { $count }
lc-mod-line-new = { $version } · { $category } · автор: { $author }
lc-remove = Убрать
lc-add = Добавить
lc-mods-active = Ваш активный набор
lc-mods-stock = Активных модов нет — игра запускается без изменений.
lc-mod-by = автор: { $author } · { $license }
lc-mods-code = Моды для этой игры могут содержать код. Устанавливайте только моды авторов, которым доверяете.
lc-mod-version = { $version } — игра { $game } — { $deps }
lc-mod-no-deps = без зависимостей
lc-mods-updating = Обновление набора модов…
lc-mods-ready =
    Набор модов готов ({ $count ->
        [one] { $count } мод
        [few] { $count } мода
        [many] { $count } модов
       *[other] { $count } модов
    })
lc-moderation-failed = Модерация: { $error }
lc-moderation-reason = Причина отклонения:
lc-loading = Загрузка…
lc-moderation-empty = Ожидающих проверки нет.
lc-moderation-pending = { $game } · { $category } · автор: { $author } · { $size } КиБ{ $code }
lc-moderation-has-code = {" · может содержать код"}
lc-moderation-download = Скачать для проверки
lc-moderation-approve = Одобрить
lc-moderation-reject = Отклонить ({ $reason })
lc-moderation-report = Жалоба №{ $id }: { $target } { $game } { $name } — { $reason }
lc-moderation-approved = { $name } { $version }: одобрено
lc-moderation-rejected = { $name } { $version }: отклонено
lc-saved-file = Сохранено: { $file }
lc-bg-title = Работа в фоне
lc-bg-about = Если включено, после закрытия окна Warpzone продолжает работать: обновляет игры и сообщает, когда найден матч. Кроме того, он запускается при входе в систему. Если выключено, Warpzone работает, только пока открыто его окно.
lc-bg-keep = Продолжать работу в фоне
lc-bg-autostart-missing = Нет записи автозапуска — выключите и снова включите параметр, чтобы создать её.
lc-auto-update = Обновлять игры автоматически
lc-interface-size = Размер интерфейса
lc-interface-auto = Авто
lc-crash-reports = Отправлять отчёты о сбоях (по умолчанию выключено)
lc-crash-reports-about = Выключено, пока вы сами не включите. Если игра или лаунчер аварийно завершаются, отправляются название и версия того, что дало сбой, сведения о том, как завершилась работа, ваша операционная система и тип процессора, а также последние 60 строк журнала (для лаунчера — ошибка и место в коде, где она произошла); ваша домашняя папка и имя пользователя из них удаляются. Отчёт поступает на сервер Warpzone для разработчиков Warpzone, его могут прочитать их ИИ-инструменты, а через 180 дней он удаляется. Пока эта настройка выключена, ничего не отправляется.
lc-legal-link = Что хранится, кто это видит и как это удалить
lc-no-hidden = Нет скрытых игр.
lc-show-again = Показывать снова
lc-extra-folders = Дополнительные папки для поиска файлов игр: { $folders }
lc-extra-folders-none = нет
lc-griddb-about = Обложки для плиток берутся с SteamGridDB (щёлкните по игре правой кнопкой или нажмите Menu на геймпаде, чтобы выбрать другую обложку или своё изображение). Работает без аккаунта; с собственным ключом API (steamgriddb.com → Preferences → API) используется официальный API.
lc-griddb-key = Ключ API SteamGridDB
lc-optional = необязательно
lc-save = Сохранить
lc-saved = Сохранено
lc-desktop-title = Рабочий стол и Steam
lc-uri-button = Открывать ссылки warpzone:// в Warpzone
lc-uri-done = Ссылки-приглашения теперь открываются в Warpzone
lc-steam-add-launcher = Добавить Warpzone в Steam
lc-steam-about = При добавлении в Steam запущенный Steam сначала закрывается (иначе он отменит изменение), затем добавляется ярлык со всеми обложками. Если Warpzone запущен из Steam (например, в игровом режиме Deck), Steam остаётся открытым и покажет ярлык после перезапуска.
lc-about-title = О программе
lc-about-version = Лаунчер Warpzone { $version } · сервер { $server }
lc-about-data = Папка данных: { $folder }
lc-about-server = Сервер:
lc-saved-restart = Сохранено — перезапустите лаунчер, чтобы использовать новый сервер
lc-about-source = Исходный код, документация и свой сервер
lc-beta-key = Бета-ключ
lc-beta-accepted = Бета-ключ принят: игры беты в библиотеке.
lc-beta-forget = Забыть бета-ключ
lc-beta-hint = Закрытая бета
lc-beta-about = Некоторые игры пока в закрытой бете; бета-ключ открывает их.
lc-beta-wrong = Этот бета-ключ не подходит.
lc-beta-forgotten = Бета-ключ забыт.
lc-beta-on = Закрытая бета открыта: показаны все игры.
lc-beta-unlock = Открыть
lc-art-title = Обложка для { $game }
lc-art-pictures = Изображения для «{ $name }» с SteamGridDB (игра { $id }), сначала с лучшей оценкой.
lc-art-search-prompt = Найти игру на SteamGridDB:
lc-art-search-hint = название игры на SteamGridDB
lc-art-choose-file = Выбрать файл…
lc-art-generated = Созданная обложка
lc-art-generated-tip = Собственное изображение лаунчера с названием игры
lc-art-default = По умолчанию
lc-art-current = Текущая
lc-art-default-tip = Вернуть лучшее изображение игры с SteamGridDB
lc-art-by = автор: { $name }
lc-art-more = Ещё…
lc-art-credit = Обложки созданы сообществом SteamGridDB; сохраняется только ваш выбор, а изображения загружаются и кешируются на этом компьютере.
lc-welcome = Добро пожаловать в Warpzone
lc-welcome-question = Должен ли Warpzone работать в фоне после закрытия окна?
lc-welcome-about = В фоне он обновляет ваши игры, сообщает, когда найден матч, и запускается при входе в систему. Это можно изменить в любой момент в настройках.
lc-welcome-background = Работать в фоне
lc-welcome-open = Только пока открыт
lc-lobby-title = Лобби { $game }
lc-lobby-leave-after = Выйти после игры
lc-lobby-leave = Выйти
lc-lobby-code = Код:
lc-lobby-copy-invite = Копировать ссылку-приглашение
lc-lobby-relayed = {" · через ретранслятор"}
lc-lobby-direct = {" · напрямую"}
lc-lobby-seat = Место { $seat } — { $name }{ $connection }
lc-lobby-start = Начать
lc-bg-notify-title = Warpzone продолжает работать
lc-bg-notify = Обновления продолжаются в фоне. Отключить это можно в разделе «Настройки» → «Работа в фоне».
lc-rooms-failed = Комнаты: { $error }
lc-build-busy = Другая сборка ещё загружается
lc-build-no-game = { $game } нет в каталоге, поэтому лаунчер не может получить сборку
lc-build-mods-failed = Не удалось получить моды реплея: { $error }
lc-build-failed = Не удалось получить { $game } { $version }: { $error }. Реплею нужна сборка, на которой он записан, а она недоступна для этого компьютера.
lc-build-fetching = Получение { $game } { $version }…
lc-watch-failed = Не удалось начать наблюдение: { $error }
lc-reason-copyright = авторские права
lc-reason-malware = вредоносное ПО
lc-reason-broken = неисправность
lc-reason-inappropriate = неприемлемое содержимое
lc-reason-spam = спам
lc-reason-wrong-category = неверная категория
lc-reason-missing-license = нет лицензии
lc-reason-impersonation = выдача себя за другого
lc-reason-other = другое
lc-resolution-desktop-size = Рабочий стол ({ $width } × { $height })
lc-volume-quieter = { $what }: тише
lc-volume-louder = { $what }: громче
lc-volume-off = выкл.
lc-all-games-title = Для всех игр
lc-all-games-about = Все игры Warpzone запускаются с этими настройками: экран и звук задаются один раз для всех. Игра всё же может изменить их для себя. Язык действует и для лаунчера.
lc-display = Экран
lc-resolution = Разрешение
lc-vsync = Вертикальная синхронизация (без разрывов)
lc-volume = Громкость
lc-music = Музыка
lc-effects = Эффекты
lc-language = Язык
lc-all-games-note = Громкость одинакова во всех играх: 50 % везде звучит одинаково громко. Игры, которые пока не следуют этим настройкам, отмечены значком на плитке.
lc-all-games-save-failed = Не удалось сохранить настройки для всех игр: { $error }
lc-players-about = Один геймпад, один игрок, один аккаунт Warpzone. Каждый аккаунт на этом компьютере может играть в любую игру Warpzone; в игре каждый геймпад выбирает свой аккаунт. Ни пароля, ни e-mail: для входа служит ключ на этом компьютере.
lc-players-new = Новый аккаунт
lc-players-new-about = Для другого игрока на этом компьютере. Имя, которое другие видят в комнатах и рейтинге: 3–16 букв, цифр, _ или -. Работает и офлайн: имя будет зарегистрировано, как только Warpzone подключится к сети.
lc-player-name-hint = имя игрока
lc-players-create = Создать
lc-players-other-device = Аккаунт с другого устройства
lc-players-other-device-about = На другом устройстве откройте «Игроки» и выберите «Показать код привязки». Введите код здесь (он действует 10 минут), и аккаунт появится и на этом компьютере.
lc-link-code-hint = код привязки
lc-players-link = Привязать
lc-players-name-taken = имя занято
lc-players-linked = привязан
lc-players-waiting = ожидает регистрации
lc-players-first = первый аккаунт этого компьютера
lc-players-conflict = Игрок с именем { $name } уже есть: выберите другое имя.
lc-players-offline-note = Уже можно играть и сохраняться; имя будет зарегистрировано, как только Warpzone подключится к сети.
lc-player-other-name-hint = другое имя
lc-players-choose-name = Выбрать имя
lc-players-show-link = Показать код привязки
lc-players-show-link-tip = Для другого устройства: введите его там в разделе «Игроки»
lc-players-show-recovery = Показать код восстановления
lc-players-remove = Убрать с этого компьютера…
lc-players-delete = Удалить аккаунт…
lc-players-recovery-note = Любой, у кого есть этот код, может играть за этого игрока. Запишите его и никому не показывайте.
lc-players-valid = действует 10 минут
lc-players-remove-warn = Убрать { $name } с этого компьютера? { $warning }
lc-players-remove-ask = Убрать { $name } с этого компьютера? Аккаунт сохранится: вернуть его можно кодом привязки или кодом восстановления.
lc-players-delete-ask = Удалить { $name } вместе с рейтингом и результатами навсегда — на всех устройствах?
lc-players-delete-yes = Да, удалить
lc-players-welcome = Добро пожаловать, { $name }!
lc-players-created-offline = Аккаунт { $name } создан на этом компьютере; имя будет зарегистрировано, когда Warpzone подключится к сети
lc-players-linked-here = Аккаунт { $name } теперь на этом компьютере
lc-players-deleted = Аккаунт удалён
lc-players-delete-shared = { $count ->
    [one] Ещё одно устройство играет как { $name }: удаление уберёт аккаунт и там.
   *[other] Ещё устройств, играющих как { $name }: { $count }. Удаление уберёт аккаунт и там.
}
lc-players-leave = Убрать только это устройство
lc-players-left = Это устройство больше не играет под этим аккаунтом
lc-features-title = Возможности Warpzone
lc-features-about = Что из того, к чему стремится каждая игра Warpzone, есть в этой игре.
lc-features-yes = да
lc-features-partly = частично
lc-features-goal = цель: { $n }
lc-features-no = нет
lc-features-na = неприменимо
lc-features-unstated = не указано
lc-features-unstated-list = Игра не указывает: { $names }
lc-player-no-name = Игрок без имени
lc-remove-primary = Основной аккаунт этого устройства нельзя убрать.
lc-remove-primary-name = Основная учётная запись этого устройства останется — как игрок без имени: её незарегистрированное имя будет удалено.
lc-remove-unregistered = У этого аккаунта ещё нет имени на сервере: если убрать его, он будет удалён навсегда.
lc-remove-only-device = Возможно, это единственное устройство аккаунта, а код восстановления здесь ни разу не показывали: сначала запишите код, иначе аккаунт будет потерян.
lc-remove-unsynced =
    { $count ->
        [one] { $count } изменение этого аккаунта ещё не загружено и будет потеряно.
        [few] { $count } изменения этого аккаунта ещё не загружены и будут потеряны.
        [many] { $count } изменений этого аккаунта ещё не загружены и будут потеряны.
       *[other] { $count } изменений этого аккаунта ещё не загружены и будут потеряны.
    }
lc-played-never = здесь ещё не играли
lc-played-now = играли только что
lc-played-minutes =
    { $count ->
        [one] играли { $count } минуту назад
        [few] играли { $count } минуты назад
        [many] играли { $count } минут назад
       *[other] играли { $count } минут назад
    }
lc-played-hours =
    { $count ->
        [one] играли { $count } час назад
        [few] играли { $count } часа назад
        [many] играли { $count } часов назад
       *[other] играли { $count } часов назад
    }
lc-played-days =
    { $count ->
        [one] играли { $count } день назад
        [few] играли { $count } дня назад
        [many] играли { $count } дней назад
       *[other] играли { $count } дней назад
    }
lc-played-months =
    { $count ->
        [one] играли { $count } месяц назад
        [few] играли { $count } месяца назад
        [many] играли { $count } месяцев назад
       *[other] играли { $count } месяцев назад
    }
lc-display-borderless = Без рамки
lc-display-fullscreen = Полный экран
lc-display-windowed = В окне
lc-resolution-desktop = Рабочий стол
lc-language-auto = Автоматически (как в системе)
lc-lobby-connecting = Подключение…
lc-lobby-need-name = сначала выберите имя игрока в разделе «Игроки»
lc-lobby-none = в этой игре нет лобби лаунчера
lc-lobby-waiting-players = Ожидание игроков — поделитесь кодом или ссылкой-приглашением
lc-lobby-waiting-host = Ждём, пока хост начнёт игру
lc-lobby-knocking = Ждём, пока хост вас впустит…
lc-lobby-denied = хост вас не впустил
lc-lobby-running = Игра идёт
lc-lobby-ended = Игра завершена
lc-steam-running = Steam запущен; сначала закройте его (иначе Steam отменит изменение)
lc-steam-added-launcher =
    Warpzone добавлен в Steam (для { $count ->
        [one] { $count } пользователя
        [few] { $count } пользователей
        [many] { $count } пользователей
       *[other] { $count } пользователей
    })
lc-yes = Да
lc-social-account = Аккаунт:
lc-friends-playing = играет в { $game }
lc-friends-online = в сети
lc-friends-offline = не в сети
lc-friends-away = отошёл
lc-friends-playing-away = играет в { $game }, отошёл
lc-friends-request-from = { $name } хочет добавить вас в друзья
lc-friends-accepted = { $name }: заявка в друзья принята
lc-friends-need-name = Друзья привязаны к аккаунту с именем: выберите имя в разделе «Игроки».
lc-friends-failed = Друзья: { $error }
lc-friends-add = Добавить друга
lc-friends-add-about = По имени игрока или по коду друга, который вам дали. В заявке нет сообщения: человек увидит только ваше имя.
lc-friends-add-hint = имя или код друга
lc-friends-add-send = Отправить запрос
lc-friends-add-as-code = как код друга
lc-friends-add-as-name = как имя игрока
lc-friends-incoming = Заявки в друзья
lc-friends-accept = Принять
lc-friends-decline = Отклонить
lc-friends-block = Заблокировать…
lc-friends-remove-ask = Удалить { $name } из друзей?
lc-friends-block-ask = Заблокировать { $name }? Дружба и все заявки будут отменены, а этому игроку ничего не сообщат. Он больше не увидит вас в сети и не сможет входить в ваши комнаты только для друзей.
lc-friends-count = В сети: { $online } из { $count }
lc-friends-none = Друзей пока нет. Добавьте кого-нибудь выше или дайте свой код друга.
lc-friends-since = Друзья с { $date }
lc-friends-join = Присоединиться к игре
lc-friends-remove = Удалить…
lc-friends-you = Вы: { $name }
lc-friends-your-code = Ваш код друга:
lc-friends-copy = Копировать
lc-friends-copied = Скопировано
lc-friends-rotate = Новый код…
lc-friends-code-about = Любой, у кого есть этот код, может отправить вам заявку. Так вас можно найти, не раскрывая имени.
lc-friends-rotate-ask = Создать новый код? Старый сразу перестанет работать.
lc-friends-state = Друзья видят вас:
lc-friends-state-online = В сети
lc-friends-state-away = Отошёл
lc-friends-state-invisible = Невидимка
lc-friends-state-online-about = Друзья видят, что вы в сети и во что играете.
lc-friends-state-away-about = Друзья видят, что вы здесь, но быстрого ответа ждать не стоит. Заканчивается, когда вы выходите из сети.
lc-friends-state-invisible-about = Друзья видят вас не в сети на всех ваших устройствах и не видят, во что вы играете.
lc-friends-outgoing = Отправленные заявки
lc-friends-sent-on = отправлена { $date }
lc-friends-withdraw = Отозвать
lc-friends-blocked = Заблокированные
lc-friends-blocked-about = Им об этом не сообщается. Разблокировка не восстанавливает дружбу.
lc-friends-unblock = Разблокировать
lc-friends-now = Теперь вы друзья
lc-friends-sent = Заявка отправлена
lc-friends-blocked-done = Игрок { $name } заблокирован
lc-friends-rotated = У вас новый код друга
lc-achievements-all = Все достижения ({ $count })
lc-achievements-send = Отправить сейчас
lc-achievements-offline = Нет подключения: показано то, что известно этому компьютеру. Полученное отправится, когда Warpzone подключится к сети.
lc-achievements-no-name = У этого аккаунта пока нет имени: всё полученное будет ждать здесь, пока имя не появится.
lc-achievements-none = Пока ни в одной игре здесь нет достижений.
lc-achievements-progress = Получено: { $unlocked } из { $total }
lc-achievements-points = Очки: { $points } из { $total }
lc-achievements-waiting = Ждут синхронизации: { $count }
lc-achievements-refused = Не принято сервером: { $count }
lc-achievements-hidden = Скрытое достижение
lc-achievements-hidden-about = Условие останется в тайне, пока вы его не получите.
lc-achievements-locked = не получено
lc-achievements-unlocked = получено { $date }
lc-achievements-other-device = с другого устройства
lc-achievements-to-sync = ждёт синхронизации
lc-achievements-not-taken = не принято: { $reason }
lc-achievements-scope-group = вместе: для участвовавших игроков
lc-achievements-scope-game = вся игра: для всех, кто играл
lc-achievements-worth =
    { $points ->
        [one] { $points } очко
        [few] { $points } очка
        [many] { $points } очков
       *[other] { $points } очков
    }
lc-replay-not-a-replay = Этот файл не является реплеем Warpzone.
lc-replay-newer-format = Этот реплей создан более новой версией: обновите лаунчер, чтобы открыть его.
lc-replay-cut-short = Файл обрывается раньше конца заголовка: прочитать его невозможно.
lc-replay-unreadable = Не удалось прочитать файл: { $error }
lc-replay-seats =
    { $count ->
        [one] { $count } место
        [few] { $count } места
        [many] { $count } мест
       *[other] { $count } мест
    }
lc-replay-bot = бот
lc-replay-guest = гость
lc-replay-deleted-player = удалённый игрок
lc-replay-no-name = Реплеи на сервере привязаны к аккаунту с именем.
lc-replay-bad-link = Это не ссылка на реплей.
lc-replay-link-hint = ссылка на реплей
lc-replay-open = Открыть
lc-replay-watch = Смотреть
lc-replay-here = На этом компьютере
lc-replay-none-here = Здесь пока нет записей этой игры. Игры сами записывают каждую многопользовательскую партию.
lc-replay-line = { $time } · v{ $version } · { $who }
lc-replay-ranked = рейтинговый
lc-replay-resumed = продолжен
lc-replay-cut-badge = обрывается
lc-replay-uploaded = загружен
lc-replay-on-server = На сервере
lc-replay-none-server = На сервере нет ничего для этой игры: здесь появятся ваши загрузки и публичные рейтинговые реплеи.
lc-replay-server-line = v{ $version } · { $size } · { $who }
lc-replay-shared = доступен по ссылке
lc-replay-more = Ещё…
lc-replay-title = { $game }, { $date }
lc-replay-truncated = Эта запись обрывается: игра остановилась раньше, чем завершилась. Воспроизводится до { $time }.
lc-replay-part-unread = Часть файла не удалось прочитать: { $error }
lc-replay-resume-at = Продолжить с { $time }
lc-replay-no-keyframe = В записи нет точки запуска до этого момента: выберите момент позже
lc-replay-unknown-game = { $game } нет в каталоге: графики работают, просмотр — нет.
lc-replay-needs-build = Воспроизводится на версии { $version }; лаунчер загрузит её, если её здесь нет. Установленная у вас версия не изменится.
lc-replay-back = − { $seconds } с
lc-replay-forward = + { $seconds } с
lc-replay-upload = Загрузить на сервер
lc-replay-share = Создать ссылку
lc-replay-copy-link = Копировать ссылку
lc-replay-unshare = Закрыть доступ
lc-replay-delete-server = Удалить с сервера…
lc-replay-report = Пожаловаться…
lc-replay-delete-local = Удалить с этого компьютера…
lc-replay-share-about = Любой, у кого есть эта ссылка, может посмотреть реплей и увидеть, кто играл. Если закрыть доступ, ссылка перестанет работать.
lc-replay-delete-server-ask = Удалить этот реплей с сервера? Ссылки перестанут работать. Файл на этом компьютере останется.
lc-replay-delete-local-ask = Удалить этот файл с этого компьютера? Отсюда его будет не вернуть.
lc-replay-report-ask = Что не так с этим реплеем? Его проверит модератор.
lc-replay-no-stats = В этом реплее нет данных для графиков: игра их не предоставила.
lc-replay-stats = Статистика игры
lc-replay-upload-done = Загружено
lc-replay-upload-failed = Не удалось загрузить: { $error }
lc-replay-deleted = Удалено
lc-replay-reported = Жалоба отправлена модераторам
lc-replay-share-done = Ссылка создана
lc-replay-unshare-done = Доступ по ссылке закрыт
lc-replay-facts = { $time } · версия { $version } · сборка { $build } · тиков в секунду: { $rate }
lc-replay-parent = продолжен из другого реплея с момента { $time }
lc-replay-timeline-tip = Нажмите или перетащите, чтобы выбрать момент; метки — точки, с которых игра может начать
lc-replay-series-empty = Для этого ничего не записано.
lc-replay-events = Хронология
lc-replay-all-kinds = Всё
lc-replay-event-tip = Перейти к этому моменту
lc-replay-events-more = Показаны первые { $shown } из { $count }

# Controller codes (padcode.rs)
lc-padcode-enter = Ввести кнопками
lc-padcode-enter-about = Ввести код кнопками контроллера
lc-padcode-title = Ввод кода контроллером
lc-padcode-how = Нажмите {$count} кнопок кода: крестовина и A, B, X, Y.
lc-padcode-wrong = Эти кнопки не образуют код — проверьте и начните заново.
lc-padcode-delete = Удалить
lc-padcode-cancel = Отмена
lc-padcode-sides = Тот же код, что и буквы, в виде кнопок: введите его на устройстве с контроллером.
lc-padcode-about = Тот же код кнопками контроллера

lc-play-menus = Запустить с меню
lc-play-menus-tip = Запустить игру с её меню, а не сразу в игру
lc-play-vanilla = Vanilla
lc-play-vanilla-tip = Запустить игру как оригинал: без варпа, без интеграции Warpzone и без улучшений
lc-play-now = Играть сейчас
lc-play-now-tip = Сразу запустить установленную версию {$version}; обновление пройдёт параллельно или потом
lc-hint-details = Подробнее
lc-tile-action = При выборе игры в библиотеке:
lc-tile-action-details = Показать подробности
lc-tile-action-note = Страница игры всегда в одном шаге: Y на геймпаде, правый клик или «i» на плитке.
lc-warp-by-default = Запускать игры в режиме Warp
lc-warp-by-default-about = Игры с режимом Warp сразу начинаются — и при запуске с ярлыка на рабочем столе или из Steam. Пока это включено, на странице игры главная кнопка — Warp, а рядом — «Запустить с меню». «Играть» как действие плитки библиотеки по-прежнему запускает с меню.
lc-compat-install = Установить инструмент совместимости Steam
lc-compat-update = Обновить инструмент совместимости Steam
lc-compat-installed = Инструмент совместимости Steam «Warpzone» установлен. Перезапустите Steam и выберите его в свойствах игры → Совместимость.
lc-compat-failed = Инструмент совместимости Steam: { $error }
lc-compat-about = С инструментом совместимости «Warpzone» игра Steam, для которой у Warpzone есть своя версия, по кнопке «Играть» в Steam запускает эту версию с файлами игры.
lc-compat-no-game = У Warpzone нет версии игры Steam из папки { $folder }
lc-compat-win-set = Настроить параметры запуска Steam
lc-compat-win-copy = Копировать параметр запуска Steam
lc-compat-win-copied = Скопировано. Вставьте в Свойства → Общие → Параметры запуска игры Steam.
lc-compat-win-done = Эти игры Steam теперь запускают версию Warpzone: { $games }. Нажмите «Играть» в Steam.
lc-compat-win-skipped = Без изменений (в параметрах запуска уже есть другой инструмент): { $games }.
lc-compat-win-none = Ни у одной установленной игры Steam нет версии Warpzone.
lc-compat-win-about = В Steam для Windows нет инструментов совместимости: Warpzone прописывает свой запуск в параметры запуска каждой установленной игры Steam, для которой у него есть своя версия, закрывая и перезапуская Steam. Кнопка «Играть» в Steam затем запускает версию Warpzone с файлами игры.
lc-player-switched = Теперь играет { $name }

# The local party (party.rs) and names (2026-11-12)
lc-players-rename = Переименовать
lc-name-too-short = В имени не меньше 3 символов.
lc-name-bad-chars = Только латинские буквы A–Z, цифры, _ и - (до 16, в начале буква или цифра).
lc-name-reserved = Это имя зарезервировано.
lc-name-here-already = { $name } уже есть на этом компьютере: выберите другое имя.
lc-party-title = Кто играет?
lc-party-guest = Гость
lc-party-keyboard = Клавиатура и мышь
lc-party-count = { $count ->
    [one] { $count } игрок
    [few] { $count } игрока
    [many] { $count } игроков
   *[other] { $count } игроков
}

# Who plays? as a controller, the online party, the party's game list (2026-11-17)
lc-party-how = Каждый нажимает кнопку своего имени
lc-party-keys-code = Код привязки: на другом устройстве в разделе Игроки › Показать код привязки · проверяется, как только введён полностью
lc-party-new = Новая учётная запись
lc-party-link = Ввести код привязки
lc-party-done = Готово
lc-party-set = Поехали · { $names } · запомнено
lc-party-as-guest = Играть гостем
lc-party-not-playing = Не играет
lc-party-free = свободен
lc-party-waiting = выбирает …
lc-party-waiting-last = { $name } · раньше
lc-party-controller = Контроллер { $n }
lc-party-moved = { $name } перешёл на { $controller } · у { $from } никого нет
lc-party-type-name = вводит имя …
lc-party-type-code = вводит код привязки …
lc-party-name-example = Имя
lc-party-code-len = В коде { $count } символов
lc-party-new-button = новая учётная запись · кнопка { $button }
lc-party-linked = учётная запись привязана: { $name }
lc-party-foot = Запоминается на этом устройстве и передаётся каждой игре, пока подключены те же контроллеры. Мышь, касание и клавиатура действуют за выделенный контроллер (Tab — следующий).
lc-party-online = Онлайн: { $names }
lc-party-online-none = Игроки на других устройствах: пригласите друзей онлайн во вкладке «Друзья» (＋ Группа).
lc-party-list = Список
lc-party-go = Старт
lc-party-hint-list = все учётные записи, новая, гость, код привязки
lc-party-hint-go = без выбора — не играет
lc-party-hint-move = перемещение
lc-party-hint-choose = выбрать
lc-party-hint-back = назад к контроллеру
lc-party-hint-key = клавиша
lc-party-hint-type = ввод
lc-party-hint-delete = удалить
lc-party-hint-cancel = отмена
lc-party-space = Пробел
lc-party-countdown = Все выбрали · старт через { $n } …
lc-party-now = сразу
lc-party-typing-on = { $inputs } продолжает ввод в списке
lc-party-remap = Переназначить кнопки
lc-party-remap-game = Кнопки переназначаются в игре: меню варпа › Игроки
lc-party-button-free = { $button } свободна · новая учётная запись создаётся в Списке
lc-party-name-taken = { $name } уже есть · просто выберите в списке
lc-party-no-buttons = У { $input } нет кнопок для переназначения
lc-party-new-list-only = новая учётная запись · только в списке (все кнопки заняты)
lc-party-kb-tag = Клав.
lc-party-dpad = Крестовина
lc-party-lstick = левый стик
lc-party-rstick = правый стик
lc-party-dir-up = вверх
lc-party-dir-right = вправо
lc-party-dir-down = вниз
lc-party-dir-left = влево
lc-library-recent = Недавние
lc-library-recent-party = Недавно играли именно вы
lc-library-others = Все остальные
lc-library-party-fit = Игры, в которые можно играть всем { $count } вместе
lc-library-unfit = Скрыто: { $count } (не подходят для этой игры)
lc-online-party-title = Онлайн-группа
lc-online-invite = ＋ Группа
lc-online-invite-tip = В группу этого лаунчера: когда вы запускаете игру, друг присоединяется со своего устройства
lc-online-invited = { $name } приглашает вас в группу
lc-online-accept = Присоединиться
lc-online-decline = Нет, спасибо
lc-online-asked = { $name } приглашён
lc-online-joined = В группе { $name }: его игры запускаются и здесь
lc-online-ended = Онлайн-группа завершена
lc-online-failed = Группа: { $error }
lc-online-leader = запускает игры
lc-online-remove = Убрать
lc-online-leave = Выйти из группы
lc-online-waiting = { $name } · приглашён, ответа пока нет
lc-online-how-leader = Запустите игру или сделайте варп: все присоединятся со своих устройств со своими игроками.
lc-online-how-member = Когда { $name } запускает игру, она запускается и здесь, с игроками этого устройства.
lc-online-room-busy = { $game } запущена в группе, но здесь ещё идёт игра
