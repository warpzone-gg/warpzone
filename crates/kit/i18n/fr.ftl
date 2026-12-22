# Text warpzone-kit draws or labels: the warp menu, seat tiles, the pause screen,
# the account picker and the sync prompts. Every file has the same keys, and a
# test checks that. Corrections are welcome: these are ordinary files.

## Menu warp

wz-menu-resume = Reprendre
wz-menu-change-mode = Changer de mode
wz-menu-switch-game = Changer de jeu
wz-menu-players = Joueurs
wz-menu-quit = Retour au menu
wz-menu-hold = Maintenir pour quitter

## Changer de jeu

wz-switch-title = Changer de jeu
wz-switch-install = Sera d'abord installé
wz-switch-none = Aucun autre jeu n'est jouable par tout le monde ici.

## Seamless switching (status line of the other game)

wz-seamless-starting = { $game } démarre en arrière-plan …
wz-seamless-waiting-save = { $game } attend la fin de sa dernière sauvegarde …
wz-seamless-loading = { $game } charge la sauvegarde …
wz-seamless-connecting = { $game } connecte les joueurs …
wz-seamless-waiting-players = { $game } attend les autres joueurs …
wz-seamless-waiting-machines = { $game } est prêt, en attente { $count ->
    [one] d'un autre joueur
   *[other] de { $count } autres joueurs
} …
wz-seamless-ready = { $game } est prêt
wz-seamless-saving = { $game } sauvegarde …
wz-seamless-saved = { $game } est sauvegardé
wz-seamless-failed = Impossible de passer à { $game } : { $reason }
wz-seamless-seconds = { $seconds } s

## Tuiles des joueurs

wz-tile-keyboard = Clavier
wz-tile-touch = Écran tactile
wz-tile-controller = Manette
wz-tile-remote = En ligne
wz-tile-seat = Place { $seat }
wz-tile-seat-shared = Place { $seat } (partagée)
wz-tile-spectating = Spectateur
wz-tile-disconnected = Connexion perdue
wz-tile-ai = Ordinateur, niveau { $level }
wz-tile-idle = Libre

## Écran de pause

wz-pause-title = Pause
wz-pause-menu = Mis en pause par { $player }
wz-pause-controller = Manette déconnectée : { $player }
wz-pause-peer = Connexion perdue : { $players }
wz-pause-joining = Un joueur arrive…

## Choix du compte

wz-account-guest = Invité
wz-account-link = Saisir un code de liaison
wz-account-new = Nouveau compte

## Questions de synchronisation

wz-sync-newer-title = Progression plus récente
wz-sync-newer = Utiliser la progression la plus récente ?
wz-sync-newer-from = Utiliser la progression la plus récente ({ $source }) ?
wz-sync-conflict = La progression a changé ici et sur un autre appareil. Utiliser celle de l'autre appareil plutôt que celle-ci ?
wz-sync-conflict-from = La progression a changé ici et sur un autre appareil. Utiliser celle de l'autre appareil ({ $source }) plutôt que celle-ci ?
wz-sync-use = Utiliser
wz-sync-keep = Garder celle-ci
wz-sync-always-newest = Toujours utiliser la plus récente
wz-sync-upload-title = Envoyer la progression
wz-sync-upload = Envoyer votre progression sur votre compte Warpzone ?
wz-sync-upload-yes = Envoyer
wz-sync-not-now = Pas maintenant
wz-sync-always = Toujours
wz-sync-save-title = Envoyer la sauvegarde
wz-sync-save-one = Envoyer « { $title } » sur votre compte Warpzone, pour continuer sur d'autres appareils ?
wz-sync-save-many = Envoyer { $count } sauvegardes sur votre compte Warpzone, pour continuer sur d'autres appareils ?

## Dates

wz-ago-now = à l'instant
wz-ago-minutes = { $count ->
    [one] il y a une minute
   *[other] il y a { $count } minutes
}
wz-ago-hours = { $count ->
    [one] il y a une heure
   *[other] il y a { $count } heures
}
wz-ago-yesterday = hier
wz-ago-days = il y a { $count } jours

## Bots

wz-bot-beginner = Débutant
wz-bot-easy = Facile
wz-bot-normal = Normal
wz-bot-tricky = Retors
wz-bot-hard = Difficile
wz-bot-expert = Expert
wz-bot-master = Maître

## Menu Warp (docs/warp-menu.md)

wz-pause-devices = Manettes modifiées : { $players }
wz-ui-tab-players = Joueurs
wz-ui-tab-mode = Mode de jeu
wz-ui-tab-saves = Sauvegardes
wz-ui-tab-switch = Changer de jeu
wz-ui-sum-players = { $n ->
    [one] { $n } joueur
   *[other] { $n } joueurs
}
wz-ui-sum-players-ai = { $n ->
    [one] { $n } joueur
   *[other] { $n } joueurs
} · { $ai } IA
wz-ui-sum-saves = { $n ->
    [one] { $n } sauvegarde
   *[other] { $n } sauvegardes
}
wz-ui-sum-switch = { $n ->
    [one] { $n } jeu convient
   *[other] { $n } jeux conviennent
}
wz-ui-resume = Reprendre
wz-ui-restart = Recommencer
wz-ui-main-menu = Menu principal
wz-ui-quit = Quitter le jeu
wz-ui-cancel = Annuler
wz-ui-hint-move = Déplacer
wz-ui-hint-select = Choisir
wz-ui-hint-back = Retour
wz-ui-hint-tab = Onglet
wz-ui-hint-row-buttons = Boutons de la ligne
wz-ui-hint-row-value = Ligne / valeur
wz-ui-hint-list = Liste · ouvrir
wz-ui-hint-back-done = Retour · terminé
wz-ui-hint-figure = Personnage
wz-ui-confirm-restart = Lancer une nouvelle partie avec les mêmes joueurs et réglages ?
wz-ui-confirm-main-menu = Aller au menu principal ?
wz-ui-confirm-quit = Quitter le jeu ?
wz-ui-confirm-load = Charger cette sauvegarde ?
wz-ui-confirm-delete = Supprimer cette sauvegarde ?
wz-ui-confirm-remove = Retirer ce personnage ? Le joueur ne fera alors que regarder, et la liste des jeux compatibles change en conséquence.
wz-ui-confirm-autosave = L'état actuel est d'abord sauvegardé automatiquement.
wz-ui-load = Charger
wz-ui-delete = Supprimer
wz-ui-remove = Retirer
wz-ui-add-player = + Joueur
wz-ui-add-ai = + IA
wz-ui-edit-figures = Régler les personnages
wz-ui-invite = Inviter en ligne
wz-ui-free-slots = { $n ->
    [one] + { $n } place libre
   *[other] + { $n } places libres
}
wz-ui-main-input = commande principale
wz-ui-remembered = mémorisé
wz-ui-remapped = boutons personnalisés
wz-ui-unplugged = débranchée · en attente
wz-ui-no-controller = pas de manette
wz-ui-main-badge = Compte principal · progression
wz-ui-figures-n = { $n } personnages
wz-ui-guest = invité
wz-ui-ai = IA
wz-ui-ai-like-all = IA · comme toutes
wz-ui-nobody = Personne
wz-ui-nobody-steers = personne ne le contrôle
wz-ui-stands-still = reste immobile
wz-ui-ai-takes-over = l'IA prend le relais
wz-ui-who-plays = Qui joue ?
wz-ui-give-figure = + Donner un personnage
wz-ui-own-rules = { $n ->
    [one] { $n } règle perso
   *[other] { $n } règles perso
}
wz-ui-seat = Place { $n }
wz-ui-account = Compte Warpzone
wz-ui-guest-note = Invité · les options durent jusqu'à la fin de la session
wz-ui-who-title = { $input } : qui joue ?
wz-ui-who-text = La couleur, le personnage et les options de joueur viennent aussitôt du compte. L'attribution est mémorisée sur cet appareil jusqu'à ce que quelqu'un la change, d'un warp et d'un redémarrage à l'autre.
wz-ui-who-text-taken = Actuellement { $player }. Celui qui prend la manette joue avec les options de son propre compte ; { $player } regarde alors. L'attribution est mémorisée sur cet appareil jusqu'à ce que quelqu'un la change.
wz-ui-who-holds = la tient en ce moment
wz-ui-who-new = + Créer un nouveau compte
wz-ui-who-link = Connecter son propre compte avec un code de liaison
wz-ui-who-guest = Jouer en invité
wz-ui-who-nobody = Personne · laisser la manette libre
wz-ui-who-remap = Réassigner les boutons de cette manette
wz-ui-steer-title = Qui contrôle { $figure } ?
wz-ui-steer-text = S'applique aussitôt, en pleine partie. Celui qui prend le relais continue ce personnage avec son état ; son compte ne change pas.
wz-ui-steers-n = { $n ->
    [one] contrôle { $n } personnage
   *[other] contrôle { $n } personnages
}
wz-ui-no-figure = n'a pas de personnage
wz-ui-details = Détails
wz-ui-take-over = Prendre { $figure }
wz-ui-let-go = Lâcher { $figure }
wz-ui-make-main = Définir comme compte principal
wz-ui-ai-opponent = Adversaire IA
wz-ui-add-player-title = Qui reçoit la nouvelle place ?
wz-ui-main-title = Compte principal : { $from } → { $to }
wz-ui-main-copy = Copier la progression de { $from } vers { $to }
wz-ui-main-copy-detail = Vous continuez à jouer où vous êtes. La progression propre de l'autre compte est d'abord sauvegardée.
wz-ui-main-load = Charger la progression de { $to }
wz-ui-main-load-detail = Le jeu y saute aussitôt. L'état actuel est d'abord sauvegardé automatiquement.
wz-ui-main-load-fresh = Pas encore de progression : cela repart du début. L'état actuel est d'abord sauvegardé automatiquement.
wz-ui-applies-now = { $option } : { $value } – s'applique maintenant
wz-ui-applies-next = { $option } : { $value } – s'applique dès la manche suivante
wz-ui-map-pending = { $option } : { $value } …
wz-ui-help-next-round = S'applique dès la manche suivante.
wz-ui-help-at-start = Prend effet au début d'une manche : dès la manche suivante ou au redémarrage.
wz-ui-per-player = aussi par joueur, au choix
wz-ui-deviating = { $n } diffèrent
wz-ui-sub-default = Par défaut
wz-ui-sub-changed = { $n } modifiés
wz-ui-sub-mods = { $on } sur { $of } activés
wz-ui-on = Activé
wz-ui-off = Désactivé
wz-ui-ai-opponents = Adversaires IA
wz-ui-ai-count = Nombre d'adversaires IA
wz-ui-ai-all = Force de toutes les IA
wz-ui-save = Sauvegarder
wz-ui-save-name-hint = Nom (facultatif)
wz-ui-rename = Renommer
wz-ui-save-players = { $players ->
    [one] { $players } joueur
   *[other] { $players } joueurs
}
wz-ui-save-players-ai = { $players ->
    [one] { $players } joueur
   *[other] { $players } joueurs
} + { $ai } IA
wz-ui-save-round = manche { $round }
wz-ui-auto-warp = automatique · lors du warp vers { $game }
wz-ui-auto-map = automatique · avant un changement de carte
wz-ui-auto-restart = automatique · avant un redémarrage
wz-ui-auto-main-menu = automatique · avant le menu principal
wz-ui-auto-quit = automatique · en quittant
wz-ui-auto-load = automatique · avant le chargement d'une sauvegarde
wz-ui-auto-main-account = automatique · avant de changer le compte principal
wz-ui-switch-recent = Dernière partie exactement avec vous
wz-ui-switch-others = Tous les autres
wz-ui-switch-hidden = { $n } masqués (ne conviennent pas à cette manche)
wz-ui-unfit-players = seulement jusqu'à { $max } joueurs
wz-ui-unfit-local = seulement { $max } joueurs par appareil
wz-ui-unfit-missing = { $players } n'ont pas le jeu
wz-ui-unfit-online = injouable en ligne
wz-ui-unfit-here = injouable sur cet appareil
wz-ui-control = Commandes
wz-ui-card-rules = Règles du jeu
wz-ui-card-look = Apparence
wz-ui-card-seat = Place
wz-ui-when-idle = Quand personne ne le contrôle
wz-ui-add-seat-for = + Une autre place pour { $player }
wz-ui-remove-seat = Retirer la place
wz-ui-like-game = comme le jeu : { $value }
wz-ui-like-game-short = comme le jeu
wz-ui-own-n = { $n } perso
wz-ui-overview = ‹ Aperçu
wz-ui-remap-saved = Nouvelle disposition des boutons enregistrée
wz-ui-remap-kept = Non confirmé · l'ancienne disposition reste
wz-ui-remap-duplicate = Déjà { $function } · appuyez sur un autre bouton
wz-ui-remap-skipped = { $function } ignoré, reste inchangé
