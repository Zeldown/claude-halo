# Journal des versions

Ce qui change à chaque version de Claude Halo, pour celles et ceux qui l'utilisent. Les versions suivent le [versionnage sémantique](https://semver.org/lang/fr/) ; les bêtas finissent par `-beta.N`.

## 0.2.1 - 2026-12-08

### Nouveautés

- Product page with features, SEO tags & sitemap.
- Settings window, typed settings & tray icon.
- Plugin commands & sources in the bar.
- User-facing README with generated visuals.

### Corrections

- Appindicator dependency for the Linux tray icon.
- Release notes point Mac users to the help page.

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
