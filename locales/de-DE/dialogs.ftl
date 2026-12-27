### Dialog titles, buttons and explanatory text.

dialog-clear-cache-title = Cache leeren?
dialog-cache-freed-size = Dadurch werden { $size } frei.
dialog-cache-frees-space = Dadurch wird Speicherplatz frei.
dialog-delete-playlist-title = Playlist löschen?
dialog-delete-playlist = Playlist löschen
dialog-delete-upload-title = Upload löschen?
dialog-delete-upload = Upload löschen
dialog-name = Name
dialog-my-playlist = Meine Playlist
dialog-search-playlists = Deine Playlists durchsuchen
dialog-private-desc = Privat · nur für dich sichtbar
dialog-playlist-name = Playlistname
dialog-description = Beschreibung
dialog-optional-description = Optionale Beschreibung hinzufügen
dialog-visibility = Sichtbarkeit
dialog-private = Privat
dialog-unlisted = Nicht gelistet
dialog-public = Öffentlich
dialog-visibility-prompt = Unverändert. Wähle, wer sie sehen kann.
dialog-turn-off = Ausschalten
dialog-stop-collaboration = Zusammenarbeit beenden?
dialog-stop-collaboration-desc = Mitwirkende werden aus der Playlist entfernt. Ihre Titel bleiben erhalten.
dialog-collaboration-allow = Mitwirkende können Titel hinzufügen.
dialog-collaboration-allow-private = Mitwirkende können Titel hinzufügen. Die private Playlist wird auf „Nicht gelistet“ umgestellt.
dialog-new-collaborators = Neue Mitwirkende zulassen
dialog-new-collaborators-desc = Schalte das aus, damit niemand mehr über den Link beitreten kann.
dialog-copy-invite = Einladungslink kopieren
dialog-invite-copied = Einladungslink kopiert. Wer ihn öffnet, kann Titel hinzufügen.
dialog-invite-instructions = Sende den Link an die Personen, die du einladen möchtest. Sie treten über YouTube Music bei.
dialog-invites-off = Neue Mitwirkende können nicht beitreten. Aktiviere „Neue Mitwirkende zulassen“ für einen Einladungslink.
dialog-collaborators = Mitwirkende
dialog-no-collaborators = Noch niemand ist beigetreten.
dialog-no-credits = YouTube Music hat für diesen Titel keine Credits. Nur Titel haben sie, keine Videos.
dialog-credits-failed = Credits konnten nicht geladen werden.
dialog-delete-playlist-body = „{ $title }“ wird aus deiner YouTube-Music-Mediathek entfernt. Das lässt sich nicht rückgängig machen.
dialog-delete-upload-body = „{ $title }“ wird aus deinen YouTube-Music-Uploads gelöscht. Das lässt sich nicht rückgängig machen.
dialog-download-count = Herunterladen ({ $count })
dialog-edit-playlist = Playlist bearbeiten
dialog-picture = Bild
dialog-change-picture = Bild ändern
dialog-remove-picture = Entfernen
dialog-download-body = Noch { $count } Titel herunterzuladen. Downloads laufen im Hintergrund und beginnen mit dem aktuellen Titel.
dialog-download-collection-body = Aus „{ $title }“ sind noch { $count } Titel herunterzuladen. Downloads laufen im Hintergrund und beginnen mit dem aktuellen Titel.
dialog-add-duplicates-title = Schon in der Playlist
dialog-add-duplicates-some = Einige dieser Titel sind schon in „{ $title }“. Trotzdem hinzufügen?
dialog-add-duplicates-body =
    { $count ->
        [one] „{ $songs }“ ist schon in „{ $title }“. Trotzdem hinzufügen?
       *[other] { $more ->
            [0] Diese { $count } Titel sind schon in „{ $title }“: { $songs }. Trotzdem hinzufügen?
           *[other] Diese { $count } Titel sind schon in „{ $title }“: { $songs } und { $more } weitere. Trotzdem hinzufügen?
        }
    }
dialog-add-anyway = Trotzdem hinzufügen
dialog-skip-duplicates = Duplikate überspringen
dialog-move-downloads-title = umbra-music heißt jetzt Umbra
dialog-move-downloads-body = Deine heruntergeladene Musik liegt im alten Ordner. In den neuen verschieben?
dialog-move-downloads-from = Alter Ordner
dialog-move-downloads-to = Neuer Ordner
dialog-move-downloads = Nach Umbra verschieben
dialog-move-downloads-keep = Alten Ordner behalten
dialog-move-downloads-moving = Deine Musik wird verschoben…

dialog-clear-history-title = Verlauf löschen?
dialog-clear-history-body = Alles, was auf diesem Computer als gehört gespeichert ist, wird für alle Konten gelöscht. Das lässt sich nicht rückgängig machen.
dialog-add-source-title = Diese Quelle hinzufügen?
dialog-add-source = Quelle hinzufügen
dialog-theme-link-title = Dieses Theme installieren?
dialog-theme-link-body = Umbra lädt das Theme { $id } aus der Theme-Galerie und wechselt dazu.
dialog-theme-link-replace = Es ersetzt dein Theme { $name }, das dieselbe ID hat.
dialog-theme-link-install = Theme installieren
dialog-theme-switch-title = Theme wechseln?
dialog-theme-switch-body = Zum eingebauten Theme { $name } wechseln?
dialog-theme-switch = Wechseln
dialog-add-source-body = { $name } ({ $host }) bekommt Titel und Künstler der Titel, die du hörst und die als Nächstes kommen, und bei „Aus Quellen herunterladen“ auch der geladenen. Die Quelle sieht deine IP-Adresse oder die deines Proxys. Umbra stellt keine Quellen bereit und prüft sie nicht. Füge nur welche hinzu, denen du vertraust und die du nutzen darfst.
dialog-lyrics-title = Liedtext suchen
dialog-lyrics-field-title = Titel
dialog-lyrics-hint-title = Name des Titels
dialog-lyrics-field-artist = Künstler
dialog-lyrics-hint-artist = Name des Künstlers
dialog-lyrics-field-album = Album
dialog-lyrics-hint-album = Freiwillig
dialog-lyrics-field-duration = Dauer
dialog-lyrics-hint-duration = z. B. 3:45
dialog-lyrics-search = Suchen
dialog-lyrics-import = Datei importieren…
dialog-lyrics-searching = Suche läuft…
dialog-lyrics-no-results = Kein Liedtext gefunden. Ändere Titel oder Künstler oder importiere eine Datei.
dialog-lyrics-import-empty = Diese Datei enthält keinen brauchbaren Liedtext.
dialog-lyrics-import-failed = Datei nicht gelesen: { $error }
dialog-lyrics-import-too-large = Die Datei ist zu groß für Liedtext (über { $limit } MB).
dialog-lyrics-import-not-utf8 = Die Datei ist kein UTF-8- oder UTF-16-Text und kann nicht als Liedtext gelesen werden.
dialog-lyrics-search-failed = Liedtextdienste nicht erreicht. Prüfe deine Verbindung und versuche es noch mal.
dialog-lyrics-file-filter = Liedtext
lyrics-source-local-file = Eigene Datei
dialog-lyrics-lines = 
    { $count ->
        [one] { $count } Zeile
       *[other] { $count } Zeilen
    }
dialog-export-playlist = Playlist exportieren
dialog-export-csv = Als CSV speichern…
dialog-export-json = Als JSON speichern…
dialog-export-extension = Nimm für dieses Format die Dateiendung .{ $extension }.
