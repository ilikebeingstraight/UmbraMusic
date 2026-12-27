### Settings: the page's categories, sections, rows and their descriptions.
###
### Each line is a message: its id, then `=`, then the text. Translate the text only.
### Keep { $name }-style variables as they are; they can go anywhere in the sentence.
### The descriptions under a setting say what it does in a sentence or two; buttons and
### row titles have less room, so keep those short.

## The page and its categories

settings-playback = 播放
settings-lyrics = 歌词
settings-appearance = 外观
settings-connections = 连接
settings-account = 账号
settings-general = 常规
settings-keyboard-shortcuts = 键盘快捷键
settings-about = 关于
settings-content-and-ratings = 内容与分级
settings-advanced = 高级
# The headings the categories are grouped under, down the side.
settings-group-listening = 收听
settings-group-look = 外观
settings-group-accounts = 账号
settings-group-app = 应用
# Above the settings a search finds, where a category's name goes otherwise.
settings-search-results = 搜索结果
# Sections: what's shown (Content & ratings), and light or dark and the accent (Themes).
settings-content = 内容
settings-colours = 颜色
settings-no-match = 没有与“{ $query }”匹配的设置
settings-title = 设置
settings-search-box = 搜索设置
settings-clear = 清除
# A button above the settings, there while one changed here waits for the next start.
settings-restart-to-apply = 重启后应用

## Account

settings-signed-in-desc = 使用 Google 登录。您的主页、图书馆和点赞都来自此帐户。在 Windows 凭证管理器中加密保存。
settings-signed-in-desc-system = 使用 Google 登录。您的主页、图书馆和点赞都来自此帐户。保存在系统密钥环中；如果用不了，就保存在只有你能读取的文件里。
settings-sign-out = 退出
settings-channel = 频道
settings-channel-desc = 您的 Google 帐户及其管理的每个 YouTube 频道都有自己的库、喜欢、历史记录和推荐。
settings-not-signed-in = 未登录
settings-not-signed-in-desc = 登录以获取您的主页、图书馆和点赞。
settings-sign-in-with-google = 使用 Google 登录
settings-sign-in-finish = 在打开的窗口中完成登录。
settings-no-channel = { $name }（无通道）
settings-another-channel = 另一个频道
settings-channel-not-during-transfer = 传输运行时不会
settings-switching = 切换…

## Playback

settings-autoplay = 自动播放
settings-autoplay-desc = 当队列结束时继续播放类似的歌曲。
settings-pick-up-queue = 接着另一台设备听
settings-pick-up-queue-desc = 如果这里没有在播放，Umbra 会接上你在手机或其他设备上最后听的歌。需要 Premium。
settings-resume-on-open = 打开 Umbra 时继续播放
settings-resume-on-open-desc = 从上次停下的地方播放最后那首歌，Umbra 随电脑启动时也一样。
settings-smart-shuffle = 智能随机播放
settings-smart-shuffle-desc = 随机播放时，Umbra 每三首插入一首相似的歌。关掉随机播放后它们会去掉。
settings-gapless-playback = 歌曲之间不停顿
settings-gapless-playback-desc = 本来连在一起的歌（比如现场专辑）直接接着播。
settings-crossfade-songs = 歌曲混合过渡
settings-crossfade-songs-desc = 上一首慢慢变小，下一首同时慢慢变大。
settings-crossfade-length = 过渡时长
settings-crossfade-when-skipping = 切歌时也混合过渡
settings-crossfade-when-skipping-desc = 返回上一首或自己选歌仍然马上切换。
settings-skip-silence = 跳过结尾的静音
settings-skip-silence-desc = 歌曲后半段安静几秒时，直接播下一首。长静音后的隐藏曲目也会跳过。
settings-keep-screen-on = 播放音乐时保持屏幕常亮
settings-keep-screen-on-desc = 播放歌曲时屏幕不熄灭。
settings-hide-explicit-songs = 隐藏露骨歌曲
settings-hide-explicit-songs-desc = 标 E 的歌不再显示和播放。正在播的那首会播完。
settings-show-podcasts = 显示播客
settings-show-podcasts-desc = 在主页、搜索和媒体库里显示播客。
settings-show-comments = 显示评论
settings-show-comments-desc = 在歌词旁边显示大家对这首歌的评论。登录后还能发评论和点赞。
settings-use-youtubes-restricted-mode = YouTube 更严格过滤
settings-use-youtubes-restricted-mode-desc = 除了标 E 的歌，YouTube 还会隐藏它认为不合适的其他内容。对之后打开的页面生效。

## Song ratings

settings-song-ratings = 歌曲评分
settings-ratings-player-button = 播放器中的“不喜欢”按钮
settings-ratings-player-button-desc = 在心形旁边显示大拇指向下按钮。
settings-ratings-list-icons = 歌曲列表中的评级图标
settings-ratings-list-icons-desc = 在持续时间旁边显示评分。将鼠标悬停在未评级的歌曲上即可显示其“赞”按钮。
settings-ratings-dim-disliked = 昏暗不喜欢的歌曲
settings-ratings-dim-disliked-desc = 不喜欢的歌显示为灰色。
settings-ratings-skip-disliked = 点不喜欢后跳过这首歌
settings-ratings-skip-disliked-desc = 点了不喜欢就马上播下一首。“一起听”时大家跟着主持人。
settings-ratings-dislike-notices = 不喜欢通知
settings-ratings-dislike-notices-desc = 保存或取消不喜欢时显示简短提示。
settings-ratings-unlike-notices = 可撤销取消点赞
settings-ratings-unlike-notices-desc = 取消点赞后短暂显示“撤销”按钮。
settings-ratings-safe-likes = 保护我的点赞
settings-ratings-safe-likes-desc = 要长按爱心才能取消点赞，避免误触。
settings-ratings-hold-to-remove = 长按多久

## Sound

settings-sound = 声音
settings-volume-normalization = 每首歌音量一致
settings-logarithmic-volume = 小音量调得更细
settings-logarithmic-volume-desc = 音量滑块上给小音量留更多位置。
settings-fade-when-pausing = 暂停时淡出音量
settings-fade-when-pausing-desc = 暂停时音乐慢慢变小，继续时慢慢变大。
settings-high-quality-audio = 最佳音质
settings-high-quality-audio-desc = 需要 YouTube Premium，更费流量。下一首开始生效。
settings-output-device = 播放到
settings-output-device-desc = 选择在哪播放：扬声器、耳机，或 Wi-Fi 里的音箱（需开启“在你的网络上寻找音箱”）。
settings-output-device-desc-system = 选择在哪播放：扬声器、耳机，或 Wi-Fi 里的音箱（需开启“在你的网络上寻找音箱”）。
settings-this-computer = 这台电脑
settings-on-your-network = 在你的网络上
settings-playing-on = 正在 { $name } 上播放
# The player bar's "Play on" button, with speakers picked that aren't playing (not found yet, or let go of while nothing plays).
settings-play-on-picked = 播放设备：{ $name }
settings-connecting-to = 正在连接到 { $name }…
settings-couldnt-play-on = 无法在 { $name } 上播放：改在这台电脑上播放
settings-windows-default = Windows 默认
settings-system-default = 系统默认
settings-not-connected = { $name }（未连接）
settings-normalization-off-desc = 歌曲播放时的声音与制作时一样大声。 “正常”使它们全部达到同一水平，而“安静”则使它们达到相同的较低水平。
settings-normalization-normal-desc = 歌曲以相同的音量播放：大声的歌曲被调低，如 YouTube Music，而安静的歌曲则调高 6 dB。
settings-normalization-quiet-desc = 歌曲以相同的较低音量播放：大声的歌曲进一步降低，因此安静的歌曲很少需要调高。
# After the level's description, while a song plays: what normalization does to it. { $db } is a number of decibels, such as 3.2.
settings-normalization-song-no-figure = 此歌曲：YouTube 未提供响度数据，将按原样播放。
settings-normalization-song-level = 此歌曲：已处于目标音量。
settings-normalization-song-up = 此歌曲：已提高 { $db } dB。
settings-normalization-song-down = 此歌曲：已降低 { $db } dB。
settings-headphone-crossfeed = 耳机左右声音更柔和
settings-headphone-crossfeed-desc = 每只耳朵能听到一点另一边的声音，像在房间里听音箱。声音只从一边来时听着更舒服。
settings-mono-audio = 单声道音频
settings-mono-audio-desc = 两只耳朵听到全部声音。适合只戴一只耳机，或一只耳朵听得更清楚的人。
settings-balance = 平衡
settings-balance-desc = 让左边或右边更大声。
settings-centre = 中心

## Equalizer

settings-equalizer = 均衡器
settings-equalizer-desc = 调大或调小低音、中音和高音。只影响听感，不改下载的文件。
settings-preset = 预设
settings-custom = 自定义
settings-equalizer-preset = 均衡器预设
# The equalizer's presets.
settings-eq-flat = 平直
settings-eq-bass-boost = 低音增强
settings-eq-treble-boost = 高音增强
settings-eq-vocal = 人声
settings-eq-rock = 摇滚
settings-eq-pop = 流行
settings-eq-electronic = 电子
settings-eq-acoustic = 原声
settings-eq-classical = 古典
settings-eq-late-night = 深夜
# Not shown: words a search in Settings finds the equalizer by.
settings-equalizer-search-words = 均衡器频段低音中高音频率
settings-prevent-clipping = 避免破音
settings-prevent-clipping-desc = 整体调小一点，让增强过的歌不破音。
settings-0-db = 0 分贝

## Speed and effects

settings-playback-speed = 速度与效果
settings-playback-speed-desc = 让歌曲变快、变慢、变高、变低或带回声。下次启动 Umbra 时全部恢复正常。
settings-speed = 速度
settings-keep-pitch = 保持音高
settings-keep-pitch-desc = 加快或放慢，但不会变高或变低。关闭后，音高会随速度变化，像唱片一样。
settings-transpose = 变调
settings-transpose-desc = 在保持相同速度的情况下按半音升高或降低音调。12 为一个八度。
settings-reverb = 混响
settings-reverb-desc = 歌曲听起来像在房间或大厅中演奏。只有您能听到：下载文件不会包含该效果。
settings-reverb-room-size = 空间大小
settings-reverb-room = 房间
settings-reverb-hall = 大厅
settings-reverb-big-hall = 大礼堂
settings-playback-speed-jam-note = 当你陷入困境时恢复正常，这样每个人都会听到同一首歌。

## Music videos

settings-music-videos = 音乐视频
settings-songs-not-videos = 播放歌曲，而不是音乐视频
settings-songs-not-videos-desc = 如果音乐视频也有普通歌曲版，Umbra 播歌曲版：没有片头和说话。
settings-show-music-videos = 显示音乐视频
settings-show-music-videos-desc = 显示视频，用视频自己的声音，但没有歌词。
settings-video-quality = 视频质量
settings-video-quality-desc = 数字越大越清晰，但要求电脑更快。1080p 的负担约是 720p 的三倍。
settings-ambient-light = 环境光
settings-ambient-light-desc = 播放器随视频颜色发光。
settings-animated-covers = 动画封面
settings-animated-covers-desc = 有些专辑封面播放时会动。为了找到它们，Umbra 会把每首歌的歌名和歌手发给 Apple Music。
settings-hide-videos-in-search = 隐藏搜索中的视频
settings-hide-videos-in-search-desc = 搜索只显示歌曲、专辑、歌手和播放列表。
settings-skip-non-music-parts = 跳过非音乐部分
settings-skip-non-music-parts-desc = 跳过音乐视频里的说话和广告。这些片段由 SponsorBlock 社区标记。

## Lyrics

settings-romanization = 显示读音
settings-romanization-desc = 用拉丁字母标出日语、韩语、中文、俄语等歌词的读音，方便跟唱。
settings-translation = 翻译歌词
settings-translation-desc = 在每行下面显示翻译。翻译来自歌词本身、Unison 或 Google。
settings-translate-into = 翻译语言
settings-lyrics-look = 歌词样式
settings-lyrics-look-desc = 歌词用另一个主题的样式，应用其他部分不变。
settings-text-size = 文字大小
settings-text-size-desc = 把歌词调大或调小。
settings-larger = 更大
settings-smaller = 较小
settings-line-weight = 字的粗细
settings-line-weight-desc = 歌词有多粗。
settings-theme-default = 主题默认
settings-weight-light = 细
settings-weight-regular = 常规
settings-weight-medium = 中等
settings-weight-semibold = 半粗
settings-weight-bold = 粗体
settings-weight-extra-bold = 特粗
settings-translation-size = 译文大小
settings-translation-size-desc = 翻译和读音相对歌词有多大。
settings-quick-line-changes = 快速切换歌词行
settings-quick-line-changes-desc = 下一行更快跳到位。
settings-lyrics-full-frame-rate = 超流畅歌词
settings-lyrics-full-frame-rate-desc = 歌词按屏幕能达到的最流畅效果滚动。会更耗电。

## Lyrics timing

settings-lyrics-timing = 歌词时间轴
settings-timing-offset = 所有歌词
settings-timing-offset-desc = 让歌词晚点 (+) 或早点 (−) 出现。
settings-word-synced-trim = 逐字点亮的歌词
settings-word-synced-trim-desc = 只调这类歌词，叠加在上面的设置上。
settings-line-synced-trim = 逐行点亮的歌词
settings-line-synced-trim-desc = 只调这类歌词，叠加在第一项设置上。
settings-later = 稍后
settings-earlier = 早些时候

## Lyrics sources

settings-netease-source-desc = 按歌名、艺人和时长在网易云音乐上查找歌曲。对中文歌曲表现出色，通常还提供中文翻译和罗马音。
settings-lyrics-sources = 歌词来源
settings-lyrics-sources-note = 按此顺序尝试。关闭其中一项即可跳过它；歌词下方的工具栏会为单首歌曲选择不同的歌词。
settings-lower = 降低
settings-higher = 更高

## Appearance

settings-mode-desc-windows = 任何主题的浅色或深色页面。系统遵循Windows的应用程序模式。现在播放仍然是黑暗的，在专辑封面上。
settings-mode-desc = 任何主题的浅色或深色页面。系统遵循您的系统设置。现在播放仍然是黑暗的，在专辑封面上。
settings-mode = 模式
settings-accent-desc-file = 遵循 theme.conf 中的颜色：重音、文本以及背景（如果您愿意）。保存文件，应用程序将在几秒钟内运行。 wallust 或 pywal 也可以写。
settings-accent-desc-windows = 主题的颜色、您的 Windows 强调色、颜色文件或您选择的颜色。
settings-accent-desc = 主题的颜色、颜色文件或您选择的颜色。
settings-accent-colour = 强调色
settings-edit-file = 编辑文件
settings-custom-accent-colour = 自定义强调色
settings-accent-coloured-controls = 强调色控件
settings-accent-coloured-controls-desc = 播放按钮和音量滑块采用强调色，就像进度线一样。
settings-always-show-seek-knob = 进度条上一直显示圆点
settings-always-show-seek-knob-desc = 否则只在鼠标指向进度条时显示。
settings-centered-search-bar = 居中搜索栏
settings-centered-search-bar-desc = 把搜索框放在顶部中间。
settings-animated-background = 动画背景
settings-animated-background-desc = 背景里的专辑封面缓缓移动。不是每个主题都有。
settings-background-speed = 背景速度
settings-background-speed-desc = 背景移动的快慢。
settings-faster = 更快
settings-slower = 更慢
settings-background-brightness = 背景亮度
settings-background-brightness-desc = 背景专辑封面的亮度。
settings-brighter = 更亮
settings-darker = 更暗
settings-animation-speed = 动画速度
settings-animation-speed-desc = 页面、菜单和面板移动及淡入的速度。歌词仍与歌曲保持同步。100% 为主题默认速度。
settings-smooth-scrolling = 平滑滚动
settings-smooth-scrolling-desc = 鼠标滚轮每一格平滑滑动。关闭后每格立即滚动。触控板在两种情况下滚动方式相同。
settings-flat-background = 纯色背景
settings-flat-background-desc = 用纯色代替专辑封面。
settings-flat-background-colour = 背景颜色
settings-frosted-glass = 磨砂玻璃
settings-frosted-glass-desc = 菜单会模糊后面的内容。
settings-classic-title-bar = 经典标题栏
settings-classic-title-bar-desc = 窗口按钮恢复成 2.0.2 之前的样子：方块排在右上角，而不是嵌在凹槽里。正在播放的按钮和账号按钮回到它们旁边。
settings-pulse-with-the-music = 与音乐一起脉动
settings-pulse-with-the-music-desc = 背景跟着节拍动。不是每个主题都有。
settings-visualizer = 可视化
settings-visualizer-desc = 正在播放底部的条形会随音乐起伏，使用强调色。
settings-dim-bright-covers = 昏暗明亮的封面
settings-dim-bright-covers-desc = 把太亮的专辑封面调暗，让上面的字看得清。
settings-font = 字体
settings-font-desc = 对于整个应用程序和歌词。此电脑上安装的任何字体都可以使用，例如专为您的语言而设计的。
settings-themes = 主题
settings-themes-note = 从 Better Lyrics 社区主题移植。每一个都重新设计了背景、歌词、封面、播放器栏和应用程序的其余部分，上面的每一个设置都适用于所有这些。
settings-zoom = 整体大小
settings-zoom-desc = 放大或缩小文字和按钮。按 Ctrl 和 + 或 − 效果相同。
settings-window-material-desc = Windows 11 的材料位于页面后面，代替主题背景。
settings-window-material-desc-needs-opengl = Windows 11 的材料在页面后面。需要 OpenGL，而不是 Vulkan。
settings-window-material = 窗户材质
settings-window-material-restart-desc = 窗口从下一次开始时获取新材料。
settings-themes-font = 主题的字体
settings-installed-on-this-pc = 已安装在此电脑上
settings-looking-for-fonts = 正在寻找字体...

## Mini player

settings-pill-mini-player-desc = 实验性的。一个小药丸，当您指向它时就会显示其控件。双击它可查看完整窗口。
settings-pill-mini-player-desc-needs-opengl = 实验性的。一个小药丸，当您指向它时就会显示其控件。需要 OpenGL，而不是 Vulkan。
settings-mini-player = 迷你播放器
settings-pill-mini-player = 药丸迷你播放器
settings-mini-autohide = 自动隐藏控件
settings-mini-autohide-desc = 歌词模式下，顶栏和播放控件滑开，只留下歌词。指向迷你播放器时它们会回来。
settings-mini-pill-extended = 歌词模式下保持药丸展开
settings-mini-pill-extended-desc = 显示歌词时，迷你播放器保持悬停时的宽度，一行有更多空间。指向它仍会显示控件。
settings-mini-cover-bg = 封面背景
settings-mini-cover-bg-desc = 歌曲封面铺满迷你播放器卡片，在歌词和控件后面变暗。
settings-mini-cover-blur = 封面模糊度
settings-mini-cover-opacity = 封面不透明度
settings-keep-on-top = 保持领先
settings-keep-on-top-desc = 迷你播放器位于其他窗口之上。
settings-pill-mini-player-restart-desc = 迷你玩家从下一次开始就会改变风格。
settings-keep-on-top-wayland = 在 Wayland 上保持在最前
settings-keep-on-top-wayland-desc = Wayland 不允许应用把窗口保持在其他窗口之上，所以应用会通过 XWayland 打开。那里的触控板滚动不会惯性滑动，分数缩放时文字可能更糊。
settings-keep-on-top-wayland-restart-desc = 窗口从下次启动起改变。

## App icon

settings-app-icon-note-linux = 更改应用程序菜单、窗口和托盘中的图标
settings-app-icon-note = 更改窗口、任务栏、托盘和开始菜单上的图标
settings-app-icon = 应用程序图标
settings-preview = 预览
settings-preview-desc = 它在任务栏和托盘中的外观。
settings-app-icon-named = 应用程序图标：{ $name }
# The app icons' names. "Umbra" and "Noir" stay as they are.
settings-app-icon-eclipse = 日食
settings-app-icon-smoke = 烟雾
settings-app-icon-midnight = 午夜
settings-app-icon-silver = 银色

## Connections

settings-stream-deck = Stream Deck
settings-stream-deck-desc = 让这台计算机上的 Stream Deck 插件控制播放。
settings-lastfm-connected = 将您所玩的内容记录到 { $name } 的个人资料中。
settings-lastfm-allow = 允许在浏览器中打开的 Last.fm 页面上使用 Umbra。
# After "Last.fm: ", when signing in wasn't allowed on that page in time.
settings-lastfm-not-allowed = Last.fm 未在规定时间内获得授权
settings-lastfm-desc = 将您播放的内容记录到您的 Last.fm 个人资料中。
# When this copy of Umbra was built without a Last.fm API key, as builds from source are.
settings-lastfm-unavailable = 此 Umbra 构建中无法使用 Last.fm。
# A notice when Last.fm no longer accepts the saved sign-in, for example after an update.
settings-lastfm-signed-out = Last.fm 已将您退出登录。请在设置中重新连接以继续记录听歌记录。
settings-disconnect = 断开连接
settings-connect = 连接
settings-listenbrainz-connected = 正在将您播放的内容发送到 { $name } 的个人资料。
# When connected to a server other than listenbrainz.org. { $server } is its host name, such as "music.example.com".
settings-listenbrainz-connected-server = 正在将您播放的内容发送到 { $server } 上 { $name } 的个人资料。
settings-listenbrainz-desc = 将您玩的内容发送到您的 ListenBrainz 个人资料。
settings-user-token = 用户令牌
settings-listenbrainz-token-hint = 粘贴您的 ListenBrainz 用户令牌
settings-listenbrainz-token-link = 在 Listenbrainz.org 上获取您的令牌
# After "ListenBrainz: ", when Connect is pressed.
settings-listenbrainz-token-missing = 请先粘贴您的用户令牌
settings-listenbrainz-token-refused = ListenBrainz 未接受该令牌
settings-listenbrainz-server = 服务器
settings-listenbrainz-server-hint = ListenBrainz 可留空，或粘贴其他服务器的 API 地址
# After "ListenBrainz: ", when the Server field isn't a web address.
settings-listenbrainz-server-invalid = 服务器应为网址，例如 https://music.example.com/apis/listenbrainz/1
# After "ListenBrainz: ", when the Server address answers, but not as a ListenBrainz API.
settings-listenbrainz-not-a-server = 该服务器地址未按 ListenBrainz API 方式响应

## Language

# { $language } is the system's language, in its own name.
settings-language-system = 跟随系统（{ $language }）
settings-language = 语言
settings-language-desc = 菜单和按钮的语言。
settings-language-restart-desc = 下次打开应用时将使用新的语言。

## Song info: the language and country YouTube Music answers in. Separate from Language above.

settings-song-info = 歌曲信息
settings-song-info-language = 歌曲信息语言
settings-song-info-language-desc = 歌曲标题、歌手和专辑名称以及 YouTube Music 内容分区的语言，取决于是否有相应翻译。
settings-song-info-country = 排行榜和推荐的国家/地区
settings-song-info-country-desc = 排行榜和推荐内容所面向的国家/地区。

## Window

settings-window = 窗口
settings-open-on = 启动页
settings-open-on-desc = 打开 Umbra 时先看到什么。媒体库的大多数页面需要登录。
settings-home = 首页
settings-close-to-tray-desc-linux = 在托盘中保留图标。单击 × 隐藏窗口并保持音乐播放。图标的菜单可以将其恢复、隐藏或退出。单击系统媒体控件中的歌曲也会将其恢复，然后按 Ctrl+Q 退出。
settings-close-to-tray-desc = 音乐继续，Umbra 在时钟旁留一个小图标。点图标可重新打开窗口。
settings-close-to-tray = 关闭窗口后继续播放
settings-autostart = 随电脑启动
settings-autostart-desc = 选“时钟旁”会同时开启“关闭窗口后继续播放”。
settings-autostart-off = 关闭
settings-autostart-window = 在窗口中
settings-autostart-minimized = 最小化
settings-autostart-tray = 时钟旁
settings-autostart-failed = 无法更改开机启动设置：{ $error }
settings-tray-click-plays = 点小图标暂停
settings-tray-click-plays-desc = 单击时钟旁的图标播放或暂停，双击打开或隐藏窗口。
settings-song-notifications-desc = 你在用别的应用时，简短提示当前歌曲。
settings-song-notifications-unavailable = 需要安装的应用程序：Windows 仅在“开始”菜单中显示来自应用程序的通知。
settings-song-notifications = 换歌时通知我
settings-close-to-tray-restart-desc = 在Wayland上，窗口只能隐藏在托盘中，并在重新启动后返回。直到那时×将其最小化。
settings-title-bar = 标题栏
settings-title-bar-desc = 谁绘制窗口的标题栏和按钮。自动使用 Umbra，桌面不绘制（GNOME 在 Wayland 上）。
settings-title-bar-restart-desc = 标题栏从下次开始时发生变化。
settings-collapse-sidebar = 窄侧栏
settings-collapse-sidebar-desc = 左侧只显示图标。
settings-draw-with = 用{ $api }抽奖
settings-renderer-restart-desc = 应用程序从下次开始时使用新的渲染器进行绘制。
settings-disable-rtss = 禁用 RTSS 悬浮窗
settings-disable-rtss-desc = 阻止 RivaTuner Statistics Server 在此窗口上显示 FPS 和硬件监控悬浮窗。
settings-rtss-restart-desc = RTSS 悬浮窗设置将在下次启动时生效。

## Downloads

settings-downloads = 下载
settings-downloads-note = 可以在歌曲菜单里下载单曲，或在页面上下载整张专辑或整个播放列表。下载后没网也能听。
settings-download-folder = 下载文件夹
settings-change = 改变
settings-open = 打开
settings-download-liked = 下载我点赞的歌
settings-download-liked-desc = 你点赞的歌都存到本机。需要登录。一首歌约 4 MB。
settings-folder-per-list = 每张专辑或播放列表单独一个文件夹
settings-folder-per-list-desc = 同一专辑或播放列表的歌存在自己的文件夹里。已有的歌不移动。
settings-file-lyrics = 歌词和歌曲一起保存
settings-file-lyrics-desc = 这样其他音乐应用也能显示歌词。
settings-file-lyrics-synced = 带时间
settings-file-lyrics-plain = 仅歌词
settings-file-lyrics-off = 无
settings-file-format = 文件类型
settings-file-format-desc = AAC 几乎哪里都能播。Opus 音质稍好，但有些设备播不了。用于新下载。
settings-file-format-aac = AAC (.m4a)
settings-file-format-opus = Opus (.opus)
settings-no-opus = 歌曲没有 Opus 时
settings-no-opus-desc = 少数歌曲只有 AAC。
settings-no-opus-aac = 保存为 AAC
settings-no-opus-skip = 跳过

## Network

settings-network = 网络
settings-backup-stream = 歌曲停止时使用备用流
settings-backup-stream-desc = 登录后，如果 YouTube 为验证你是否为机器人而停止播放歌曲（使用 VPN 时可能发生），则使用包含视频的流播放。会消耗更多流量。
settings-local-network = 在你的网络上寻找音箱
settings-local-network-desc = 查找 Wi-Fi 里的 AirPlay 和 Chromecast 音箱。防火墙可能会问一次是否允许 Umbra 这么做。
settings-local-network-hint = 防火墙可能会询问是否放行此应用
settings-airplay-searching = 正在寻找音箱…
settings-speakers-searching-more = 正在继续寻找…
settings-speakers-none = 没有找到音箱
settings-backup-stream-prompt-title = 播放已停止
settings-backup-stream-prompt-body = YouTube 为验证你是否为机器人而停止了这首歌。使用 VPN 时可能发生。备用流可以继续播放，但它包含视频，因此会消耗更多流量。
settings-backup-stream-prompt-enable = 启用并重试
settings-backup-stream-prompt-settings = 设置
settings-backup-stream-prompt-dismiss = 暂不
settings-proxy = 代理
settings-proxy-use-system = 使用 Windows 设置
settings-proxy-use-system-system = 使用系统设置
settings-proxy-off = 不使用代理
settings-proxy-desc = 发送 Umbra 通过代理获取的所有内容：歌曲、歌词、登录并一起收听。
settings-proxy-windows-uses = Windows 设置为使用 { $proxy }。
settings-proxy-windows-none = Windows 未设置为使用代理，因此 Umbra 直接连接。
settings-proxy-environment-sets = 环境设置{ $proxy }。
settings-proxy-environment-none = 没有设置HTTPS_PROXY或ALL_PROXY，所以Umbra直接连接。
settings-windows-proxy = Windows代理
settings-system-proxy = 系统代理
settings-proxy-address = 代理地址
settings-address = 地址
settings-saved = 已保存
settings-save = 保存
settings-proxy-password-note = 地址中的密码保存在 Windows 凭证管理器中。
settings-proxy-password-note-system = 地址中的密码保存在系统密钥环中；如果用不了，就保存在只有你能读取的文件里。
settings-checking = 正在检查……
settings-proxy-test-desc = 检查 YouTube Music 是否通过此设置应答。
settings-test-connection = 测试连接
settings-test = 测试
settings-test-working = 工作：YouTube Music 在 { $ms } 毫秒内应答。
settings-test-failed = 未连接：{ $error }
# Under the proxy address, when it isn't one.
settings-proxy-not-an-address = 这不是代理地址，例如 http://127.0.0.1:8080
settings-proxy-scheme = 请使用 http:// 或 socks5:// 地址
settings-proxy-no-host = 地址缺少主机
settings-proxy-no-port = 地址缺少端口，例如 :8080
# After "Didn't connect: ", why the proxy didn't work. { $address } is its host and port.
settings-proxy-not-answering = { $address } 无响应。代理正在运行吗？
settings-proxy-timed-out = 代理未在规定时间内响应。
settings-proxy-sign-in-refused = 代理未接受用户名或密码。
settings-proxy-not-found = 找不到该代理的地址。
settings-proxy-restart-desc = 下次启动时将使用新的代理设置。

## Storage

settings-cache-cleared = 缓存已清除：{ $size } 已释放
# How much the cache takes up, or a clear freed. { $size } is a number, such as 12 or 1.4.
settings-size-mb = { $size } MB
settings-size-gb = { $size } GB
settings-size-under-mb = 小于 1 MB
settings-storage = 存储
settings-clearing = 正在清理……
settings-measuring = 测量……
settings-cache = 缓存
settings-clear-cache = 清除缓存

## Keyboard shortcuts

settings-play-pause = 播放/暂停
settings-space = 空间
settings-next-previous-song = 下一首/上一首歌曲
settings-ctrl = Ctrl
settings-volume-up-down = 音量增大/减小
settings-shortcut-seek = 在歌曲中后退 / 前进 5 秒
settings-shortcut-command-palette = 命令选项板：页面、设置、播放列表和操作
settings-search = 搜索
settings-shortcut-find-in-list = 在歌曲列表中查找
settings-shift = 转变
settings-lyrics-and-now-playing = 歌词并正在播放
settings-shortcut-queue = 显示 / 隐藏播放队列
settings-shortcut-full-screen = 全屏正在播放：歌词或视频
settings-shortcut-video-fill = 全屏视频：填满屏幕或适合屏幕
settings-mini-player-on-off = 迷你播放器开/关
settings-back-forward = 后退/前进
settings-alt = 替代
settings-shortcut-back-forward-mouse = 用鼠标后退/前进
settings-side-buttons = 侧面按钮
settings-refresh-the-page = 刷新页面
settings-f5-ctrl-r = F5 / Ctrl + R
settings-zoom-in-out = 放大/缩小
settings-shortcut-zoom-reset = 缩放回 100%
settings-shortcut-leave = 保持全屏，现在播放或选择
settings-esc = 退出

## Updates

settings-updates = 更新
settings-updates-dev-build = 更新仅适用于已安装或便携式应用程序（这是开发版本）。
settings-checking-for-updates = 正在检查更新...
settings-up-to-date = 您使用的是最新版本 ({ $version })。
settings-update-downloading = 正在下载{ $version }…{ $percent }%
settings-update-ready = { $version } 版本已准备就绪。它会在您关闭 Umbra 时安装。
settings-update-available = 版本 { $version } 已发布。 { $step }
settings-update-failed = 无法检查更新：{ $error }
settings-update-rate-limited = GitHub 正在限制你所在网络的更新检查。请在 { $minutes } 分钟后再试。
settings-version = 版本 { $version }。
settings-update-channel = 更新频道
settings-nightly = 每晚
settings-stable = 稳定
settings-status = 状态
settings-restart-to-update = 重新启动以更新
settings-download = 下载
settings-check-now = 立即检查
settings-another-copy = 另一份
settings-another-copy-desc = Umbra 也是从 { $kind } 安装的。要删除该副本，请运行 { $cmd }
# { $kind } above, for the copy from the .deb, the .rpm or the Arch package (install.sh stays as it is).
settings-another-copy-deb = .deb 包
settings-another-copy-arch = Arch 包
settings-another-copy-rpm = .rpm 包
settings-whats-new = 最新消息
settings-whats-new-in = { $version } 的新功能

## About

settings-about-tagline = 快速、本机 YouTube Music 客户端。
settings-copy = 复制
settings-copy-version-tip = 双击以复制版本
settings-version-copied = 已复制版本
settings-log-files = 日志文件
settings-log-files-desc = 本次运行的 umbra.log 和上次运行的 umbra.prev.log，可用于附在错误报告中。
settings-about-lyrics-sources = Better Lyrics API：LRCLIB、QQ、KuGou 和 Better Lyrics TTML
settings-about-themes-credit = 改编自Better Lyrics主题商店；每张卡都归功于其创造者
settings-background = 背景
settings-about-background-credit = Kawarp 的端口，麻省理工学院 © Better Lyrics
settings-fonts-and-icons = 字体和图标
settings-about-fonts-credit = Inter、DM Sans、Google Sans Flex、Figtree、Instrument Sans, Plus Jakarta Sans (SIL OFL 1.1) • Lucide (ISC)
settings-shuffle-unplayed-albums = 只随机播放还没听过的歌
settings-shuffle-unplayed-albums-desc = 专辑听到一半打开随机播放时，听过的歌不会再播。
settings-crossfade-style = 过渡方式
settings-crossfade-style-desc = 匀速、两头柔和，或中途切换低音。
settings-double-click-play-desc = 单击只是选中歌曲，双击才播放。
settings-volume-step-desc = 滚轮滚一格或按一次键时音量变化多少。
settings-pinned-devices = 在两个设备间切换
settings-pinned-devices-desc = 选两个设备（比如耳机和扬声器），用快捷键来回切换。按键在“键盘快捷键”里设置。
settings-playlist-suggestions-desc = 在播放列表末尾推荐合适的歌，一点就能添加。
settings-home-music-videos-desc = 主页也会推荐音乐视频。
settings-widescreen-home-videos-desc = 主页上的视频用宽图而不是方图。
settings-keep-downloaded-playlists = 已下载的播放列表自动更新
settings-keep-downloaded-playlists-desc = 以后加进已下载播放列表的歌也会下载。需要登录。
settings-kept-cleanup = 移出播放列表的歌也删掉
settings-kept-cleanup-desc = 歌曲移出保持下载的播放列表，或开着“下载我点赞的歌”时取消点赞，就删除文件。你自己下载的歌保留。
settings-folder-per-artist = 按歌手整理专辑
settings-folder-per-artist-desc = 专辑文件夹放进歌手文件夹。需先开启上面的设置。已有专辑不移动。
settings-file-format-mp3-desc = MP3 所有设备都能播，但音质稍差、占地更大。用于新下载。
settings-audio-cache = 记住播过的歌
settings-audio-cache-desc = 再听同一首歌时不用重新加载。关掉后，已存的歌会留到你清除缓存。
settings-history = 记录我听过什么
settings-history-desc = 用于你自己的统计。只存在这台电脑上，不会发到任何地方。
settings-roman-only = 只显示读音
settings-roman-only-desc = 有读音时隐藏原文那一行。
settings-skip-translation-desc = 这些语言的歌词保持原样。
settings-lyrics-font-desc = 只用于歌词。读音和翻译仍用普通字体。
settings-artist-column-desc = 窗口够宽时，歌手单独占一列。
settings-media-controls = 使用媒体键
settings-media-controls-desc = 键盘上的播放和切歌键控制 Umbra，系统也会显示歌曲。
settings-auto-mini-player = 切到别的应用时缩成迷你播放器
settings-auto-mini-player-desc = 回到 Umbra 时恢复完整窗口。

settings-sign-in-finish-browser = 请在浏览器里完成登录。
settings-sign-in-in-app = 在 Umbra 里登录
settings-sign-in-in-app-hint = 也可以在应用内页面粘贴 sp_dc。
settings-sign-in-window = 用单独的登录窗口
settings-sign-in-window-desc = 浏览器无法完成登录时用这个。
settings-sign-in-window-open = 打开窗口
settings-sign-in = 登录
settings-crossfade-linear = 匀速
settings-crossfade-smooth = 柔和
settings-crossfade-bass-swap = 切换低音
settings-double-click-play = 双击播放歌曲
settings-playlist-suggestions = 给我的播放列表推荐歌曲
settings-volume-step = 音量每次调多少
settings-pin-a = 设备 A
settings-pin-b = 设备 B
settings-pin-none = 未选择
settings-normalization-loud-desc = 每首歌都用同样的、较大的音量播放。
settings-sources = 来源
settings-sources-empty = 添加你自己的音频来源，来源里有的歌就从那里播放。Umbra 不提供任何来源。
settings-sources-note = 按这个顺序查找，排在 YouTube Music 之前。从下一首开始生效。
settings-sources-downloads = 从来源下载
settings-sources-downloads-desc = 来源里有的歌，就从来源下载。除非下载格式设为 MP3，否则保留原文件。无损文件可能大十倍以上，自动下载的歌也一样。
settings-source-address = 来源地址
settings-source-add = 添加
settings-source-kept-note = 地址保存在 Windows 凭证管理器里；如果用不了，就存在只有你能读取的文件里。
settings-source-kept-note-system = 地址保存在系统密钥环里；如果用不了，就存在只有你能读取的文件里。
settings-source-added = 已添加 { $name }（{ $host }）。
settings-source-bad-address = 这个地址在这里用不了。
settings-source-insecure = 请用 https:// 地址。普通的 http:// 只能用于本机或家里的网络。
settings-source-unreachable = 连不上这个地址。它可能停用了，或被你的网络或运营商拦截了。
settings-source-not-a-source = 这个地址的回应不像一个来源。
settings-source-no-search = 这个来源不能查歌，所以用不了。
settings-source-declined = 这个来源不接受 Umbra 的请求。
settings-source-already-added = 这个来源已经在列表里了。
settings-source-save-failed = 来源没保存成功：{ $error }
settings-source-answered = 这个来源有回应。
settings-home-music-videos = 主页显示音乐视频
settings-widescreen-home-videos = 主页视频用宽图
settings-skip-translation = 这些语言不翻译
settings-lyrics-font = 歌词字体
settings-lyrics-font-app = 应用字体
settings-artist-column = 歌手单独一列
settings-rubber-band-scrolling = 弹性页面
settings-rubber-band-scrolling-desc = 页面到头时会拉长一点再弹回。
settings-mini-swipe = 滑到角落
settings-mini-swipe-desc = 用两指在迷你播放器上滑动，把它送到屏幕角落。这时音量不会变。
settings-mini-translation = 显示歌词翻译
settings-mini-translation-desc = 开启“翻译歌词”时，迷你播放器里也显示翻译。
settings-mini-pill-opacity = 小播放器的不透明度
settings-mini-pill-opacity-desc = 越低越透。文字和按钮保持不透明。
settings-mini-all-spaces = 在所有桌面显示
settings-mini-all-spaces-desc = 关掉后，固定的迷你播放器只留在一个桌面。
settings-app-icon-note-desktop = 桌面上的图标不会变，因为它是为这台电脑的所有用户安装的
settings-sharing = 分享
settings-youtube-links = 复制为 YouTube 链接
settings-youtube-links-desc = 你复制或分享的链接在 youtube.com 打开，而不是 music.youtube.com。
settings-hidden-home = 主页上已隐藏
settings-hidden-home-none = 没有隐藏的内容。要隐藏主页上的版块，点标题旁的 ⋮。
settings-hidden-home-show = 显示
settings-tray-no-host = 这个桌面环境没有放图标的托盘。在 GNOME 上，AppIndicator 扩展可以加上托盘。
settings-settings-file = 设置文件
settings-settings-file-desc = 把设置存成文件，或从文件载入，比如在另一台电脑上。文件里不含登录信息。
settings-export-settings = 导出…
settings-import-settings = 导入…
settings-export-settings-title = 导出设置
settings-import-settings-title = 导入设置
settings-file-format-mp3 = MP3（需转换）
settings-audio-cache-limit = 留给播过歌曲的空间
settings-audio-cache-used = 已用 { $used }，上限 { $limit }
settings-history-data = 收听记录
settings-clear-history = 清除记录
settings-export-history = 导出记录
settings-history-cleared = 收听记录已清除
settings-history-exported = { $count ->
   *[other] 已导出 { $count } 条播放记录
    }
settings-shortcut-jump = 跳到歌曲的 0%、10%…90%
settings-shortcut-now-playing = 打开/关闭正在播放页
settings-shortcut-device = 在我的两个设备间切换
settings-shortcut-like = 给当前歌曲点赞或取消点赞
settings-shortcut-open-settings = 打开设置
settings-shortcut-toggle-window = 显示或隐藏窗口
settings-other-keyboard-shortcuts = 应用内的其他键盘快捷键
settings-shortcut-undo = 撤销上一步改动
settings-shortcut-quit = 完全关闭 Umbra
settings-updates-new-version = 新版本
settings-updates-new-version-desc = Umbra 打开后不久会到 GitHub 查看新版本，之后每六小时查一次。
settings-updates-ask = 先问我
settings-updates-auto = 自动安装
settings-updates-off = 不检查
settings-update-now = 立即更新
settings-update-out = { $version } 版已发布。想什么时候更新都行。
settings-sing-desc = Sing 的下载内容：{ $size }
settings-sing-none = 未下载
settings-sing-remove = 删除
settings-sing-removed = 已删除 Sing 的下载内容
settings-sing-remove-failed = Sing 的下载内容没能全部删除：{ $error }
