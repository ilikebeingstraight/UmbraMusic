### Options and descriptions used in Settings.

extra-renderer-desc = 使用 { $api } (wgpu) 而不是 OpenGL。它大约需要三倍的内存，并且在 OpenGL 绘制不正确时很有用。如果 { $api } 无法启动，则回退到 OpenGL。
extra-channel-release-desc = 稳定版本已准备好供日常收听。每晚构建是实验性的，可能会崩溃。
extra-theme-accessible-name = 主题：{ $name }
extra-built-in = 内置
extra-theme-author = 作者：{ $name }
extra-theme-source = 来自{ $source }
extra-system-shortcuts = 系统范围的快捷方式
extra-system-shortcuts-desc = 当另一个应用程序位于前面，或者窗口最小化或位于托盘中时，这些功能可以工作。
extra-shortcut-failed = 无法保存该快捷方式
extra-shortcut-missing = 没有钥匙通过。另一个应用程序可能正在使用该快捷方式，因此请尝试其他应用程序。
extra-shortcut-hold = 也按住 { $keys }，这样就不会从其他应用程序中获取输入内容。
extra-shortcut-occupied = 已分配给“{ $command }”。
extra-shortcut-press = 按新快捷键。
extra-shortcut-wait = 等待钥匙
extra-shortcuts-wayland = Wayland 不允许应用程序在后台监视按键。使用桌面的媒体快捷方式来控制 Umbra。
extra-shortcuts-blocked = 系统不允许Umbra设置快捷方式。
extra-unavailable-here = 此处不可用
extra-shortcut-app-conflict = 另一个应用程序可能正在使用此
extra-reset = 重置

extra-shortcut-clear = 清除
extra-shortcuts-on = 使用全局快捷键
extra-shortcuts-focused = 仅当本窗口在最前面时
extra-shortcuts-focused-desc = 当别的应用在最前面时，这些按键归它用。“显示或隐藏窗口”仍然有效。
themes-installed = 已安装
themes-remove = 删除
themes-import = 导入主题文件
themes-top = 社区热门主题
themes-browse = 浏览全部主题
themes-downloads = 
    { $count ->
       *[other] 下载 { $count } 次
    }
themes-by-and-downloads = 作者 { $name } · { $downloads }
themes-link-install = 安装这个主题
themes-applied = 已换上主题 { $name }
themes-installed-toast = 已安装 { $name }
themes-removed = 已删除 { $name }
themes-remove-failed = 无法删除 { $name }
themes-already-included = { $name } 已经自带
themes-failed-unreachable = 连不上主题网站。请检查网络后再试。
themes-failed-no-site = 暂时还不能从网站安装主题。
themes-failed-not-found = 找不到这个主题。可能已被删除。
themes-failed-newer = 这个主题需要更新版本的 Umbra。
themes-failed-invalid = 这不是有效的主题文件。
themes-failed-save = 主题没保存成功。
