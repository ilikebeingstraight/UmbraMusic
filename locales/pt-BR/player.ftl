### The player: the bar along the bottom, now playing and the mini player.

# For screen readers, on the time beside the progress line ("0:36 / 1:27"), which a
# click switches to the time left ("-0:51 / 1:27") and back. { $time } is the time as shown.
player-time-show-left = { $time }. Mostrar tempo restante
player-time-show-length = { $time }. Mostrar duração da música
# For screen readers, a song marked E: { $title } is its title.
player-song-explicit = { $title }, Explícito

# From the interface-wide catalog (#228).
player-full-screen = Tela cheia
player-exit-full-screen = Sair da tela cheia
player-pip = Picture-in-picture
player-with-shortcut = { $action } ({ $key })
player-fit-video = Ajustar à tela
player-fill-video = Preencher a tela
player-comments = Comentários
player-related = Relacionadas
player-loading-related = Carregando relacionadas…
player-no-related = Nada relacionado para esta música
player-related-load-failed = Não foi possível carregar músicas relacionadas
player-no-lyrics = Sem letra para esta faixa
player-video-lyrics = A letra está sincronizada com o áudio. Alterne para Faixa.
player-loading-lyrics = Carregando letra…
player-resume-autoscroll = Retomar rolagem automática
player-lyrics-unsynced = Esta letra não está sincronizada
# A lyric line's right-click menu, and the notices after.
player-copy-lyric-line = Copiar linha
player-copy-lyrics = Copiar letra
player-lyric-line-copied = Linha copiada
player-lyrics-copied = Letra copiada
player-sync-syllable = Sincronizada por sílaba
player-sync-word = Sincronizada por palavra
player-sync-line = Sincronizada por linha
player-sync-none = Sem sincronização
player-lyrics-source = Fonte da letra
player-only-lyrics-source = Fonte da letra · só uma encontrada
player-lyrics-source-name = Fonte da letra: { $name }
player-lyrics-original-retimed = Sincronizada a partir da original
player-lyrics-from-unison = Letras do Unison
player-lyrics-submitted-by = enviadas por { $name }
# Under the lyrics, who wrote the song.
player-lyrics-written-by = Escrita por { $name }
# { $names } is all but the last of them, between commas.
player-lyrics-written-by-several = Escrita por { $names } e { $last }
player-timing = Sincronização
player-lyrics-later = Atrasar letra (+0,1 s)
player-lyrics-earlier = Adiantar letra (−0,1 s)
player-timing-reset = Deslocamento da letra. Clique duas vezes para redefinir.
player-translation-language = Tradução · { $language }
player-nothing-playing = Nada tocando
player-full-window = Janela completa
player-more = Mais
player-less = Menos
player-volume-level = Volume { $percent }%
player-speed-pitch-details = { $name } · { $details }
player-pitch-semitones = { $count ->
    [one] { $pitch } semitom
   *[other] { $pitch } semitons
}
player-reverb-amount = Reverb { $percent }%
player-playing-playlist = Tocando da playlist
player-playing-album = Tocando do álbum
player-playing-artist = Tocando da página do artista
player-playing-podcast = Tocando do podcast
player-shuffle-on = Ativar aleatório
player-shuffle-off = Desativar aleatório
player-repeat-off = Desativar repetição
player-repeat-all = Repetir tudo
player-repeat-one = Repetir esta faixa
player-hide-queue = Ocultar fila
player-show-queue = Mostrar fila
player-play-item = Reproduzir { $title }
player-pause-item = Pausar { $title }
player-next-song = Próxima faixa
player-previous-song = Faixa anterior
player-added-by = Adicionado por { $name }
player-play-next = Tocar a seguir
player-start-radio = Iniciar rádio
player-go-to-album = Ir para o álbum
player-go-to-artist = Ir para o artista
player-sleep-timer = Timer de sono
player-sleep-off = Desativado
player-sleep-minutes = { $minutes } min
player-sleep-song-end = Fim da faixa

player-most-replayed = Mais repetido
player-most-replayed-at = Mais repetido · { $time }
player-search-lyrics = Buscar letra…
player-reset-lyrics = Voltar à letra automática
sing = Cantar
sing-tip = Cante junto: abaixe a voz do cantor
sing-unavailable = Cantar não funciona em podcasts, transmissões ao vivo ou faixas sem duração conhecida
sing-intro = Cantar abaixa a voz do cantor para você cantar junto, em qualquer música.
sing-download = Precisa baixar { $size } uma única vez.
sing-local = Roda neste computador: nada é enviado.
sing-off-idle = Desligado, nada roda.
sing-install = Baixar
sing-downloading = Baixando { $done } de { $total }
sing-cancel = Cancelar
sing-install-failed = O download não terminou: { $error }
sing-damaged = Alguns arquivos do Cantar estão com defeito. Baixe de novo para consertar.
sing-turn-on = Ligar
sing-turn-off = Desligar
sing-reset = Redefinir
sing-vocals = Voz
sing-preparing = Preparando a voz…
sing-full = Voz completa: nada está rodando.
sing-failed = O Cantar parou: { $error }
sing-out-of-step = A voz não encaixou com esta música, então ela toca como é.
sing-jam = Só você ouve isso, os outros da sessão não.
sing-model = Quais vozes
sing-model-all = Todas as vozes
sing-model-lead = Só a voz principal
sing-model-all-desc = Tira todas as vozes, inclusive o coro.
sing-model-lead-desc = Mantém o coro e as harmonias. Parte de uma voz principal dobrada pode ficar.
