### Options and descriptions used in Settings.

extra-renderer-desc = Utilise { $api } (wgpu) au lieu d’OpenGL. Demande environ trois fois plus de mémoire. Essayez-le en cas de défaut d’affichage avec OpenGL. Si { $api } ne démarre pas, retour à OpenGL.
extra-channel-release-desc = Les versions stables sont destinées à un usage quotidien. Les versions nocturnes sont expérimentales et peuvent présenter des problèmes.
extra-theme-accessible-name = Thème : { $name }
extra-built-in = Intégré
extra-theme-author = par { $name }
extra-theme-source = Source : { $source }
extra-system-shortcuts = Raccourcis système
extra-system-shortcuts-desc = Fonctionnent lorsqu’une autre application est au premier plan ou que la fenêtre est réduite ou dans la zone de notification.
extra-shortcut-failed = Impossible d’enregistrer le raccourci
extra-shortcut-missing = Aucune touche détectée. Une autre application utilise peut-être ce raccourci. Essayez-en un autre.
extra-shortcut-hold = Maintenez aussi { $keys } pour ne pas perturber la saisie dans les autres applications.
extra-shortcut-occupied = Déjà attribué à « { $command } ».
extra-shortcut-press = Appuyez sur le nouveau raccourci.
extra-shortcut-wait = En attente d’une touche
extra-shortcuts-wayland = Wayland bloque la capture des touches en arrière-plan. Utilisez les raccourcis multimédias de votre bureau pour contrôler Umbra.
extra-shortcuts-blocked = Le système n’a pas autorisé Umbra à configurer les raccourcis.
extra-unavailable-here = Indisponible ici
extra-shortcut-app-conflict = Peut-être utilisé par une autre application
extra-reset = Réinitialiser

extra-shortcut-clear = Effacer
extra-shortcuts-on = Raccourcis dans tout le système
extra-shortcuts-focused = Seulement quand cette fenêtre est devant
extra-shortcuts-focused-desc = Quand une autre appli est devant, elle reçoit ces touches. Afficher ou masquer la fenêtre marche toujours.
themes-installed = Installés
themes-remove = Retirer
themes-import = Importer un fichier de thème
themes-top = Meilleurs thèmes de la communauté
themes-browse = Voir tous les thèmes
themes-downloads = 
    { $count ->
        [one] { $count } téléchargement
       *[other] { $count } téléchargements
    }
themes-by-and-downloads = par { $name } · { $downloads }
themes-link-install = Installer ce thème
themes-applied = Thème { $name } appliqué
themes-installed-toast = { $name } installé
themes-removed = { $name } retiré
themes-remove-failed = Impossible de retirer { $name }
themes-already-included = { $name } est déjà inclus
themes-failed-unreachable = Site des thèmes injoignable. Vérifiez votre connexion et réessayez.
themes-failed-no-site = L’installation de thèmes depuis le site n’est pas encore possible.
themes-failed-not-found = Thème introuvable. Il a peut-être été retiré.
themes-failed-newer = Ce thème demande une version plus récente d’Umbra.
themes-failed-invalid = Ce n’est pas un fichier de thème valide.
themes-failed-save = Impossible d’enregistrer le thème.
