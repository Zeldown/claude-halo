# Journal des versions

Ce qui change à chaque version de Claude Halo, pour celles et ceux qui l'utilisent. Les versions suivent le [versionnage sémantique](https://semver.org/lang/fr/) ; les bêtas finissent par `-beta.N`.

## 0.2.7 - 2026-12-10

### Corrections

- Au survol de l'island, une alerte avec des boutons (comme Ignorer) reste affichée au lieu de laisser place à la liste des sessions : ses boutons restent cliquables.

## 0.2.6 - 2026-12-10

### Corrections

- Retirer Halo en gardant vos données (`claude-halo teardown --keep-data`) garde maintenant aussi vos plugins et leurs données.
- Halo n'ouvre plus aucune fenêtre de console pour les commandes qu'il lance en arrière-plan : seul le terminal que vous demandez s'ouvre.

## 0.2.5 - 2026-12-09

### Corrections

- Un sous-agent terminé pouvait rester affiché en cours dans l'island pendant des heures, par exemple quand Halo redémarrait ou perdait un instant le contact avec Claude Code. Halo vérifie maintenant ce que fait vraiment chaque sous-agent : ceux qui ont fini quittent l'island, ceux qui reprennent reviennent.
- Un sous-agent silencieux depuis 15 minutes affiche « Sans nouvelles » au lieu d'être en cours, jusqu'à ce que sa fin soit confirmée.
- Dans une question à choix unique, un clic sur une option y répond, y compris sur l'option recommandée déjà sélectionnée.

## 0.2.4 - 2026-12-09

### Corrections

- Installer Halo par-dessus une version existante ne le débranche plus de Claude Code, et l'installeur rebranche un Halo qu'une installation précédente avait débranché. Seule la désinstallation retire le branchement.
- Brancher Claude Code depuis la ligne de commande vise toujours le programme Halo que vous utilisez vraiment.
- Ouvrir les réglages depuis l'island la replie : elle ne cache plus le haut de la fenêtre des réglages.
- Le contour de focus n'apparaît que lorsque vous naviguez au clavier, plus dès l'ouverture d'une fenêtre.

## 0.2.3 - 2026-12-09

### Améliorations

- Un appui bref sur le raccourci de dictée lance la dictée mains libres : appuyez à nouveau, tapez Échap ou cliquez sur l'island ou la barre pour l'arrêter. Elle s'arrête aussi d'elle-même après 30 secondes de silence, 10 secondes passées hors de la fenêtre où vous dictiez, ou 5 minutes.

### Corrections

- Après une mise à jour, la dictée pouvait rester à l'écoute sans fin et sans moyen de l'arrêter. Elle ne démarre plus que si vous maintenez vraiment le raccourci, jamais en tapant un caractère avec Alt Gr.
- Ouvrir Halo alors qu'il tourne déjà affiche la barre de lancement au lieu d'en lancer une deuxième copie, et après une mise à jour la nouvelle version attend que l'ancienne soit fermée.
- Le moteur vocal se ferme toujours avec Halo.

## 0.2.2 - 2026-12-08

### Améliorations

- Les plugins restent réactifs pendant qu'ils attendent un outil en ligne de commande lent, et peuvent lancer les nombreux outils installés sous forme de scripts .cmd ou .bat sous Windows.
- Après un clic sur une commande, une action ou un résultat d'un plugin, celui-ci peut ouvrir une page web dans votre navigateur. Il ne peut jamais en ouvrir une de lui-même.

### Corrections

- Dans la barre de lancement, les détails à droite d'une ligne ne disparaissent plus à côté d'un titre long.
- Les titres et les lignes de plugins coupés dans l'island et la barre affichent leur texte complet au survol.

## 0.2.1 - 2026-12-08

### Nouveautés

- Une vraie fenêtre de réglages, ouverte depuis la barre de lancement, l'island ou la nouvelle icône de la zone de notification. Retrouvez n'importe quel réglage avec la recherche, réinitialisez-en un ou tous, et naviguez au clavier.
- L'apparence avec un aperçu en direct de l'island et de la barre : thème clair ou sombre, six couleurs d'accent ou la vôtre, barre translucide, mode compact.
- Chaque raccourci se modifie, avec un avertissement quand une combinaison est déjà prise.
- Une icône dans la zone de notification pour ouvrir la barre, mettre les notifications en pause, accéder aux plugins, aux réglages et aux mises à jour, ou quitter.
- Vous pouvez choisir la commande claude qu'utilise Halo.
- Les plugins peuvent ajouter des commandes et des résultats dans la barre de lancement. Leurs vues affichent tableaux, listes, formulaires et journaux directement dans la barre. Une commande ou une action qui modifie quelque chose demande toujours votre confirmation avant.
- Collez une capture avec Ctrl+V, ou copiez ou déposez des fichiers image sur la barre de lancement, pour montrer à Claude ce que vous voulez dire. PNG, JPEG, GIF et WebP jusqu'à 5 Mo chacun ; les images restent dans la conversation quand vous l'ouvrez en session ou reprenez une tâche dans le terminal.
- Les plugins peuvent donner de nouveaux outils à Claude pour les questions et les tâches lancées par Halo ; un outil qui modifie quelque chose attend toujours votre accord dans Halo. Les plugins sont signés, s'installent depuis des registres et se mettent à jour seuls, sauf s'ils demandent plus de permissions.

### Améliorations

- Répondre aux permissions et aux questions depuis l'island est maintenant activé par défaut pour les nouvelles installations.

### Corrections

- Sous Linux, les paquets .deb et .rpm installent maintenant ce dont l'icône de la zone de notification a besoin.

## 0.2.0 - 2026-12-08

### Nouveautés

- Halo arrive sur macOS : une image disque pour les Mac Apple silicon et Intel, l'island sous la barre des menus et la barre de lancement sur Contrôle+Option+Espace. Une page d'aide explique comment ouvrir une app qui n'est pas encore notarisée.
- Halo arrive sur Linux : AppImage, paquets .deb et .rpm, avec la barre de lancement sur Ctrl+Alt+Espace. Sous Wayland, la page d'aide montre comment lier la barre à un raccourci de votre bureau.
- Mises à jour automatiques sur macOS et avec l'AppImage ; avec les paquets .deb et .rpm, Halo vous prévient qu'une nouvelle version est prête et l'installe d'un clic.

### Corrections

- Les questions posées depuis la barre de lancement n'apparaissent plus comme des sessions dans l'island ni dans vos sessions récentes.
- Une session dont le terminal a été fermé quitte l'island tout de suite.
- L'alerte d'usage ne s'affiche qu'une fois par seuil (80, 90 et 95 %), se ferme seule, puis reste en petit pourcentage dans l'island.
- Dans la barre de lancement, la ligne en surbrillance suit le pointeur et chaque élément cliquable affiche une main.

## 0.1.0 - 2026-12-08

### Nouveautés

- Une island en haut de l'écran suit chaque session Claude Code : outil en cours, sous-agents, durée et limites d'usage, et se fait discrète quand rien ne se passe.
- Répondez aux permissions et aux questions depuis l'island, sans changer de fenêtre, y compris dans les jeux en plein écran grâce à des touches dédiées.
- Une barre de lancement sur Alt+Espace pour interroger Claude de partout, lancer une tâche ou continuer dans une session du terminal de votre choix.
- Dictée vocale (Ctrl+Alt+D) et lecture des réponses à voix haute (Ctrl+Alt+L), exécutées sur votre PC.
- L'état du Remote Control pour chaque session, avec un démarrage automatique facultatif quand c'est sûr.
- Un assistant au premier lancement, et des mises à jour automatiques installées au redémarrage de Halo, avec retour à la version précédente si une nouvelle ne démarre pas.
- En français et en anglais.
