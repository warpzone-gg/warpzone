### The website's interface. Long documents stay English; /legal is legal-<lang>.md.
### Every language has every key (a test checks). Values may hold HTML; placeholders stay as they are.

web-legal = Правовая информация и контакты
web-nav-games = Игры
web-nav-baseline = Рекомендуемые возможности
web-nav-rooms = Открытые комнаты
web-nav-launcher = Лаунчер
web-for-agents = Для ИИ-агентов
web-word-online = онлайн
web-word-ranked = рейтинг
web-word-leaderboards = таблицы лидеров
web-word-mods = моды
web-badge-lobby = лобби лаунчера
web-badge-coming = Скоро поддержка Warpzone
web-badge-third-party = сторонняя
web-open-rooms =
    { $count ->
        [one] { $count } открытая комната
        [few] { $count } открытые комнаты
        [many] { $count } открытых комнат
       *[other] { $count } открытых комнат
    }
web-cap-single = Один игрок на одном экране
web-cap-local =
    { $count ->
        [one] До { $count } игрока на одном экране, у каждого свой геймпад
        [few] До { $count } игроков на одном экране, у каждого свой геймпад
        [many] До { $count } игроков на одном экране, у каждого свой геймпад
       *[other] До { $count } игроков на одном экране, у каждого свой геймпад
    }
web-cap-online =
    { $count ->
        [one] Онлайн до { $count } игрока
        [few] Онлайн до { $count } игроков
        [many] Онлайн до { $count } игроков
       *[other] Онлайн до { $count } игроков
    }
web-cap-online-soon = Скоро онлайн-игра (до { $count })
web-cap-mods = Моды из архива
web-cap-mods-soon = Поддержка модов скоро появится
web-cap-ladder = Рейтинговые матчи с сезонами
web-cap-ladder-soon = Рейтинговые матчи скоро появятся
web-no-release-page = Релиза пока нет · страница проекта
web-no-release = Релиза пока нет
web-preview = предварительная
web-release-notes = примечания к выпуску
web-any-language = любой язык
web-skill-beginners = новичкам рады
web-skill-mixed = разный уровень
web-skill-experienced = опытные
web-style-casual = казуально
web-style-serious = серьёзно
web-style-learning = обучение
web-rooms-none = Сейчас нет открытых комнат. Создайте комнату в игре или в лаунчере.
web-th-game = Игра
web-th-room = Комната
web-th-players = Игроки
web-th-for = Для кого
web-th-details = Детали
web-room-approves = с одобрения хоста
web-room-code = код
web-join = Войти
web-needs = Нужно: { $what }
web-plays = Движок для файлов игры { $what }
web-deck = <b>Steam Deck:</b> в режиме рабочего стола скачайте { $file } и откройте его — лаунчер установится и добавится в Steam с обложками, готовый к игровому режиму.
web-launcher-github = Сборки лаунчера на GitHub
web-launcher-source = Warpzone — открытый исходный код (MIT): исходники и все версии на GitHub
web-open-source = Warpzone — открытый исходный код (MIT)
web-launcher-soon = Первый релиз лаунчера уже на подходе; пока игры работают и без него.
web-hero-1 = Играйте вместе.
web-hero-2 = В разных играх.
web-lead = Warpzone напрямую соединяет игроков независимых игр — с помощью пробивания NAT, а если оно не удаётся, через ретранслятор — и добавляет комнаты, закрытые игры, рейтинговые матчи с сезонами, таблицы лидеров и модерируемый архив модов. Игры подключают небольшую библиотеку, а лаунчер показывает всё в одном месте. Для игры он не обязателен.
web-browse = Смотреть игры
web-get-launcher = Скачать лаунчер
web-stat-games = игры
web-stat-rooms = открытые комнаты
web-stat-players = игроки в комнатах
web-stat-mods = моды
web-games-sub = Некоторые игры здесь — новые движки для классики. Они читают файлы вашей собственной копии оригинала и никогда её не изменяют. Лаунчер устанавливает и обновляет только движки.
web-rooms-sub = Публичные комнаты прямо сейчас. Закрытые игры работают по коду или ссылке-приглашению и нигде не показываются.
web-how = Как это работает
web-how-sub = Никаких аккаунтов с паролями, e-mail и чата — просто играйте.
web-step-1 = Получите игру
web-step-1-text = Скачайте её здесь или установите через лаунчер: он обновляет игру и показывает, что изменилось.
web-step-2 = Найдите или создайте комнату
web-step-2-text = Выбирайте открытые комнаты по языку, уровню и стилю или создайте закрытую и поделитесь её кодом из 6 букв или ссылкой-приглашением.
web-step-3 = Соединяйтесь напрямую
web-step-3-text = Игроки соединяются друг с другом напрямую (сначала IPv6, затем пробивание NAT через IPv4). Если это не удаётся, трафик идёт через ретранслятор — со сквозным шифрованием.
web-step-4 = Соревнуйтесь и творите
web-step-4-text = Необязательные рейтинговые очереди с квартальными сезонами и таблицами лидеров. Моды синхронизируются автоматически при входе в комнату с модами.
web-launcher-title = Лаунчер Warpzone
web-launcher-sub = Одно небольшое приложение для всех игр Warpzone: устанавливайте и обновляйте игры, смотрите комнаты всех игр, не запуская их, входите одним нажатием, управляйте модами. Linux, Windows и Steam Deck, а также Android — для игр, которые там работают.
web-description = Играйте вместе в независимые игры: комнаты, пробивание NAT с запасным ретранслятором, рейтинг, таблицы лидеров и моды.
web-project-page = Страница проекта
web-you-need = Вам нужно: { $what }
web-ladder = Рейтинг
web-ladder-sub = Рейтинговые матчи необязательны. Сезоны идут по календарю; рейтинг переносится с мягким сбросом.
web-season = Сезон { $season }
web-placing = {" · "}на калибровке: { $count }
web-th-player = Игрок
web-th-rating = Рейтинг
web-th-games = Игры
web-season-empty = В сезоне { $season } пока нет рейтинговых игроков.
web-season-placing = {" "}На калибровке: { $count }.
web-unavailable = Недоступно.
web-leaderboards = Таблицы лидеров
web-th-record = Рекорд
web-th-board = Таблица
web-board-players = { $count } игр.
web-no-records = Рекордов пока нет.
web-mods = Моды
web-mods-sub = Категории: { $categories }. Каждую версию мода проверяет модератор, прежде чем она появится.
web-mods-code-short = {" "}Моды для этой игры могут содержать код.
web-mods-none = Опубликованных модов пока нет.
web-th-mod = Мод
web-th-category = Категория
web-th-author = Автор
web-th-version = Версия
web-th-downloads = Скачивания
web-whats-new = Что нового
web-whats-new-sub = Из примечаний к выпускам проекта. Игры и лаунчер показывают их после каждого обновления.
web-on-github = на GitHub
web-mod-by = автор: { $author } · { $license } · скачиваний: { $count }
web-homepage = Сайт
web-mods-code = Моды для этой игры могут содержать код. Устанавливайте только моды авторов, которым доверяете.
web-th-dependencies = Зависимости
web-th-size = Размер
web-th-published = Опубликовано
web-yanked = отозвано
web-download = Скачать
web-mods-auto = Лаунчер и игры с Warpzone устанавливают моды вместе с зависимостями автоматически.
web-join-title = Присоединиться к игре
web-join-looking = Поиск комнаты…
web-join-open = Открыть в лаунчере Warpzone
web-join-own-menu = Игры со встроенным Warpzone могут подключиться и из своего онлайн-меню по коду комнаты.
web-join-how = Как работает подключение
web-join-private = Эта комната закрытая или уже недоступна. Если у вас есть ссылка-приглашение, откройте её в лаунчере.
web-join-line = { $game } · игроки: { $players }/{ $max } · версия { $version }
web-join-description = Войти в комнату Warpzone
web-watch-title = Смотреть игру
web-watch-open = Смотреть в лаунчере Warpzone
web-watch-description = Смотреть игру на Warpzone
web-replay-title = Повтор
web-replay-looking = Ищем повтор…
web-replay-download = Скачать файл
web-replay-private = Этот повтор не публичный, или ссылка неполная.
web-replay-line = { $game } · версия { $version } · { $minutes } мин
web-replay-won = Победа: { $who }
web-replay-own = Лаунчер скачает его и запустит нужную версию игры для просмотра. Без лаунчера скачайте файл и откройте его в игре.
web-replay-description = Открыть повтор Warpzone
web-not-found = Не найдено
web-not-found-text = Такой страницы нет. <a href="/">Вернуться на главную</a>.
web-tip-yes = да
web-tip-partly = частично
web-tip-no = пока не поддерживается
web-tip-na = неприменимо
web-badges-label = Возможности Warpzone, которые эта игра пока не поддерживает
web-features = Возможности Warpzone
web-features-unstated = Эта игра пока не указала, какие из <a href="/warpzone-game">рекомендуемых возможностей</a> она поддерживает.
web-features-sub = Какие из <a href="/warpzone-game">рекомендуемых возможностей</a> эта игра поддерживает сегодня. То, чего пока нет, отмечено на её обложке, здесь и в лаунчере.
web-status-yes = Да
web-status-partly = Частично
web-status-no = Пока нет
web-status-na = Неприменимо
web-status-unstated = Не указано
web-baseline-title = Рекомендуемые возможности
web-baseline-sub = Что мы рекомендуем поддерживать игре на Warpzone и что библиотека делает для каждой возможности. То, что пока не поддерживается, игры отмечают на своей обложке этими значками, перечёркнутыми.
web-baseline-agents = Для ИИ-агентов: как добавить Warpzone в игру
web-tip-unstated = { $feature }: не указано
web-chip-singleplayer = Игра в одиночку
web-chip-bots = Компьютерные игроки
web-chip-local_players = До { $n } за одним экраном
web-chip-local_modes = Игра на диване
web-chip-online_players = До { $n } онлайн
web-chip-coop_campaign = Кампания вместе
web-chip-archon = Одна сторона на нескольких
web-chip-resilient = Входить и выходить в любой момент
web-chip-input = Управление
web-chip-ladder = Рейтинговые матчи
web-chip-leaderboards = Таблицы рекордов
web-chip-achievements = Достижения
web-chip-mods = Моды
web-chip-replays = Повторы
web-chip-spectators = Смотреть игры
web-chip-sync = Облачная синхронизация
web-chip-offline = Работает офлайн
web-chip-translations = Языки
web-chips-partly = Частично:
web-chips-not-yet = Пока нет:
web-chips-all = Все функции
web-how-to-play = Как играть: <a href="/download">установите Warpzone</a>, нажмите «Установить» у этой игры — и всё.
web-how-to-play-data = Как играть: <a href="/download">установите Warpzone</a>, нажмите «Установить» у этой игры, и лаунчер сам найдёт ваши собственные файлы игры.
web-how-to-play-data-optional = Как играть: <a href="/download">установите Warpzone</a>, нажмите «Установить» у этой игры, и лаунчер сам найдёт ваши собственные файлы игры, если они у вас есть.
web-matrix-legend = { $yes } да · { $partly } частично · { $no } пока нет · { $na } неприменимо · ? не указано. Наведите на значок, чтобы узнать подробности.
web-glance = Кратко
web-glance-sub = Возможности, которые мы рекомендуем для игры на { $name }. То, что пока не поддерживается, игра отмечает тем же значком, перечёркнутым, на своей обложке в лаунчере и здесь.
web-which = Какая игра что поддерживает
web-developers = Для разработчиков: <a href="{ $src }/blob/main/docs/descriptors.md#features"><code>[features]</code></a> в дескрипторе, <a href="{ $src }/blob/main/docs/integration.md">руководство по интеграции</a> и <a href="/for-ai-agents">инструкция для ИИ-агентов</a>.
web-baseline-description = Возможности, которые мы рекомендуем для игры на Warpzone, что библиотека делает для каждой из них и какая игра что поддерживает.
web-english-only = Этот документ доступен только на английском.
web-agents-formats = То же в формате Markdown: <a href="/for-ai-agents.md">/for-ai-agents.md</a> · для краулеров и агентов: <a href="/llms.txt">/llms.txt</a>
web-agents-description = Если вас попросили сделать из игры игру warpzone.gg: шаги и контрольный список.
web-legal-contact = Контакты: { $link }
web-legal-no-contact = Этот экземпляр не опубликовал контактный адрес.
web-legal-description = Что хранит этот сервис, кто это видит и как это удалить.
web-download-none = Лаунчер здесь ещё не опубликован.
web-download-sub = Лаунчер для этого сервера: он устанавливает и обновляет все игры здесь и самого себя.
web-download-android = На Android: откройте эту страницу на телефоне, нажмите Android и разрешите браузеру устанавливать приложения, когда он спросит.

# The public start page (X-Warpzone-View: public).
web-pub-nav-offers = Что она даёт
web-pub-nav-features = Рекомендуемые функции
web-pub-sign-in = Войти
web-pub-hero-1 = Одна библиотека.
web-pub-hero-2 = Каждая игра онлайн.
web-pub-lead = Warpzone — это библиотека, которую подключают игры (крейт Rust или небольшая библиотека C), и сервер, который делает всё остальное: комнаты и приватные игры, прямые соединения с ретранслятором, если они не удаются, рейтинговые лестницы, таблицы рекордов, облачная синхронизация, повторы и моды. Лаунчер устанавливает и обновляет каждую игру на её основе.
web-pub-description = Warpzone — библиотека, которая выводит игры в онлайн: комнаты, прямые соединения с ретранслятором, рейтинги, таблицы рекордов, синхронизация, повторы, моды и лаунчер.
web-pub-offers-sub = Один небольшой сервер и одна библиотека. Игра берёт то, что ей нужно, и не трогает остальное.
web-pub-o-rooms = Комнаты и приватные игры
web-pub-o-rooms-text = Публичные комнаты по языку, уровню и стилю; приватные игры по шестибуквенному коду или ссылке-приглашению.
web-pub-o-net = Прямые соединения
web-pub-o-net-text = Напрямую между игроками: сначала IPv6, затем пробивка NAT по IPv4. Если ничего не проходит, трафик несёт ретранслятор со сквозным шифрованием.
web-pub-o-ranked = Рейтинги и рекорды
web-pub-o-ranked-text = Рейтинговый подбор с оценками OpenSkill и сезонами; очки и время сравниваются по таблицам и уровням.
web-pub-o-accounts = Аккаунты и друзья
web-pub-o-accounts-text = Аккаунты без пароля и почты, по одному на контроллер, с друзьями, группами, статусом и достижениями.
web-pub-o-sync = Облачная синхронизация
web-pub-o-sync-text = Настройки, прогресс и сохранения следуют за каждым игроком на все устройства, и всё работает без сети.
web-pub-o-replays = Повторы и зрители
web-pub-o-replays-text = Матчи записываются, их можно смотреть вживую или позже и продолжить игру с любого момента.
web-pub-o-mods = Архив модов
web-pub-o-mods-text = Проверенные модераторами моды для каждой игры ставятся вместе с зависимостями, когда игрок входит в комнату с модами.
web-pub-o-launcher = Лаунчер и обновления
web-pub-o-launcher-text = Одно приложение для Linux, Windows, Steam Deck и Android устанавливает и обновляет игры, показывает изменения и входит в комнаты одним щелчком.
web-pub-features-sub = Что, по нашей рекомендации, поддерживает каждая игра на Warpzone. Каждая игра указывает, что у неё есть; чего нет — отмечено.
web-pub-games-sub = Игры на Warpzone и какие из рекомендуемых функций реализует каждая.
web-pub-games-none = Пока ни одной игры в списке.

# The private beta (2026-12-21): /beta, where the beta key is entered.
web-beta-link = Бета-ключ
web-beta-title = Закрытая бета
web-beta-text = Некоторые игры пока в закрытой бете. Бета-ключ открывает их на этом сайте; введите его в лаунчере (Настройки), чтобы устанавливать их и играть.
web-beta-placeholder = Бета-ключ
web-beta-submit = Открыть
web-beta-wrong = Этот ключ не подходит.
web-beta-on = Этот браузер в закрытой бете: показаны все игры.
web-beta-leave = Выйти из беты
