### Options and descriptions used in Settings.

extra-renderer-desc = Использует { $api } (wgpu) вместо OpenGL. Требует примерно втрое больше памяти. Попробуйте, если OpenGL отрисовывает интерфейс с ошибками. При сбое { $api } приложение вернётся к OpenGL.
extra-channel-release-desc = Стабильные выпуски подходят для ежедневного использования. В экспериментальных ночных сборках возможны сбои.
extra-theme-accessible-name = Тема: { $name }
extra-built-in = Встроенная
extra-theme-author = Автор: { $name }
extra-theme-source = Источник: { $source }
extra-system-shortcuts = Глобальные сочетания клавиш
extra-system-shortcuts-desc = Работают, даже если активно другое приложение или окно свёрнуто либо скрыто в области уведомлений.
extra-shortcut-failed = Не удалось сохранить сочетание клавиш
extra-shortcut-missing = Нажатие не зарегистрировано. Возможно, сочетание занято другим приложением. Попробуйте другое.
extra-shortcut-hold = Удерживайте также { $keys }, чтобы не перехватывать ввод в других приложениях.
extra-shortcut-occupied = Уже назначено действию «{ $command }».
extra-shortcut-press = Нажмите новое сочетание клавиш.
extra-shortcut-wait = Ожидание нажатия
extra-shortcuts-wayland = Wayland не даёт считывать нажатия в фоне. Для управления Umbra используйте мультимедийные клавиши рабочего стола.
extra-shortcuts-blocked = Система не разрешила Umbra зарегистрировать сочетания клавиш.
extra-unavailable-here = Здесь недоступно
extra-shortcut-app-conflict = Возможно, занято другим приложением
extra-reset = Сбросить

extra-shortcut-clear = Убрать
extra-shortcuts-on = Клавиши во всей системе
extra-shortcuts-focused = Только когда это окно впереди
extra-shortcuts-focused-desc = Когда впереди другое приложение, эти клавиши получает оно. «Показать или скрыть окно» всё равно работает.
themes-installed = Установленные
themes-remove = Удалить
themes-import = Добавить тему из файла
themes-top = Лучшие темы от пользователей
themes-browse = Все темы
themes-downloads = 
    { $count ->
        [one] { $count } скачивание
        [few] { $count } скачивания
        [many] { $count } скачиваний
       *[other] { $count } скачивания
    }
themes-by-and-downloads = от { $name } · { $downloads }
themes-link-install = Установить эту тему
themes-applied = Тема { $name } включена
themes-installed-toast = Установлено: { $name }
themes-removed = Удалено: { $name }
themes-remove-failed = Не удалось удалить { $name }
themes-already-included = { $name } уже есть в приложении
themes-failed-unreachable = Сайт тем недоступен. Проверьте подключение и попробуйте снова.
themes-failed-no-site = Установка тем с сайта пока недоступна.
themes-failed-not-found = Тема не найдена. Возможно, её удалили.
themes-failed-newer = Этой теме нужна более новая версия Umbra.
themes-failed-invalid = Это не файл темы.
themes-failed-save = Не удалось сохранить тему.
