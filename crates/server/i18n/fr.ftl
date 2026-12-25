### The website's interface. Long documents stay English; /legal is legal-<lang>.md.
### Every language has every key (a test checks). Values may hold HTML; placeholders stay as they are.

web-legal = Mentions légales et contact
web-nav-games = Jeux
web-nav-baseline = Fonctionnalités recommandées
web-nav-rooms = Salons ouverts
web-nav-launcher = Lanceur
web-for-agents = Pour les agents IA
web-word-online = en ligne
web-word-ranked = classé
web-word-leaderboards = meilleurs scores
web-word-mods = mods
web-badge-lobby = salon du lanceur
web-badge-coming = Prise en charge de Warpzone à venir
web-badge-third-party = tiers
web-open-rooms =
    { $count ->
        [one] { $count } salon ouvert
       *[other] { $count } salons ouverts
    }
web-cap-single = Solo sur un seul écran
web-cap-local = Jusqu'à { $count } joueurs sur un seul écran, chacun avec sa manette
web-cap-online = En ligne jusqu'à { $count } joueurs
web-cap-online-soon = Jeu en ligne (jusqu'à { $count }) à venir
web-cap-mods = Mods de l'archive
web-cap-mods-soon = Prise en charge des mods à venir
web-cap-ladder = Classement compétitif par saisons
web-cap-ladder-soon = Parties classées à venir
web-no-release-page = Pas encore de version · page du projet
web-no-release = Pas encore de version
web-preview = aperçu
web-release-notes = notes de version
web-any-language = toutes langues
web-skill-beginners = débutants bienvenus
web-skill-mixed = niveaux mixtes
web-skill-experienced = expérimentés
web-style-casual = détente
web-style-serious = sérieux
web-style-learning = apprentissage
web-rooms-none = Aucun salon ouvert pour le moment. Hébergez-en un depuis un jeu ou le lanceur.
web-th-game = Jeu
web-th-room = Salon
web-th-players = Joueurs
web-th-for = Pour
web-th-details = Détails
web-room-approves = approbation de l'hôte
web-room-code = code
web-join = Rejoindre
web-needs = Requis : { $what }
web-plays = Moteur pour les fichiers de jeu de { $what }
web-deck = <b>Steam Deck :</b> en mode Bureau, téléchargez { $file } et ouvrez-le — il installe le lanceur et l'ajoute à Steam avec ses illustrations, prêt pour le mode Jeu.
web-launcher-github = Versions du lanceur sur GitHub
web-launcher-source = Warpzone est open source (MIT) : code source et toutes les versions sur GitHub
web-open-source = Warpzone est open source (MIT)
web-launcher-soon = La première version du lanceur arrive bientôt ; en attendant, les jeux fonctionnent seuls.
web-hero-1 = Jouez ensemble.
web-hero-2 = D'un jeu à l'autre.
web-lead = Warpzone connecte directement les joueurs de jeux indépendants — par traversée de NAT, avec un relais en cas d'échec — et ajoute des salons, des parties privées, des classements compétitifs par saisons, des tableaux de meilleurs scores et une archive de mods modérée. Les jeux intègrent une petite bibliothèque ; le lanceur rassemble tout au même endroit. Vous n'en avez jamais besoin pour jouer.
web-browse = Parcourir les jeux
web-get-launcher = Obtenir le lanceur
web-stat-games = jeux
web-stat-rooms = salons ouverts
web-stat-players = joueurs dans les salons
web-stat-mods = mods
web-games-sub = Certains jeux ici sont de nouveaux moteurs pour des classiques. Ils lisent les fichiers de votre propre copie de l'original sans jamais la modifier. Le lanceur n'installe et ne met à jour que les moteurs.
web-rooms-sub = Salons publics en ce moment. Les parties privées utilisent un code ou un lien d'invitation et ne sont jamais listées.
web-how = Comment ça marche
web-how-sub = Pas de compte avec mot de passe, pas d'e-mail, pas de chat — il suffit de jouer.
web-step-1 = Obtenez un jeu
web-step-1-text = Téléchargez-le ici ou installez-le avec le lanceur, qui le maintient à jour et montre ce qui a changé.
web-step-2 = Trouvez ou hébergez un salon
web-step-2-text = Parcourez les salons ouverts par langue, niveau et style, ou hébergez un salon privé et partagez son code à 6 lettres ou son lien d'invitation.
web-step-3 = Connectez-vous directement
web-step-3-text = Les joueurs se connectent en pair à pair (d'abord IPv6, puis traversée de NAT en IPv4). En cas d'échec, le relais transporte le trafic — chiffré de bout en bout.
web-step-4 = Affrontez et créez
web-step-4-text = Files classées facultatives avec saisons trimestrielles et meilleurs scores. Les mods se synchronisent automatiquement lorsque vous rejoignez un salon moddé.
web-launcher-title = Lanceur Warpzone
web-launcher-sub = Une petite application pour tous les jeux Warpzone : installez et mettez à jour vos jeux, parcourez les salons de tous les jeux sans les lancer, rejoignez en un clic, gérez vos mods. Linux, Windows et Steam Deck, ainsi qu'Android avec les jeux qui y tournent.
web-description = Jouez ensemble à des jeux indépendants : salons, traversée de NAT avec relais de secours, classements, meilleurs scores et mods.
web-project-page = Page du projet
web-you-need = Il vous faut : { $what }
web-ladder = Classement
web-ladder-sub = Les parties classées sont facultatives. Les saisons suivent le calendrier ; les cotes sont reportées avec une réinitialisation partielle.
web-season = Saison { $season }
web-placing = {" · "}{ $count } en placement
web-th-player = Joueur
web-th-rating = Cote
web-th-games = Parties
web-season-empty = La saison { $season } n'a pas encore de joueurs classés.
web-season-placing = {" "}{ $count } en placement.
web-unavailable = Indisponible.
web-leaderboards = Meilleurs scores
web-th-record = Record
web-th-board = Tableau
web-board-players = { $count ->
    [one] 1 joueur
   *[other] { $count } joueurs
}
web-no-records = Pas encore de record.
web-mods = Mods
web-mods-sub = Catégories : { $categories }. Chaque version de mod est examinée par un modérateur avant d'apparaître.
web-mods-code-short = {" "}Les mods de ce jeu peuvent contenir du code.
web-mods-none = Aucun mod publié pour l'instant.
web-th-mod = Mod
web-th-category = Catégorie
web-th-author = Auteur
web-th-version = Version
web-th-downloads = Téléchargements
web-whats-new = Nouveautés
web-whats-new-sub = Extraits des notes de version du projet. Les jeux et le lanceur les affichent après chaque mise à jour.
web-on-github = sur GitHub
web-mod-by = par { $author } · { $license } · téléchargements : { $count }
web-homepage = Site web
web-mods-code = Les mods de ce jeu peuvent contenir du code. N'installez que des mods d'auteurs de confiance.
web-th-dependencies = Dépendances
web-th-size = Taille
web-th-published = Publication
web-yanked = retiré
web-download = Télécharger
web-mods-auto = Le lanceur et les jeux qui utilisent Warpzone installent automatiquement les mods avec leurs dépendances.
web-join-title = Rejoindre une partie
web-join-looking = Recherche du salon…
web-join-open = Ouvrir dans le lanceur Warpzone
web-join-own-menu = Les jeux intégrant Warpzone peuvent aussi rejoindre depuis leur propre menu en ligne avec le code du salon.
web-join-how = Comment rejoindre un salon
web-join-private = Ce salon est privé ou n'est plus ouvert. Si vous avez un lien d'invitation, ouvrez-le dans le lanceur.
web-join-line = { $game } · { $players }/{ $max } joueurs · version { $version }
web-join-description = Rejoindre un salon Warpzone
web-not-found = Introuvable
web-not-found-text = Cette page n'existe pas. <a href="/">Retour à la page d'accueil</a>.
web-tip-yes = oui
web-tip-partly = en partie
web-tip-no = pas encore pris en charge
web-tip-na = sans objet
web-badges-label = Fonctionnalités Warpzone que ce jeu ne prend pas encore en charge
web-features = Fonctionnalités Warpzone
web-features-unstated = Ce jeu n'a pas encore indiqué lesquelles des <a href="/warpzone-game">fonctionnalités recommandées</a> il prend en charge.
web-features-sub = Les <a href="/warpzone-game">fonctionnalités recommandées</a> que ce jeu prend en charge aujourd'hui. Celles qu'il ne prend pas encore en charge sont signalées sur son illustration, ici et dans le lanceur.
web-status-yes = Oui
web-status-partly = En partie
web-status-no = Pas encore
web-status-na = Sans objet
web-status-unstated = Non précisé
web-baseline-title = Fonctionnalités recommandées
web-baseline-sub = Ce que nous recommandons à un jeu sur Warpzone, et ce que la bibliothèque fait pour chaque fonctionnalité. Les jeux signalent ce qu'ils ne prennent pas encore en charge avec ces icônes, barrées, sur leur illustration.
web-baseline-agents = Pour les agents IA : ajouter Warpzone à un jeu
web-tip-unstated = { $feature } : non précisé
web-chip-singleplayer = Jouer seul
web-chip-bots = Joueurs ordinateur
web-chip-local_players = Jusqu'à { $n } sur un écran
web-chip-local_modes = Jeu sur canapé
web-chip-online_players = Jusqu'à { $n } en ligne
web-chip-coop_campaign = Campagne à plusieurs
web-chip-archon = Partager un camp
web-chip-resilient = Rejoindre et partir à tout moment
web-chip-input = Commandes
web-chip-ladder = Parties classées
web-chip-leaderboards = Classements
web-chip-achievements = Succès
web-chip-mods = Mods
web-chip-replays = Replays
web-chip-spectators = Regarder des parties
web-chip-sync = Synchro cloud
web-chip-offline = Jouable hors ligne
web-chip-translations = Langues
web-chips-partly = En partie :
web-chips-not-yet = Pas encore :
web-chips-all = Toutes les fonctions
web-how-to-play = Pour jouer : <a href="/download">installez Warpzone</a>, appuyez sur Installer pour ce jeu, et c'est parti.
web-how-to-play-data = Pour jouer : <a href="/download">installez Warpzone</a>, appuyez sur Installer pour ce jeu, et le lanceur trouve tout seul vos propres fichiers du jeu.
web-how-to-play-data-optional = Pour jouer : <a href="/download">installez Warpzone</a>, appuyez sur Installer pour ce jeu, et le lanceur trouve tout seul vos propres fichiers du jeu, si vous les avez.
web-matrix-legend = { $yes } oui · { $partly } en partie · { $no } pas encore · { $na } sans objet · ? non précisé. Survolez un repère pour les détails.
web-glance = En un coup d'œil
web-glance-sub = Les fonctionnalités que nous recommandons pour un jeu sur { $name }. Un jeu signale ce qu'il ne prend pas encore en charge — la même icône, barrée, sur son illustration dans le lanceur et ici.
web-which = Quel jeu propose quoi
web-developers = Pour les développeurs : la section <a href="{ $src }/blob/main/docs/descriptors.md#features"><code>[features]</code></a> du descripteur, le <a href="{ $src }/blob/main/docs/integration.md">guide d'intégration</a> et <a href="/for-ai-agents">le dossier pour les agents IA</a>.
web-baseline-description = Les fonctionnalités que nous recommandons pour un jeu sur Warpzone, ce que la bibliothèque fait pour chacune, et quel jeu prend en charge quoi.
web-english-only = Ce document n'existe qu'en anglais.
web-agents-formats = La même chose en Markdown : <a href="/for-ai-agents.md">/for-ai-agents.md</a> · pour les robots d'indexation et les agents : <a href="/llms.txt">/llms.txt</a>
web-agents-description = Si l'on vous a demandé de transformer un jeu en jeu warpzone.gg : les étapes et la liste de contrôle.
web-legal-contact = Contact : { $link }
web-legal-no-contact = Cette instance n'a pas publié d'adresse de contact.
web-legal-description = Ce que ce service stocke, qui peut le voir et comment le supprimer.
web-download-none = Aucun lanceur n'est encore publié ici.
web-download-sub = Le lanceur de ce serveur : il installe et met à jour tous les jeux d'ici, et lui-même.
web-download-android = Sur Android : ouvrez cette page sur le téléphone, touchez Android et autorisez votre navigateur à installer des applis quand il le demande.

# The public start page (X-Warpzone-View: public).
web-pub-nav-offers = Ce qu'elle offre
web-pub-nav-features = Fonctionnalités recommandées
web-pub-sign-in = Se connecter
web-pub-hero-1 = Une bibliothèque.
web-pub-hero-2 = Chaque jeu en ligne.
web-pub-lead = Warpzone est une bibliothèque que les jeux intègrent — en crate Rust ou en petite bibliothèque C — et un serveur qui fait le reste : salons et parties privées, connexions directes avec un relais quand elles échouent, classements, tableaux des scores, synchronisation dans le cloud, replays et mods. Un lanceur installe et met à jour chaque jeu qui l'utilise.
web-pub-description = Warpzone est une bibliothèque qui met les jeux en ligne : salons, connexions directes avec relais, classements, tableaux des scores, synchronisation, replays, mods et un lanceur.
web-pub-offers-sub = Un petit serveur et une bibliothèque. Un jeu utilise ce dont il a besoin et laisse le reste.
web-pub-o-rooms = Salons et parties privées
web-pub-o-rooms-text = Salons publics par langue, niveau et style ; parties privées avec un code à six lettres ou un lien d'invitation.
web-pub-o-net = Connexions directes
web-pub-o-net-text = Pair à pair, IPv6 d'abord, puis perçage NAT en IPv4. Quand rien ne passe, un relais transporte le trafic, chiffré de bout en bout.
web-pub-o-ranked = Classements et scores
web-pub-o-ranked-text = Matchmaking classé avec cotes OpenSkill et saisons ; scores et temps comparés par tableau et par niveau.
web-pub-o-accounts = Comptes et amis
web-pub-o-accounts-text = Des comptes sans mot de passe ni e-mail, un par manette, avec amis, groupes, présence et succès.
web-pub-o-sync = Synchronisation
web-pub-o-sync-text = Réglages, progression et sauvegardes suivent chaque joueur sur tous ses appareils, et tout fonctionne hors ligne.
web-pub-o-replays = Replays et spectateurs
web-pub-o-replays-text = Les parties sont enregistrées, se regardent en direct ou plus tard et se reprennent à n'importe quel moment.
web-pub-o-mods = Archive de mods
web-pub-o-mods-text = Des mods modérés par jeu, installés avec leurs dépendances quand un joueur rejoint un salon moddé.
web-pub-o-launcher = Lanceur et mises à jour
web-pub-o-launcher-text = Une seule application pour Linux, Windows, Steam Deck et Android installe et met à jour les jeux, montre les nouveautés et rejoint un salon en un clic.
web-pub-features-sub = Ce que nous recommandons à chaque jeu bâti sur Warpzone. Chaque jeu indique ce qu'il a ; ce qui manque est signalé.
web-pub-games-sub = Les jeux bâtis sur Warpzone, et les fonctionnalités recommandées que chacun met en œuvre.
web-pub-games-none = Aucun jeu n'est encore listé.

# The private beta (2026-12-21): /beta, where the beta key is entered.
web-beta-link = Clé bêta
web-beta-title = Bêta privée
web-beta-text = Certains jeux sont encore en bêta privée. La clé bêta les débloque sur ce site ; saisissez-la dans le lanceur (Paramètres) pour les installer et y jouer.
web-beta-placeholder = Clé bêta
web-beta-submit = Débloquer
web-beta-wrong = Cette clé n'est pas la bonne.
web-beta-on = Ce navigateur est dans la bêta privée : tous les jeux sont affichés.
web-beta-leave = Quitter la bêta
