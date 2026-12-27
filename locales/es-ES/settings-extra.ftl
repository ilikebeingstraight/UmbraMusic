### Options and descriptions used in Settings.

extra-renderer-desc = Usa { $api } (wgpu) en lugar de OpenGL. Requiere cerca del triple de memoria. Pruébalo si OpenGL muestra errores. Si { $api } no se inicia, se vuelve a OpenGL.
extra-channel-release-desc = Las versiones estables están listas para uso diario. Las nocturnas son experimentales y pueden fallar.
extra-theme-accessible-name = Tema: { $name }
extra-built-in = Integrado
extra-theme-author = de { $name }
extra-theme-source = De { $source }
extra-system-shortcuts = Atajos globales
extra-system-shortcuts-desc = Funcionan con otra aplicación en primer plano o con la ventana minimizada o en la bandeja.
extra-shortcut-failed = No se pudo guardar el atajo
extra-shortcut-missing = No se detectó ninguna tecla. Otra aplicación podría usar ese atajo. Prueba con otro.
extra-shortcut-hold = Mantén pulsadas también { $keys } para no interceptar la escritura en otras aplicaciones.
extra-shortcut-occupied = Ya asignado a «{ $command }».
extra-shortcut-press = Pulsa el nuevo atajo.
extra-shortcut-wait = Esperando una tecla
extra-shortcuts-wayland = Wayland impide detectar teclas en segundo plano. Usa los atajos multimedia del escritorio para controlar Umbra.
extra-shortcuts-blocked = El sistema no permitió configurar los atajos de Umbra.
extra-unavailable-here = No disponible aquí
extra-shortcut-app-conflict = Puede que otra aplicación lo use
extra-reset = Restablecer

extra-shortcut-clear = Borrar
extra-shortcuts-on = Usar atajos en todo el sistema
extra-shortcuts-focused = Solo con esta ventana delante
extra-shortcuts-focused-desc = Si hay otra app delante, las teclas son para ella. Mostrar u ocultar la ventana sigue funcionando.
themes-installed = Instalados
themes-remove = Quitar
themes-import = Importar archivo de tema
themes-top = Mejores temas de la comunidad
themes-browse = Ver todos los temas
themes-downloads = 
    { $count ->
        [one] 1 descarga
       *[other] { $count } descargas
    }
themes-by-and-downloads = de { $name } · { $downloads }
themes-link-install = Instalar este tema
themes-applied = Tema { $name } aplicado
themes-installed-toast = { $name } instalado
themes-removed = { $name } quitado
themes-remove-failed = No se pudo quitar { $name }
themes-already-included = { $name } ya está incluido
themes-failed-unreachable = No se pudo llegar a la web de temas. Revisa tu conexión e inténtalo de nuevo.
themes-failed-no-site = Todavía no se pueden instalar temas desde la web.
themes-failed-not-found = No se encontró ese tema. Puede que lo hayan quitado.
themes-failed-newer = Este tema necesita una versión más nueva de Umbra.
themes-failed-invalid = Ese no es un archivo de tema válido.
themes-failed-save = No se pudo guardar el tema.
