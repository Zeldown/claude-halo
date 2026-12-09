<div align="center">

# Claude Halo

**La Dynamic Island et la barre de lancement de Claude Code.**

Voyez ce que fait chaque session Claude, répondez-lui sans quitter ce que vous faites, et interrogez Claude de partout.

<a href="https://zeldown.github.io/claude-halo/fr/"><img src="docs/images/readme/fr/download-windows.png" height="44" alt="Télécharger pour Windows"></a>&nbsp;
<a href="https://zeldown.github.io/claude-halo/fr/"><img src="docs/images/readme/fr/download-macos.png" height="44" alt="Télécharger pour macOS"></a>&nbsp;
<a href="https://zeldown.github.io/claude-halo/fr/"><img src="docs/images/readme/fr/download-linux.png" height="44" alt="Télécharger pour Linux"></a>

<sub>Gratuit et open source · Windows, macOS et Linux · Français et anglais · Projet non officiel, sans lien avec Anthropic</sub>

<img src="docs/images/readme/fr/hero.webp" alt="L'island en haut de l'écran suit une session, demande une permission et un choix, puis montre toutes les sessions">

[English](README.md) · Français

</div>

## Toutes vos sessions d'un coup d'œil

Une petite island en haut de l'écran montre ce que fait chaque session Claude Code : l'étape en cours, les sous-agents au travail, depuis combien de temps elle tourne. Survolez-la pour voir toutes vos sessions, leur projet et leur branche, et ce qu'il reste de vos limites sur 5 heures et sur la semaine. Quand rien ne se passe, elle se réduit à une fine pilule, et elle disparaît quand aucune session n'est ouverte.

![Toutes les sessions, leurs sous-agents et les limites d'usage dans l'island ouverte](docs/images/readme/fr/sessions.png)

## Répondez sans changer de fenêtre

Quand Claude a besoin d'une permission ou vous pose une question, l'island s'ouvre d'elle-même, sans voler le focus de ce que vous tapez. Autorisez, refusez, ou autorisez pour de bon dans ce projet ; choisissez une réponse et envoyez-la. Dans un jeu en plein écran, une pilule discrète et deux touches de réponse vous laissent répondre sans quitter la partie.

![Une demande de permission traitée depuis l'island, au-dessus du terminal](docs/images/readme/fr/permission.png)

## Interrogez Claude de partout

Appuyez sur **Alt+Espace** (⌃⌥Espace sur Mac, Ctrl+Alt+Espace sous Linux) et posez votre question. Claude répond directement dans la barre, peut chercher sur le web, et vous choisissez le modèle et l'effort. Collez une capture avec **Ctrl+V** ou déposez des images sur la barre pour montrer à Claude ce que vous voulez dire. Une touche de plus transforme la conversation en vraie session Claude Code, dans le terminal et le projet de votre choix.

![Une réponse dans la barre de lancement](docs/images/readme/fr/bar.png)

## Confiez une tâche

Lancez une tâche depuis la barre et continuez votre travail : Claude la mène en arrière-plan, et chaque permission dont il a besoin s'affiche dans la barre et dans l'island. Reprenez-la dans un terminal quand vous voulez.

![Une tâche en attente de permission dans la barre de lancement](docs/images/readme/fr/task.png)

## Parlez au lieu de taper

Maintenez **Ctrl+Alt+D** et parlez, ou appuyez brièvement pour dicter les mains libres jusqu'au prochain appui, à Échap ou à un clic sur l'island : vos mots arrivent dans la barre ou dans l'invite du terminal au premier plan, sans être envoyés. Claude corrige les termes techniques mal compris grâce au vocabulaire de votre projet et vous montre ce qu'il a changé. **Ctrl+Alt+L** lit la dernière réponse à voix haute. La reconnaissance et les voix tournent sur votre ordinateur.

![Un texte dicté, corrigé et en attente de confirmation dans l'island](docs/images/readme/fr/voice.png)

## Continuez sur votre téléphone

L'island montre quelles sessions ont le Remote Control activé, pour les suivre depuis l'app Claude. Ouvrez une session depuis la barre avec le Remote Control déjà actif, ou laissez Halo l'activer sur une session en attente (facultatif, désactivé par défaut).

![L'état du Remote Control de chaque session](docs/images/readme/fr/remote.png)

## Vos outils dans l'island et la barre

Les plugins amènent vos builds, vos revues et vos déploiements dans l'island, et leurs commandes et résultats dans la barre de lancement, avec leurs propres boutons, dans le style de Halo. Ils tournent isolés et n'obtiennent que ce que vous autorisez. Un annuaire de plugins et un kit pour les développeurs arrivent.

![Une alerte de plugin dans l'island](docs/images/readme/fr/plugins.png)

## Installation en un clic

Prenez l'installateur de votre système sur la [page de téléchargement](https://zeldown.github.io/claude-halo/fr/). Au premier lancement, un court assistant vérifie que Claude Code est installé et connecté, explique chaque option en une phrase et montre exactement ce qui va changer avant de relier Halo à Claude. Deux visites guidées présentent ensuite l'island et la barre.

- **Les mises à jour** s'installent toutes seules au redémarrage de Halo, vérifiées par la signature propre à Halo. Si une nouvelle version ne démarre pas, Halo revient à la précédente.
- **La désinstallation** retire tout ce que Halo a ajouté, et rien d'autre.
- **Vos données restent les vôtres.** Halo n'a ni serveur ni compte. Il ne parle à Claude que par la commande `claude` que vous utilisez déjà, et ne lit jamais vos identifiants.

Nécessite [Claude Code](https://code.claude.com), installé et connecté. Les versions ne sont pas encore signées : Windows peut prévenir avant le premier lancement, et un Mac demande [une autorisation](https://zeldown.github.io/claude-halo/fr/mac/). Sous Linux, [les commandes de chaque paquet](https://zeldown.github.io/claude-halo/fr/linux/) sont prêtes à copier.

## Pour les développeurs

Fonctionnement, compilation, ligne de commande, langues et plugins : voir [la documentation pour les développeurs](docs/development.md) (en anglais). Les changements sont dans le [journal des versions](CHANGELOG.fr.md).

## Licence

[MIT](LICENSE). La police Inter est distribuée sous licence SIL Open Font License (`ui/fonts/LICENSE.txt`).

Claude Halo est un projet non officiel, sans lien avec Anthropic ni approuvé par Anthropic. Claude et Claude Code sont des marques d'Anthropic.
