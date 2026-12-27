### Dialog titles, buttons and explanatory text.

dialog-clear-cache-title = Очистить кэш?
dialog-cache-freed-size = Будет освобождено { $size }.
dialog-cache-frees-space = Это освободит место.
dialog-delete-playlist-title = Удалить плейлист?
dialog-delete-playlist = Удалить плейлист
dialog-delete-upload-title = Удалить загруженный трек?
dialog-delete-upload = Удалить загруженный трек
dialog-name = Название
dialog-my-playlist = Мой плейлист
dialog-search-playlists = Поиск по плейлистам
dialog-private-desc = Приватный · виден только вам
dialog-playlist-name = Название плейлиста
dialog-description = Описание
dialog-optional-description = Добавьте описание (необязательно)
dialog-visibility = Видимость
dialog-private = Приватный
dialog-unlisted = Доступ по ссылке
dialog-public = Публичный
dialog-visibility-prompt = Без изменений. Выберите, кто может видеть плейлист.
dialog-turn-off = Отключить
dialog-stop-collaboration = Отключить совместный доступ?
dialog-stop-collaboration-desc = Участники потеряют доступ к плейлисту. Добавленные ими треки сохранятся.
dialog-collaboration-allow = Участники могут добавлять треки.
dialog-collaboration-allow-private = Участники могут добавлять треки. Приватный плейлист станет доступен по ссылке.
dialog-new-collaborators = Разрешить новых участников
dialog-new-collaborators-desc = Отключите, чтобы новые участники не могли присоединиться по ссылке.
dialog-copy-invite = Скопировать ссылку-приглашение
dialog-invite-copied = Ссылка скопирована. Открывший её сможет добавлять треки.
dialog-invite-instructions = Отправьте ссылку тем, кого хотите пригласить. Они присоединятся через YouTube Music.
dialog-invites-off = Новые участники не могут присоединиться. Чтобы получить ссылку, разрешите новых участников.
dialog-collaborators = Участники
dialog-no-collaborators = Пока никто не присоединился.
dialog-no-credits = У YouTube Music нет сведений об авторах для этого. Они есть только у треков, не у видео.
dialog-credits-failed = Не удалось загрузить сведения об авторах.
dialog-delete-playlist-body = Плейлист «{ $title }» будет удалён из вашей медиатеки YouTube Music. Это действие нельзя отменить.
dialog-delete-upload-body = Трек «{ $title }» будет удалён из ваших загрузок на YouTube Music. Это действие нельзя отменить.
dialog-download-count = Скачать ({ $count })
dialog-edit-playlist = Изменить плейлист
dialog-picture = Изображение
dialog-change-picture = Изменить изображение
dialog-remove-picture = Удалить
dialog-download-body = Осталось скачать: { $count }. Загрузка идёт в фоне, начиная с текущего трека.
dialog-download-collection-body = Осталось скачать из «{ $title }»: { $count }. Загрузка идёт в фоне, начиная с текущего трека.
dialog-add-duplicates-title = Уже в плейлисте
dialog-add-duplicates-some = Часть этих треков уже есть в «{ $title }». Добавить всё равно?
dialog-add-duplicates-body =
    { $count ->
        [one] «{ $songs }» уже есть в «{ $title }». Добавить всё равно?
        [few] { $more ->
            [0] Эти { $count } трека уже есть в «{ $title }»: { $songs }. Добавить всё равно?
           *[other] Эти { $count } трека уже есть в «{ $title }»: { $songs } и ещё { $more }. Добавить всё равно?
        }
        [many] { $more ->
            [0] Эти { $count } треков уже есть в «{ $title }»: { $songs }. Добавить всё равно?
           *[other] Эти { $count } треков уже есть в «{ $title }»: { $songs } и ещё { $more }. Добавить всё равно?
        }
       *[other] { $more ->
            [0] Эти { $count } трека уже есть в «{ $title }»: { $songs }. Добавить всё равно?
           *[other] Эти { $count } трека уже есть в «{ $title }»: { $songs } и ещё { $more }. Добавить всё равно?
        }
    }
dialog-add-anyway = Добавить всё равно
dialog-skip-duplicates = Пропустить дубликаты
dialog-move-downloads-title = umbra-music теперь называется Umbra
dialog-move-downloads-body = Скачанная музыка лежит в старой папке. Переместить её в новую?
dialog-move-downloads-from = Старая папка
dialog-move-downloads-to = Новая папка
dialog-move-downloads = Переместить в Umbra
dialog-move-downloads-keep = Оставить старую папку
dialog-move-downloads-moving = Музыка перемещается…

dialog-clear-history-title = Очистить историю прослушивания?
dialog-clear-history-body = Удалится всё, что записано о прослушиваниях на этом компьютере, для всех аккаунтов. Отменить это нельзя.
dialog-add-source-title = Добавить этот источник?
dialog-add-source = Добавить источник
dialog-theme-link-title = Установить эту тему?
dialog-theme-link-body = Umbra скачает тему { $id } из галереи тем и включит её.
dialog-theme-link-replace = Она заменит установленную тему { $name } с тем же ID.
dialog-theme-link-install = Установить тему
dialog-theme-switch-title = Сменить тему?
dialog-theme-switch-body = Включить встроенную тему { $name }?
dialog-theme-switch = Включить
dialog-add-source-body = { $name } ({ $host }) будет получать название и исполнителя треков, которые играют и идут следующими, а также скачиваемых, если включить «Скачивать из источников», и увидит ваш IP-адрес или адрес прокси. Umbra не даёт и не проверяет источники. Добавляйте только те, которым доверяете и которыми вправе пользоваться.
dialog-lyrics-title = Поиск текста
dialog-lyrics-field-title = Название
dialog-lyrics-hint-title = Название трека
dialog-lyrics-field-artist = Исполнитель
dialog-lyrics-hint-artist = Имя исполнителя
dialog-lyrics-field-album = Альбом
dialog-lyrics-hint-album = Необязательно
dialog-lyrics-field-duration = Длительность
dialog-lyrics-hint-duration = например, 3:45
dialog-lyrics-search = Найти
dialog-lyrics-import = Из файла…
dialog-lyrics-searching = Поиск…
dialog-lyrics-no-results = Текст не найден. Измените название или исполнителя или возьмите из файла.
dialog-lyrics-import-empty = В этом файле нет подходящего текста.
dialog-lyrics-import-failed = Не удалось прочитать файл: { $error }
dialog-lyrics-import-too-large = Файл слишком большой для текста песни (больше { $limit } МБ).
dialog-lyrics-import-not-utf8 = Файл не в UTF-8 или UTF-16, поэтому текст не прочитать.
dialog-lyrics-search-failed = Не удалось связаться с сервисами текстов. Проверьте подключение и попробуйте снова.
dialog-lyrics-file-filter = Тексты песен
lyrics-source-local-file = Свой файл
dialog-lyrics-lines = 
    { $count ->
        [one] { $count } строка
        [few] { $count } строки
        [many] { $count } строк
       *[other] { $count } строки
    }
dialog-export-playlist = Экспорт плейлиста
dialog-export-csv = Сохранить в CSV…
dialog-export-json = Сохранить в JSON…
dialog-export-extension = Для этого формата нужно расширение .{ $extension }.
