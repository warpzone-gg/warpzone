## Ce qu'est ce service

Ce service est un projet personnel. Il met en relation les joueurs de jeux open
source : salons, appariement, meilleurs scores, archive de mods et synchronisation
des réglages et des sauvegardes. Vous n'avez besoin ni d'adresse e-mail ni de mot
de passe pour l'utiliser.

## Ce qui est stocké, et pourquoi

| Quoi | Pourquoi |
|---|---|
| Nom d'utilisateur, date de sa création, clés publiques de vos appareils | pour vous permettre de vous connecter et garantir l'unicité des noms |
| Cotes, résultats de parties, entrées des meilleurs scores | parties classées et meilleurs scores |
| Mods que vous publiez, signalements, notes des modérateurs | archive de mods et modération |
| Progression, réglages et sauvegardes synchronisés par les jeux, avec le nom de l'appareil qui les a écrits | pour qu'ils vous suivent sur vos autres appareils |
| Amis, demandes d'amis, joueurs que vous avez bloqués, votre code ami, votre choix d'apparaître hors ligne | la liste d'amis |
| Succès | votre profil |
| Rediffusions que vous envoyez, et comptes qui y ont joué | visionnage et partage des rediffusions |
| Retours et rapports de plantage que vous choisissez d'envoyer : le jeu, votre texte, la version et ce que le programme a joint, comme votre système d'exploitation, votre architecture et les dernières lignes de journal | pour corriger les problèmes. Supprimés après 180 jours |

Les personnes en ligne, les salons où vous vous trouvez et vos adresses réseau
utilisées pour la connexion sont conservés en mémoire pendant que vous jouez et ne
sont pas stockés.

Ce serveur ne stocke pas : les adresses e-mail, les mots de passe, les adresses IP
(utilisées en mémoire pour les connexions et les limites de débit), les discussions
(il n'y en a pas), ni un historique indiquant quand ou combien de temps vous jouez,
même si une sauvegarde ou une rediffusion peut indiquer sa durée. Cela connaît deux
limites : le serveur web placé devant ce service conserve normalement des journaux
d'accès contenant les adresses IP, et les joueurs connectés directement à vous
peuvent voir votre adresse IP, comme dans tout jeu en pair à pair.

## Qui peut voir quoi

* **Tout le monde** : les noms d'utilisateur, les cotes, les résultats de parties,
  les entrées des meilleurs scores, les mods publiés, les succès, les salons publics
  et les rediffusions classées avec les noms de leurs joueurs.
* **Vos amis** : si vous êtes en ligne et à quoi vous jouez, sauf si vous apparaissez
  hors ligne, ainsi que vos salons réservés aux amis. Personne d'autre ne voit ces
  informations, et un compte que vous avez bloqué ne voit ni les unes ni les autres.
* **Les joueurs d'une partie, et toute personne avec qui ils partagent un lien** : une
  rediffusion non classée.
* **Les modérateurs** : les signalements et ce qui est signalé.
* **Les mainteneurs de Warpzone, dont les outils d'IA peuvent les lire, et les
  personnes qui s'occupent d'un jeu** : les retours et rapports de plantage envoyés
  à son sujet.
* **Les autres serveurs**, si celui-ci coopère avec eux : les salons publics et les
  noms de leurs hôtes. Lorsque vous rejoignez un salon sur un autre serveur, celui-ci
  voit votre nom d'utilisateur et la clé publique de votre appareil.
* **Vous uniquement** : votre liste d'amis, vos demandes et vos blocages, ainsi que
  vos données synchronisées.

Quiconque exploite ce service peut lire tout ce qu'il stocke.

## Comment le supprimer

Dans le lanceur, *Joueurs* → *Supprimer le compte*, ou `wz delete-account`, ou
`DELETE /api/v1/accounts/me`. Cela supprime le compte, ses appareils, ses cotes,
ses scores, ses données synchronisées, ses amis, ses demandes, ses blocages, ses
succès, les rediffusions qu'il a envoyées et les retours que vous avez envoyés en
étant connecté. Dans les rediffusions des autres joueurs, votre nom devient
« joueur supprimé ». Les mods que vous avez publiés restent, sans propriétaire, car
d'autres mods peuvent en dépendre. Les parties passées et les signalements que vous
avez déposés conservent un numéro à la place de votre compte, qui ne renvoie plus
à aucun nom.

## Comment signaler un contenu

Vous n'avez pas besoin de compte. Écrivez à l'adresse de contact indiquée en haut
de cette page, si cette instance en a publié une, en précisant de quoi il s'agit et
où vous l'avez vu. Avec un compte, les modérateurs reçoivent aussi les signalements
via `POST /api/v1/reports`.
