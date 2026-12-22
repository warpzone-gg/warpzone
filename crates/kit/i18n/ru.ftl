# Text warpzone-kit draws or labels: the warp menu, seat tiles, the pause screen,
# the account picker and the sync prompts. Every file has the same keys, and a
# test checks that. Corrections are welcome: these are ordinary files.

## Варп-меню

wz-menu-resume = Продолжить
wz-menu-change-mode = Сменить режим
wz-menu-switch-game = Сменить игру
wz-menu-players = Игроки
wz-menu-quit = Выйти в меню
wz-menu-hold = Удерживайте для выхода

## Смена игры

wz-switch-title = Сменить игру
wz-switch-install = Сначала будет установлена
wz-switch-none = Нет другой игры, в которую могут играть все присутствующие.

## Seamless switching (status line of the other game)

wz-seamless-starting = { $game } запускается в фоне …
wz-seamless-waiting-save = { $game } ждёт, пока запишется последнее сохранение …
wz-seamless-loading = { $game } загружает сохранение …
wz-seamless-connecting = { $game } соединяет игроков …
wz-seamless-waiting-players = { $game } ждёт остальных игроков …
wz-seamless-waiting-machines = { $game } готова, ждём ещё { $count ->
    [one] { $count } игрока
    [few] { $count } игроков
    [many] { $count } игроков
   *[other] { $count } игрока
} …
wz-seamless-ready = { $game } готова
wz-seamless-saving = { $game } сохраняется …
wz-seamless-saved = { $game } сохранена
wz-seamless-failed = Не удалось переключиться на { $game }: { $reason }
wz-seamless-seconds = { $seconds } с

## Карточки игроков

wz-tile-keyboard = Клавиатура
wz-tile-touch = Сенсорный экран
wz-tile-controller = Геймпад
wz-tile-remote = По сети
wz-tile-seat = Место { $seat }
wz-tile-seat-shared = Место { $seat } (общее)
wz-tile-spectating = Наблюдает
wz-tile-disconnected = Нет связи
wz-tile-ai = Компьютер, уровень { $level }
wz-tile-idle = Свободно

## Экран паузы

wz-pause-title = Пауза
wz-pause-menu = Пауза: { $player }
wz-pause-controller = Геймпад отключён: { $player }
wz-pause-peer = Нет связи: { $players }
wz-pause-joining = Подключается игрок…

## Выбор аккаунта

wz-account-guest = Гость
wz-account-link = Ввести код привязки
wz-account-new = Новый аккаунт

## Вопросы синхронизации

wz-sync-newer-title = Есть более новый прогресс
wz-sync-newer = Использовать более новый прогресс?
wz-sync-newer-from = Использовать более новый прогресс ({ $source })?
wz-sync-conflict = Прогресс изменился и здесь, и на другом устройстве. Использовать прогресс с другого устройства вместо этого?
wz-sync-conflict-from = Прогресс изменился и здесь, и на другом устройстве. Использовать прогресс с другого устройства ({ $source }) вместо этого?
wz-sync-use = Использовать
wz-sync-keep = Оставить этот
wz-sync-always-newest = Всегда использовать самый новый
wz-sync-upload-title = Загрузка прогресса
wz-sync-upload = Загрузить прогресс в ваш аккаунт Warpzone?
wz-sync-upload-yes = Загрузить
wz-sync-not-now = Не сейчас
wz-sync-always = Всегда
wz-sync-save-title = Загрузка сохранения
wz-sync-save-one = Загрузить «{ $title }» в ваш аккаунт Warpzone, чтобы продолжить на других устройствах?
wz-sync-save-many = { $count ->
    [one] Загрузить { $count } сохранение в ваш аккаунт Warpzone, чтобы продолжить на других устройствах?
    [few] Загрузить { $count } сохранения в ваш аккаунт Warpzone, чтобы продолжить на других устройствах?
   *[many] Загрузить { $count } сохранений в ваш аккаунт Warpzone, чтобы продолжить на других устройствах?
}

## Время

wz-ago-now = только что
wz-ago-minutes = { $count ->
    [one] { $count } минуту назад
    [few] { $count } минуты назад
   *[many] { $count } минут назад
}
wz-ago-hours = { $count ->
    [one] { $count } час назад
    [few] { $count } часа назад
   *[many] { $count } часов назад
}
wz-ago-yesterday = вчера
wz-ago-days = { $count ->
    [one] { $count } день назад
    [few] { $count } дня назад
   *[many] { $count } дней назад
}

## Боты

wz-bot-beginner = Новичок
wz-bot-easy = Легко
wz-bot-normal = Нормально
wz-bot-tricky = Хитро
wz-bot-hard = Сложно
wz-bot-expert = Эксперт
wz-bot-master = Мастер

## Варп-меню (docs/warp-menu.md)

wz-pause-devices = Контроллеры изменились: { $players }
wz-ui-tab-players = Игроки
wz-ui-tab-mode = Режим игры
wz-ui-tab-saves = Сохранения
wz-ui-tab-switch = Сменить игру
wz-ui-sum-players = { $n ->
    [one] { $n } игрок
    [few] { $n } игрока
   *[many] { $n } игроков
}
wz-ui-sum-players-ai = { $n ->
    [one] { $n } игрок
    [few] { $n } игрока
   *[many] { $n } игроков
} · { $ai } ИИ
wz-ui-sum-saves = { $n ->
    [one] { $n } сохранение
    [few] { $n } сохранения
   *[many] { $n } сохранений
}
wz-ui-sum-switch = { $n ->
    [one] подходит { $n } игра
    [few] подходят { $n } игры
   *[many] подходят { $n } игр
}
wz-ui-resume = Продолжить
wz-ui-restart = Начать заново
wz-ui-main-menu = Главное меню
wz-ui-quit = Выйти из игры
wz-ui-cancel = Отмена
wz-ui-hint-move = Перемещение
wz-ui-hint-select = Выбрать
wz-ui-hint-back = Назад
wz-ui-hint-tab = Вкладка
wz-ui-hint-row-buttons = Кнопки в строке
wz-ui-hint-row-value = Строка / значение
wz-ui-hint-list = Список · открыть
wz-ui-hint-back-done = Назад · готово
wz-ui-hint-figure = Персонаж
wz-ui-confirm-restart = Начать новую партию с теми же игроками и настройками?
wz-ui-confirm-main-menu = Перейти в главное меню?
wz-ui-confirm-quit = Выйти из игры?
wz-ui-confirm-load = Загрузить это сохранение?
wz-ui-confirm-delete = Удалить это сохранение?
wz-ui-confirm-remove = Убрать этого персонажа? Игрок будет только наблюдать, а список подходящих игр изменится.
wz-ui-confirm-autosave = Сначала текущее состояние сохраняется автоматически.
wz-ui-load = Загрузить
wz-ui-delete = Удалить
wz-ui-remove = Убрать
wz-ui-add-player = + Игрок
wz-ui-add-ai = + ИИ
wz-ui-edit-figures = Настроить персонажей
wz-ui-invite = Пригласить онлайн
wz-ui-free-slots = { $n ->
    [one] + { $n } свободное место
    [few] + { $n } свободных места
   *[many] + { $n } свободных мест
}
wz-ui-main-input = основное управление
wz-ui-remembered = запомнено
wz-ui-remapped = свои кнопки
wz-ui-unplugged = отключён · ожидание
wz-ui-no-controller = нет контроллера
wz-ui-main-badge = Основной аккаунт · прогресс
wz-ui-figures-n = персонажей: { $n }
wz-ui-guest = гость
wz-ui-ai = ИИ
wz-ui-ai-like-all = ИИ · как у всех
wz-ui-nobody = Никто
wz-ui-nobody-steers = никто не управляет
wz-ui-stands-still = стоит на месте
wz-ui-ai-takes-over = управление берёт ИИ
wz-ui-who-plays = Кто играет?
wz-ui-give-figure = + Дать персонажа
wz-ui-own-rules = { $n ->
    [one] { $n } своё правило
    [few] { $n } своих правила
   *[many] { $n } своих правил
}
wz-ui-seat = Место { $n }
wz-ui-account = Аккаунт Warpzone
wz-ui-guest-note = Гость · настройки действуют до конца сеанса
wz-ui-who-title = { $input }: кто играет?
wz-ui-who-text = Цвет, персонаж и настройки игрока сразу берутся из аккаунта. Назначение запоминается на этом устройстве, пока кто-нибудь его не изменит, — в том числе между варпами и перезапусками.
wz-ui-who-text-taken = Сейчас: { $player }. Кто возьмёт контроллер, играет со своими настройками из своего аккаунта; { $player } тогда наблюдает. Назначение запоминается на этом устройстве, пока кто-нибудь его не изменит.
wz-ui-who-holds = держит его сейчас
wz-ui-who-new = + Создать новый аккаунт
wz-ui-who-link = Подключить свой аккаунт по коду привязки
wz-ui-who-guest = Играть как гость
wz-ui-who-nobody = Никто · оставить контроллер свободным
wz-ui-who-remap = Переназначить кнопки этого контроллера
wz-ui-steer-title = Кто управляет: { $figure }?
wz-ui-steer-text = Действует сразу, прямо посреди игры. Кто перехватит управление, продолжит играть этим персонажем с его состоянием; его аккаунт не меняется.
wz-ui-steers-n = { $n ->
    [one] управляет { $n } персонажем
    [few] управляет { $n } персонажами
   *[many] управляет { $n } персонажами
}
wz-ui-no-figure = нет персонажа
wz-ui-details = Подробности
wz-ui-take-over = Перехватить: { $figure }
wz-ui-let-go = Отпустить: { $figure }
wz-ui-make-main = Сделать основным аккаунтом
wz-ui-ai-opponent = Противник ИИ
wz-ui-add-player-title = Кому достанется новое место?
wz-ui-main-title = Основной аккаунт: { $from } → { $to }
wz-ui-main-copy = Скопировать прогресс { $from } в { $to }
wz-ui-main-copy-detail = Вы продолжаете играть там, где находитесь. Собственный прогресс другого аккаунта сначала сохраняется в резервной копии.
wz-ui-main-load = Загрузить прогресс { $to }
wz-ui-main-load-detail = Игра сразу перейдёт туда. Сначала текущее состояние сохраняется автоматически.
wz-ui-main-load-fresh = Прогресса пока нет: игра начнётся с начала. Сначала текущее состояние сохраняется автоматически.
wz-ui-applies-now = { $option }: { $value } – применяется сейчас
wz-ui-applies-next = { $option }: { $value } – применится со следующего раунда
wz-ui-map-pending = { $option }: { $value } …
wz-ui-help-next-round = Применится со следующего раунда.
wz-ui-help-at-start = Вступает в силу в начале раунда: со следующего раунда или после перезапуска.
wz-ui-per-player = по желанию ещё и для каждого игрока
wz-ui-deviating = отличаются: { $n }
wz-ui-sub-default = По умолчанию
wz-ui-sub-changed = изменено: { $n }
wz-ui-sub-mods = включено { $on } из { $of }
wz-ui-on = Вкл.
wz-ui-off = Выкл.
wz-ui-ai-opponents = Противники ИИ
wz-ui-ai-count = Число противников ИИ
wz-ui-ai-all = Сила всех ИИ
wz-ui-save = Сохранить
wz-ui-save-name-hint = Название (необязательно)
wz-ui-rename = Переименовать
wz-ui-save-players = { $players ->
    [one] { $players } игрок
    [few] { $players } игрока
   *[many] { $players } игроков
}
wz-ui-save-players-ai = { $players ->
    [one] { $players } игрок
    [few] { $players } игрока
   *[many] { $players } игроков
} + { $ai } ИИ
wz-ui-save-round = раунд { $round }
wz-ui-auto-warp = автоматически · при варпе в { $game }
wz-ui-auto-map = автоматически · перед сменой карты
wz-ui-auto-restart = автоматически · перед перезапуском
wz-ui-auto-main-menu = автоматически · перед выходом в главное меню
wz-ui-auto-quit = автоматически · при выходе
wz-ui-auto-load = автоматически · перед загрузкой сохранения
wz-ui-auto-main-account = автоматически · перед сменой основного аккаунта
wz-ui-switch-recent = Последняя игра именно с вами
wz-ui-switch-others = Все остальные
wz-ui-switch-hidden = скрыто: { $n } (не подходят для этого раунда)
wz-ui-unfit-players = только до { $max } игроков
wz-ui-unfit-local = только { $max } игроков на устройство
wz-ui-unfit-missing = нет игры у: { $players }
wz-ui-unfit-online = нельзя играть онлайн
wz-ui-unfit-here = нельзя играть на этом устройстве
wz-ui-control = Управление
wz-ui-card-rules = Правила игры
wz-ui-card-look = Внешний вид
wz-ui-card-seat = Место
wz-ui-when-idle = Когда никто не управляет
wz-ui-add-seat-for = + Ещё одно место для { $player }
wz-ui-remove-seat = Убрать место
wz-ui-like-game = как в игре: { $value }
wz-ui-like-game-short = как в игре
wz-ui-own-n = своих: { $n }
wz-ui-overview = ‹ Обзор
wz-ui-remap-saved = Новая раскладка кнопок сохранена
wz-ui-remap-kept = Не подтверждено · остаётся прежняя раскладка
wz-ui-remap-duplicate = Уже { $function } · нажмите другую кнопку
wz-ui-remap-skipped = { $function } пропущено, остаётся как было
