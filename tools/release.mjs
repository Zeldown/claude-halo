import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

export const REPOSITORY = "Zeldown/claude-halo";
export const PAGES = "https://zeldown.github.io/claude-halo/";
export const PACKAGE = "Zeldown.ClaudeHalo";

const GROUPS = [
	{ type: "feat", en: "Added", fr: "Nouveautés" },
	{ type: "perf", en: "Improved", fr: "Améliorations" },
	{ type: "fix", en: "Fixed", fr: "Corrections" }
];

const LOCALES = {
	en: {
		file: "CHANGELOG.md",
		lang: "en",
		path: "",
		title: "Claude Halo · Dynamic Island & launcher for Claude Code",
		description: "Follow every Claude Code session from an island at the top of the screen, answer permissions without switching windows, and ask Claude from anywhere with Alt+Space.",
		tagline: "Dynamic Island and launch bar for Claude Code",
		lead: "Follow every session from the top of your screen, answer permissions and questions without switching windows, and ask Claude from anywhere with Alt+Space.",
		download: "Download for Windows",
		downloadMac: "Download for macOS",
		details: "Windows 10 and 11, 64-bit",
		detailsMac: "macOS 11 or later, Apple silicon and Intel",
		msi: "MSI package",
		notes: "What's new",
		releases: "All releases",
		source: "Source code",
		beta: "Beta {version} is available.",
		betaLink: "Try it",
		unsignedTitle: "Not code-signed yet",
		unsigned: "Windows SmartScreen may warn before the first launch. Choose More info, then Run anyway. Updates are verified with Halo's own signature.",
		unsignedMac: "On a Mac, allow it once in System Settings.",
		macHelp: "First launch on a Mac",
		requires: "Requires Claude Code, installed and signed in. The setup checks it for you.",
		macTitle: "Open Claude Halo on a Mac",
		macDescription: "Claude Halo is not notarized by Apple yet: here is how to allow it once on macOS.",
		macLead: "Claude Halo is not notarized by Apple yet, so macOS asks you to allow it once. It takes a minute.",
		macStep1Title: "Install",
		macStep1: "Open the .dmg file and drag Claude Halo into the Applications folder.",
		macStep2Title: "Open it once",
		macStep2: "Open Claude Halo from Applications. macOS says it cannot verify the app: choose Done, not Move to Trash.",
		macStep3Title: "Allow it",
		macStep3: "Open System Settings, then Privacy & Security. Under Security, next to the message about Claude Halo, choose Open Anyway and confirm with your password or Touch ID.",
		macStep4Title: "Done",
		macStep4: "Claude Halo opens and starts its setup. macOS won't ask again, and updates install on their own, checked with Halo's own signature.",
		macWhyTitle: "Why this step?",
		macWhy: "Apple notarization needs a paid developer account. Until then, the app is signed locally, and its source code is public on GitHub.",
		macTerminalTitle: "From Terminal",
		macTerminal: "If you prefer, this command removes the download mark from the app:",
		macShortcutsTitle: "Shortcuts on a Mac",
		macShortcuts: "⌃⌥Space opens the bar. ⌃⌥⇧Space pins or unpins the island.",
		downloadLinux: "Download for Linux",
		detailsLinux: "AppImage, .deb and .rpm, 64-bit",
		linuxHelp: "Install on Linux",
		linuxTitle: "Install Claude Halo on Linux",
		linuxDescription: "Install Claude Halo on Linux with the AppImage, the .deb or the .rpm package, and set up its shortcuts on X11 and Wayland.",
		linuxLead: "Pick the format of your distribution. The AppImage works everywhere and updates itself.",
		linuxStep1Title: "AppImage, any distribution",
		linuxStep1: "Make the file executable, then open it. Updates install on their own when Halo restarts.",
		linuxStep2Title: "Ubuntu, Debian and derivatives",
		linuxStep2: "Install the .deb package. Halo offers each new version and asks for your password to install it.",
		linuxStep3Title: "Fedora, openSUSE and derivatives",
		linuxStep3: "Install the .rpm package. Halo offers each new version and asks for your password to install it.",
		linuxShortcutsTitle: "Shortcuts on Linux",
		linuxShortcuts: "Ctrl+Alt+Space opens the bar. Ctrl+Alt+Shift+Space pins or unpins the island. Alt+Space stays free for your desktop's window menu.",
		linuxWaylandTitle: "On Wayland",
		linuxWayland: "Halo runs through XWayland to stay on top of your windows without taking focus. Global shortcuts belong to your desktop: add one that runs the command below. In GNOME, Settings, Keyboard, Custom Shortcuts; in KDE Plasma, System Settings, Shortcuts, Add Command. With an AppImage, put the path of the file before bar.",
		linuxSwayTitle: "Sway and Hyprland",
		linuxFallbackTitle: "If the island does not stay on top",
		linuxFallback: "Without XWayland, the compositor does not let a window stay on top without focus: Halo then opens as a regular window. Install XWayland (the xwayland package), then restart Halo. On X11, transparency needs a compositor, which every major desktop has.",
		linuxRequires: "Requires WebKitGTK 4.1, included with Ubuntu 22.04, Debian 12, Fedora 38 and later, and Claude Code, installed and signed in.",
		back: "Back to download",
		other: "Français",
		otherPath: "fr/",
		version: "Version {version}",
		size: "{size} MB",
		none: "No release yet.",
		footer: "Unofficial project, not affiliated with Anthropic. MIT License.",
		locale: "en_US",
		heroAlt: "The island at the top of the screen follows a session, asks for a permission and a choice, then shows every session",
		featuresTitle: "Everything Claude Code does, without leaving what you do",
		featureSessionsTitle: "Every session at a glance",
		featureSessions: "A small island at the top of your screen shows what each session is doing, its subagents and how long it has been running. Hover it for all your sessions and your 5-hour and weekly limits.",
		featureSessionsAlt: "All sessions, their subagents and the usage limits in the expanded island",
		featureAnswerTitle: "Answer without switching windows",
		featureAnswer: "Permissions and questions open in the island without taking the focus. Allow, deny or answer in one click, even in a full-screen game with two answer keys.",
		featureAnswerAlt: "A permission request answered from the island, above the terminal",
		featureBarTitle: "Ask Claude from anywhere",
		featureBar: "Alt+Space opens the launch bar (⌃⌥Space on a Mac, Ctrl+Alt+Space on Linux). Claude answers right there, searches the web if needed, sees the screenshots you paste, and the conversation becomes a full session in one key.",
		featureBarAlt: "An answer in the launch bar",
		featureTaskTitle: "Hand over a task",
		featureTask: "Start a task from the bar and keep working. Each permission it needs shows up in the bar and in the island, and you can take it over in a terminal at any time.",
		featureTaskAlt: "A task waiting for a permission in the launch bar",
		featureVoiceTitle: "Talk instead of typing",
		featureVoice: "Hold Ctrl+Alt+D and speak. Claude fixes the technical terms it misheard with your project's vocabulary, and Ctrl+Alt+L reads answers aloud. Voices run on your computer.",
		featureVoiceAlt: "Dictated text, corrected and waiting for confirmation in the island",
		featureRemoteTitle: "Continue on your phone",
		featureRemote: "See which sessions have Remote Control on, open a session with it already on, or let Halo turn it on for a waiting session.",
		featureRemoteAlt: "Remote Control status for each session",
		featurePluginsTitle: "Your tools in the island and the bar",
		featurePlugins: "Plugins bring builds, reviews and deployments into the island, and their commands into the bar. They run isolated and only get what you allow.",
		featurePluginsAlt: "A plugin alert in the island"
	},
	fr: {
		file: "CHANGELOG.fr.md",
		lang: "fr",
		path: "fr/",
		title: "Claude Halo · Dynamic Island et barre de lancement pour Claude Code",
		description: "Suivez chaque session Claude Code depuis une island en haut de l'écran, répondez aux permissions sans changer de fenêtre et interrogez Claude de partout avec Alt+Espace.",
		tagline: "Dynamic Island et barre de lancement pour Claude Code",
		lead: "Suivez chaque session depuis le haut de l'écran, répondez aux permissions et aux questions sans changer de fenêtre, et interrogez Claude de partout avec Alt+Espace.",
		download: "Télécharger pour Windows",
		downloadMac: "Télécharger pour macOS",
		details: "Windows 10 et 11, 64 bits",
		detailsMac: "macOS 11 ou plus récent, Apple silicon et Intel",
		msi: "Paquet MSI",
		notes: "Nouveautés",
		releases: "Toutes les versions",
		source: "Code source",
		beta: "La bêta {version} est disponible.",
		betaLink: "L'essayer",
		unsignedTitle: "Pas encore signé",
		unsigned: "Windows SmartScreen peut prévenir avant le premier lancement. Choisissez Informations complémentaires, puis Exécuter quand même. Les mises à jour sont vérifiées par la signature propre à Halo.",
		unsignedMac: "Sur Mac, autorisez-le une fois dans Réglages Système.",
		macHelp: "Premier lancement sur Mac",
		requires: "Nécessite Claude Code, installé et connecté. L'installation le vérifie pour vous.",
		macTitle: "Ouvrir Claude Halo sur Mac",
		macDescription: "Claude Halo n'est pas encore notarié par Apple : voici comment l'autoriser une fois sur macOS.",
		macLead: "Claude Halo n'est pas encore notarié par Apple : macOS demande de l'autoriser une fois. Cela prend une minute.",
		macStep1Title: "Installer",
		macStep1: "Ouvrez le fichier .dmg et faites glisser Claude Halo dans le dossier Applications.",
		macStep2Title: "L'ouvrir une fois",
		macStep2: "Ouvrez Claude Halo depuis Applications. macOS indique qu'il ne peut pas vérifier l'app : choisissez Terminé, pas Placer dans la corbeille.",
		macStep3Title: "L'autoriser",
		macStep3: "Ouvrez Réglages Système, puis Confidentialité et sécurité. Dans Sécurité, à côté du message sur Claude Halo, choisissez Ouvrir quand même et confirmez avec votre mot de passe ou Touch ID.",
		macStep4Title: "C'est prêt",
		macStep4: "Claude Halo s'ouvre et lance sa configuration. macOS ne le redemande plus, et les mises à jour s'installent seules, vérifiées par la signature propre à Halo.",
		macWhyTitle: "Pourquoi cette étape ?",
		macWhy: "La notarisation d'Apple demande un compte développeur payant. En attendant, l'app est signée localement et son code source est public sur GitHub.",
		macTerminalTitle: "Depuis le Terminal",
		macTerminal: "Si vous préférez, cette commande retire la marque de téléchargement de l'app :",
		macShortcutsTitle: "Raccourcis sur Mac",
		macShortcuts: "⌃⌥Espace ouvre la barre. ⌃⌥⇧Espace épingle ou libère l'island.",
		downloadLinux: "Télécharger pour Linux",
		detailsLinux: "AppImage, .deb et .rpm, 64 bits",
		linuxHelp: "Installer sur Linux",
		linuxTitle: "Installer Claude Halo sur Linux",
		linuxDescription: "Installez Claude Halo sur Linux avec l'AppImage, le paquet .deb ou le paquet .rpm, et réglez ses raccourcis sous X11 et Wayland.",
		linuxLead: "Choisissez le format de votre distribution. L'AppImage marche partout et se met à jour toute seule.",
		linuxStep1Title: "AppImage, toutes distributions",
		linuxStep1: "Rendez le fichier exécutable, puis ouvrez-le. Les mises à jour s'installent seules au redémarrage de Halo.",
		linuxStep2Title: "Ubuntu, Debian et dérivées",
		linuxStep2: "Installez le paquet .deb. Halo propose chaque nouvelle version et demande votre mot de passe pour l'installer.",
		linuxStep3Title: "Fedora, openSUSE et dérivées",
		linuxStep3: "Installez le paquet .rpm. Halo propose chaque nouvelle version et demande votre mot de passe pour l'installer.",
		linuxShortcutsTitle: "Raccourcis sur Linux",
		linuxShortcuts: "Ctrl+Alt+Espace ouvre la barre. Ctrl+Alt+Maj+Espace épingle ou libère l'island. Alt+Espace reste libre pour le menu des fenêtres de votre bureau.",
		linuxWaylandTitle: "Sous Wayland",
		linuxWayland: "Halo passe par XWayland pour rester au-dessus de vos fenêtres sans prendre le focus. Les raccourcis globaux appartiennent à votre bureau : ajoutez-en un qui lance la commande ci-dessous. Dans GNOME, Paramètres, Clavier, Raccourcis personnalisés ; dans KDE Plasma, Configuration du système, Raccourcis, Ajouter une commande. Avec une AppImage, mettez le chemin du fichier devant bar.",
		linuxSwayTitle: "Sway et Hyprland",
		linuxFallbackTitle: "Si l'island ne reste pas au-dessus",
		linuxFallback: "Sans XWayland, le compositeur ne permet pas à une fenêtre de rester au-dessus sans prendre le focus : Halo s'ouvre alors comme une fenêtre normale. Installez XWayland (paquet xwayland), puis relancez Halo. Sous X11, la transparence demande un compositeur, présent sur tous les bureaux courants.",
		linuxRequires: "Nécessite WebKitGTK 4.1, fourni avec Ubuntu 22.04, Debian 12, Fedora 38 et plus récents, et Claude Code, installé et connecté.",
		back: "Retour au téléchargement",
		other: "English",
		otherPath: "../",
		version: "Version {version}",
		size: "{size} Mo",
		none: "Aucune version pour l'instant.",
		footer: "Projet non officiel, sans lien avec Anthropic. Licence MIT.",
		locale: "fr_FR",
		heroAlt: "L'island en haut de l'écran suit une session, demande une permission et un choix, puis montre toutes les sessions",
		featuresTitle: "Tout ce que fait Claude Code, sans quitter ce que vous faites",
		featureSessionsTitle: "Toutes vos sessions d'un coup d'œil",
		featureSessions: "Une petite island en haut de l'écran montre ce que fait chaque session, ses sous-agents et depuis combien de temps elle tourne. Survolez-la pour voir toutes vos sessions et vos limites sur 5 heures et sur la semaine.",
		featureSessionsAlt: "Toutes les sessions, leurs sous-agents et les limites d'usage dans l'island ouverte",
		featureAnswerTitle: "Répondez sans changer de fenêtre",
		featureAnswer: "Permissions et questions s'ouvrent dans l'island sans voler le focus. Autorisez, refusez ou répondez d'un clic, même dans un jeu en plein écran grâce à deux touches de réponse.",
		featureAnswerAlt: "Une demande de permission traitée depuis l'island, au-dessus du terminal",
		featureBarTitle: "Interrogez Claude de partout",
		featureBar: "Alt+Espace ouvre la barre de lancement (⌃⌥Espace sur Mac, Ctrl+Alt+Espace sous Linux). Claude répond sur place, cherche sur le web si besoin, voit les captures que vous collez, et la conversation devient une vraie session d'une touche.",
		featureBarAlt: "Une réponse dans la barre de lancement",
		featureTaskTitle: "Confiez une tâche",
		featureTask: "Lancez une tâche depuis la barre et continuez votre travail. Chaque permission s'affiche dans la barre et dans l'island, et vous la reprenez dans un terminal quand vous voulez.",
		featureTaskAlt: "Une tâche en attente de permission dans la barre de lancement",
		featureVoiceTitle: "Parlez au lieu de taper",
		featureVoice: "Maintenez Ctrl+Alt+D et parlez. Claude corrige les termes techniques mal compris grâce au vocabulaire du projet, et Ctrl+Alt+L lit les réponses à voix haute. Les voix tournent sur votre ordinateur.",
		featureVoiceAlt: "Un texte dicté, corrigé et en attente de confirmation dans l'island",
		featureRemoteTitle: "Continuez sur votre téléphone",
		featureRemote: "Voyez quelles sessions ont le Remote Control activé, ouvrez une session avec lui déjà actif, ou laissez Halo l'activer sur une session en attente.",
		featureRemoteAlt: "L'état du Remote Control de chaque session",
		featurePluginsTitle: "Vos outils dans l'island et la barre",
		featurePlugins: "Les plugins amènent builds, revues et déploiements dans l'island, et leurs commandes dans la barre. Ils tournent isolés et n'obtiennent que ce que vous autorisez.",
		featurePluginsAlt: "Une alerte de plugin dans l'island"
	}
};

export function parseVersion(text) {
	const match = /^v?(\d+)\.(\d+)\.(\d+)(?:-([a-z]+)\.(\d+))?$/.exec(String(text).trim());
	if (!match) {
		return null;
	}
	return { core: [Number(match[1]), Number(match[2]), Number(match[3])], pre: match[4] ? [match[4], Number(match[5])] : null };
}

export function formatVersion(version) {
	return version.core.join(".") + (version.pre ? "-" + version.pre[0] + "." + version.pre[1] : "");
}

export function compareVersions(left, right) {
	const a = typeof left === "string" ? parseVersion(left) : left;
	const b = typeof right === "string" ? parseVersion(right) : right;
	for (let index = 0; index < 3; index++) {
		if (a.core[index] !== b.core[index]) {
			return a.core[index] - b.core[index];
		}
	}
	if (!a.pre || !b.pre) {
		return (a.pre ? -1 : 0) - (b.pre ? -1 : 0);
	}
	return a.pre[0] === b.pre[0] ? a.pre[1] - b.pre[1] : a.pre[0] < b.pre[0] ? -1 : 1;
}

export function nextVersion(current, bump) {
	if (parseVersion(bump)) {
		return formatVersion(parseVersion(bump));
	}
	const version = parseVersion(current);
	const [major, minor, patch] = version.core;
	if (bump === "beta") {
		if (version.pre && version.pre[0] === "beta") {
			return formatVersion({ core: version.core, pre: ["beta", version.pre[1] + 1] });
		}
		return formatVersion({ core: version.pre ? version.core : [major, minor + 1, 0], pre: ["beta", 1] });
	}
	if (version.pre) {
		const finished = bump === "patch" || bump === "minor" && patch === 0 || bump === "major" && minor === 0 && patch === 0;
		if (finished) {
			return formatVersion({ core: version.core, pre: null });
		}
	}
	const core = { major: [major + 1, 0, 0], minor: [major, minor + 1, 0], patch: [major, minor, patch + 1] }[bump];
	if (!core) {
		throw new Error("Unknown bump: " + bump + " (patch, minor, major, beta or x.y.z)");
	}
	return formatVersion({ core, pre: null });
}

export function parseCommit(subject) {
	const match = /^(\w+): (.+?) \((.+)\)$/.exec(subject.trim());
	return match ? { type: match[1], title: match[2] } : null;
}

export function draft(subjects, language) {
	const commits = subjects.map(parseCommit).filter(Boolean);
	const sections = [];
	for (const group of GROUPS) {
		const titles = [...new Set(commits.filter((commit) => commit.type === group.type).map((commit) => commit.title))];
		if (titles.length) {
			sections.push("### " + group[language] + "\n\n" + titles.map((title) => "- " + title[0].toUpperCase() + title.slice(1) + ".").join("\n"));
		}
	}
	return sections.join("\n\n");
}

function headingPattern(version) {
	return new RegExp("^## \\[?v?" + version.replace(/[.]/g, "\\.") + "\\]?(?:\\s|$)", "m");
}

export function section(markdown, version) {
	const text = markdown.replace(/\r\n/g, "\n");
	const start = text.search(headingPattern(version));
	if (start < 0) {
		return null;
	}
	const body = text.slice(text.indexOf("\n", start) + 1);
	const end = body.search(/^## /m);
	return (end < 0 ? body : body.slice(0, end)).trim();
}

export function insertSection(markdown, version, date, body) {
	const text = markdown.replace(/\r\n/g, "\n");
	const block = "## " + version + " - " + date + "\n\n" + body.trim() + "\n";
	if (section(text, version) !== null) {
		const start = text.search(headingPattern(version));
		const rest = text.slice(text.indexOf("\n", start) + 1);
		const end = rest.search(/^## /m);
		return text.slice(0, start) + block + (end < 0 ? "" : "\n" + rest.slice(end));
	}
	const first = text.search(/^## /m);
	if (first < 0) {
		return text.trimEnd() + "\n\n" + block;
	}
	return text.slice(0, first) + block + "\n" + text.slice(first);
}

export function plainItems(body) {
	return (body || "").split("\n").filter((line) => line.startsWith("- ")).map((line) => line.slice(2).replace(/\[([^\]]+)\]\([^)]+\)/g, "$1").replace(/\*\*|`/g, "").trim());
}

export function releaseNotes(english, french, version) {
	const parsed = parseVersion(version);
	const unsigned = "> This build is not code-signed yet: Windows SmartScreen may warn before the first launch (More info, then Run anyway), and a Mac asks for one approval ([first launch on a Mac](" + PAGES + "mac/)). Updates are verified with Halo's own signature.";
	const beta = parsed && parsed.pre ? "> Beta: for the beta update channel (Settings, Updates).\n\n" : "";
	return beta + (section(english, version) || "") + "\n\n" + unsigned + "\n\n<details>\n<summary>Français</summary>\n\n" + (section(french, version) || "") + "\n\n> Cette version n'est pas encore signée : Windows SmartScreen peut prévenir avant le premier lancement (Informations complémentaires, puis Exécuter quand même), et un Mac demande une autorisation ([premier lancement sur Mac](" + PAGES + "fr/mac/)). Les mises à jour sont vérifiées par la signature propre à Halo.\n\n</details>\n";
}

export function readVersion(root) {
	return /\[workspace\.package\][^[]*?version = "([^"]+)"/.exec(readFileSync(join(root, "Cargo.toml"), "utf8"))[1];
}

function workspacePackages(root) {
	const names = [];
	const members = /members = \[([^\]]*)\]/.exec(readFileSync(join(root, "Cargo.toml"), "utf8"))[1].match(/"([^"]+)"/g).map((member) => member.slice(1, -1));
	for (const member of members) {
		const manifest = readFileSync(join(root, member, "Cargo.toml"), "utf8");
		if (/^version\.workspace = true$/m.test(manifest)) {
			names.push(/^name = "([^"]+)"/m.exec(manifest)[1]);
		}
	}
	return names;
}

export function writeVersion(root, version) {
	const previous = readVersion(root);
	const manifest = join(root, "Cargo.toml");
	writeFileSync(manifest, readFileSync(manifest, "utf8").replace(/(\[workspace\.package\][^[]*?version = ")[^"]+"/, "$1" + version + "\""));
	const lock = join(root, "Cargo.lock");
	let text = readFileSync(lock, "utf8");
	for (const name of workspacePackages(root)) {
		text = text.replace(new RegExp("(name = \"" + name + "\"\\r?\\nversion = \")" + previous.replace(/[.]/g, "\\.") + "\""), "$1" + version + "\"");
	}
	writeFileSync(lock, text);
}

function git(root, args) {
	return execFileSync("git", args, { cwd: root, encoding: "utf8", windowsHide: true, stdio: ["ignore", "pipe", "ignore"] }).trim();
}

function lastTag(root) {
	try {
		return git(root, ["describe", "--tags", "--abbrev=0", "--match", "v*"]);
	} catch {
		return null;
	}
}

function subjectsSince(root) {
	const tag = lastTag(root);
	const output = git(root, ["log", "--format=%s", tag ? tag + "..HEAD" : "HEAD"]);
	return output ? output.split("\n") : [];
}

function changelog(root, language) {
	const path = join(root, LOCALES[language].file);
	return existsSync(path) ? readFileSync(path, "utf8") : "";
}

export function prepare(root, bump, date) {
	const version = nextVersion(readVersion(root), bump);
	const subjects = subjectsSince(root);
	writeVersion(root, version);
	for (const language of ["en", "fr"]) {
		const body = draft(subjects, language) || (language === "en" ? "### Fixed\n\n- Small fixes." : "### Corrections\n\n- Petites corrections.");
		writeFileSync(join(root, LOCALES[language].file), insertSection(changelog(root, language), version, date, body));
	}
	return version;
}

export function rewritePrompt(version, subjects, english, french) {
	return [
		"You write the release notes of Claude Halo " + version + ", a desktop app for everyone: a Dynamic Island that follows Claude Code sessions and a launch bar (Alt+Space) to ask Claude from anywhere.",
		"Rewrite the draft below for users, not developers: what they can now do or what works better, short and concrete, no internal names, no file names, no commit jargon, no emoji, no marketing superlatives.",
		"Merge related items, drop items that users cannot notice, keep at most 8 bullets. Use only the headings of the draft (### Added, ### Improved, ### Fixed in English; ### Nouveautés, ### Améliorations, ### Corrections in French).",
		"The French text is a natural French rewrite, not a word-for-word translation.",
		"Answer with only a JSON object {\"en\": \"<markdown>\", \"fr\": \"<markdown>\"} where each value contains the headings and bullets of the section, without the version heading.",
		"",
		"Commits since the last release:",
		...subjects.map((subject) => "- " + subject),
		"",
		"English draft:",
		section(english, version) || "",
		"",
		"French draft:",
		section(french, version) || ""
	].join("\n");
}

export function parseRewrite(output) {
	const start = output.indexOf("{");
	const end = output.lastIndexOf("}");
	if (start < 0 || end < start) {
		throw new Error("No JSON object in Claude's answer");
	}
	const parsed = JSON.parse(output.slice(start, end + 1));
	if (typeof parsed.en !== "string" || typeof parsed.fr !== "string" || !parsed.en.includes("- ") || !parsed.fr.includes("- ")) {
		throw new Error("Claude's answer misses the en or fr notes");
	}
	return parsed;
}

function rewrite(root) {
	const version = readVersion(root);
	const english = changelog(root, "en");
	const french = changelog(root, "fr");
	if (section(english, version) === null) {
		throw new Error("CHANGELOG.md has no section for " + version + ": run prepare first");
	}
	const prompt = rewritePrompt(version, subjectsSince(root), english, french);
	const output = execFileSync("claude", ["-p", prompt, "--output-format", "text"], { cwd: root, encoding: "utf8", windowsHide: true, shell: process.platform === "win32", maxBuffer: 1 << 24 });
	const notes = parseRewrite(output);
	const date = /^## \S+ - (\S+)/m.exec(english.slice(english.search(headingPattern(version))))[1];
	writeFileSync(join(root, "CHANGELOG.md"), insertSection(english, version, date, notes.en));
	writeFileSync(join(root, "CHANGELOG.fr.md"), insertSection(french, version, date, notes.fr));
}

export function readReleases(text) {
	return text.split("\n").map((line) => line.trim()).filter(Boolean).map((line) => JSON.parse(line));
}

export function latest(releases, channel) {
	const candidates = releases.filter((release) => !release.draft && parseVersion(release.tag_name) && (channel === "beta" || !release.prerelease));
	candidates.sort((left, right) => compareVersions(right.tag_name, left.tag_name));
	return candidates[0] || null;
}

function asset(release, test) {
	return (release.assets || []).find((candidate) => test(candidate.name)) || null;
}

export function installers(release) {
	return {
		setup: asset(release, (name) => name.endsWith("_x64-setup.exe")),
		msi: asset(release, (name) => name.endsWith("_x64_en-US.msi")),
		dmg: asset(release, (name) => name.endsWith("_universal.dmg")),
		app: asset(release, (name) => name.endsWith("_universal.app.tar.gz")),
		appimage: asset(release, (name) => name.endsWith("_amd64.AppImage")),
		deb: asset(release, (name) => name.endsWith("_amd64.deb")),
		rpm: asset(release, (name) => name.endsWith(".x86_64.rpm"))
	};
}

async function signed(release, file, read) {
	const signature = file && asset(release, (name) => name === file.name + ".sig");
	return signature ? { signature: (await read(signature.browser_download_url)).trim(), url: file.browser_download_url } : null;
}

export async function feed(release, read) {
	const files = installers(release);
	const windows = await signed(release, files.setup, read);
	const mac = await signed(release, files.app, read);
	const appimage = await signed(release, files.appimage, read);
	const deb = await signed(release, files.deb, read);
	const rpm = await signed(release, files.rpm, read);
	if (!windows && !mac && !appimage && !deb && !rpm) {
		return null;
	}
	const platforms = {};
	for (const [names, platform] of [[["windows-x86_64", "windows-x86_64-nsis"], windows], [["darwin-aarch64", "darwin-x86_64", "darwin-aarch64-app", "darwin-x86_64-app"], mac], [["linux-x86_64", "linux-x86_64-appimage"], appimage], [["linux-x86_64-deb"], deb], [["linux-x86_64-rpm"], rpm]]) {
		for (const name of platform ? names : []) {
			platforms[name] = platform;
		}
	}
	return {
		version: release.tag_name.replace(/^v/, ""),
		notes: plainItems((release.body || "").replace(/\r\n/g, "\n").split("<details>")[0]).join("\n") || "Claude Halo " + release.tag_name,
		pub_date: release.published_at,
		platforms
	};
}

function fill(template, values) {
	return template.replace(/\{(\w+)\}/g, (match, key) => key in values ? values[key] : match);
}

function escapeHtml(text) {
	return String(text).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
}

const FEATURES = [["Sessions", "sessions"], ["Answer", "permission"], ["Bar", "bar"], ["Task", "task"], ["Voice", "voice"], ["Remote", "remote"], ["Plugins", "plugins"]];

export function structuredData(language, stable) {
	const strings = LOCALES[language];
	const data = {
		"@context": "https://schema.org",
		"@type": "SoftwareApplication",
		name: "Claude Halo",
		description: strings.description,
		url: PAGES + strings.path,
		inLanguage: strings.lang,
		applicationCategory: "DeveloperApplication",
		operatingSystem: "Windows 10, Windows 11, macOS 11, Linux",
		license: "https://opensource.org/licenses/MIT",
		image: PAGES + "assets/social.png",
		offers: { "@type": "Offer", price: "0", priceCurrency: "USD" }
	};
	if (stable) {
		data.softwareVersion = stable.tag_name.replace(/^v/, "");
		data.downloadUrl = PAGES + strings.path;
	}
	return JSON.stringify(data).replace(/</g, "\\u003c");
}

export function sitemap() {
	const pages = ["", "mac/", "linux/"];
	const entry = (path) => "\t<url>\n\t\t<loc>" + PAGES + path + "</loc>\n\t\t<xhtml:link rel=\"alternate\" hreflang=\"en\" href=\"" + PAGES + path.replace(/^fr\//, "") + "\"/>\n\t\t<xhtml:link rel=\"alternate\" hreflang=\"fr\" href=\"" + PAGES + "fr/" + path.replace(/^fr\//, "") + "\"/>\n\t</url>\n";
	return "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\" xmlns:xhtml=\"http://www.w3.org/1999/xhtml\">\n" + pages.concat(pages.map((path) => "fr/" + path)).map(entry).join("") + "</urlset>\n";
}

export function page(template, language, stable, beta) {
	const strings = LOCALES[language];
	const t = (key, values) => escapeHtml(fill(strings[key], values || {}));
	const files = stable ? installers(stable) : {};
	const version = stable ? stable.tag_name.replace(/^v/, "") : "";
	const images = (language === "en" ? "" : "../") + "assets/" + language + "/";
	const values = {
		lang: strings.lang,
		root: language === "en" ? "" : "../",
		canonical: PAGES + strings.path,
		alternateEn: PAGES,
		alternateFr: PAGES + "fr/",
		title: t("title"),
		description: t("description"),
		tagline: t("tagline"),
		lead: t("lead"),
		download: t("download"),
		downloadUrl: files.setup ? escapeHtml(files.setup.browser_download_url) : "https://github.com/" + REPOSITORY + "/releases",
		details: t("details"),
		meta: stable ? t("version", { version }) + (files.setup ? " · " + t("size", { size: (files.setup.size / 1048576).toLocaleString(language, { maximumFractionDigits: 1 }) }) : "") : t("none"),
		downloadMac: t("downloadMac"),
		downloadMacUrl: files.dmg ? escapeHtml(files.dmg.browser_download_url) : "https://github.com/" + REPOSITORY + "/releases",
		detailsMac: t("detailsMac"),
		metaMac: stable ? t("version", { version }) + (files.dmg ? " · " + t("size", { size: (files.dmg.size / 1048576).toLocaleString(language, { maximumFractionDigits: 1 }) }) : "") : t("none"),
		unsignedMac: t("unsignedMac"),
		macHelp: t("macHelp"),
		downloadLinux: t("downloadLinux"),
		downloadLinuxUrl: files.appimage ? escapeHtml(files.appimage.browser_download_url) : "https://github.com/" + REPOSITORY + "/releases",
		detailsLinux: t("detailsLinux"),
		metaLinux: stable ? t("version", { version }) + (files.appimage ? " · " + t("size", { size: (files.appimage.size / 1048576).toLocaleString(language, { maximumFractionDigits: 1 }) }) : "") : t("none"),
		linuxHelp: t("linuxHelp"),
		debLink: files.deb ? "<a href=\"" + escapeHtml(files.deb.browser_download_url) + "\">.deb</a>" : "",
		rpmLink: files.rpm ? "<a href=\"" + escapeHtml(files.rpm.browser_download_url) + "\">.rpm</a>" : "",
		msiLink: files.msi ? "<a href=\"" + escapeHtml(files.msi.browser_download_url) + "\">" + t("msi") + "</a>" : "",
		notesUrl: stable ? escapeHtml(stable.html_url) : "https://github.com/" + REPOSITORY + "/releases",
		notes: t("notes"),
		releasesUrl: "https://github.com/" + REPOSITORY + "/releases",
		releases: t("releases"),
		sourceUrl: "https://github.com/" + REPOSITORY,
		source: t("source"),
		beta: beta && (!stable || compareVersions(beta.tag_name, stable.tag_name) > 0) ? "<p class=\"beta\">" + t("beta", { version: beta.tag_name.replace(/^v/, "") }) + " <a href=\"" + escapeHtml(beta.html_url) + "\">" + t("betaLink") + "</a></p>" : "",
		unsignedTitle: t("unsignedTitle"),
		unsigned: t("unsigned"),
		requires: t("requires"),
		other: t("other"),
		otherPath: strings.otherPath,
		otherLang: language === "en" ? "fr" : "en",
		footer: t("footer"),
		locale: strings.locale,
		socialImage: PAGES + "assets/social.png",
		structuredData: structuredData(language, stable),
		hero: images + "hero.webp",
		heroAlt: t("heroAlt"),
		featuresTitle: t("featuresTitle"),
		features: FEATURES.map(([key, image]) => "<section class=\"feature\"><h3>" + t("feature" + key + "Title") + "</h3><p>" + t("feature" + key) + "</p><img src=\"" + images + image + ".png\" alt=\"" + t("feature" + key + "Alt") + "\" loading=\"lazy\"></section>").join("")
	};
	return fill(template, values);
}

export function helpPage(template, language, slug) {
	const strings = LOCALES[language];
	const values = { lang: strings.lang, root: language === "en" ? "../" : "../../", home: "../", otherHref: language === "en" ? "../fr/" + slug + "/" : "../../" + slug + "/", canonical: PAGES + strings.path + slug + "/", alternateEn: PAGES + slug + "/", alternateFr: PAGES + "fr/" + slug + "/", other: escapeHtml(strings.other), otherLang: language === "en" ? "fr" : "en", footer: escapeHtml(strings.footer) };
	for (const key of Object.keys(strings).filter((name) => name.startsWith(slug) || name === "back")) {
		values[key] = escapeHtml(strings[key]);
	}
	return fill(template, values);
}

export async function site(root, releases, output, read) {
	const stable = latest(releases, "stable");
	const beta = latest(releases, "beta");
	mkdirSync(join(output, "updates"), { recursive: true });
	mkdirSync(join(output, "fr"), { recursive: true });
	mkdirSync(join(output, "assets"), { recursive: true });
	for (const [channel, release] of [["stable", stable], ["beta", beta]]) {
		const entry = release && await feed(release, read);
		if (entry) {
			writeFileSync(join(output, "updates", channel + ".json"), JSON.stringify(entry, null, "\t"));
		}
	}
	const template = readFileSync(join(root, "site", "index.html"), "utf8");
	writeFileSync(join(output, "index.html"), page(template, "en", stable, beta));
	writeFileSync(join(output, "fr", "index.html"), page(template, "fr", stable, beta));
	for (const slug of ["mac", "linux"]) {
		const help = readFileSync(join(root, "site", slug + ".html"), "utf8");
		for (const [language, folder] of [["en", join(output, slug)], ["fr", join(output, "fr", slug)]]) {
			mkdirSync(folder, { recursive: true });
			writeFileSync(join(folder, "index.html"), helpPage(help, language, slug));
		}
	}
	for (const name of readdirSync(join(root, "site")).filter((name) => !name.endsWith(".html"))) {
		copyFileSync(join(root, "site", name), join(output, "assets", name));
	}
	copyFileSync(join(root, "ui", "fonts", "InterVariable.ttf"), join(output, "assets", "InterVariable.ttf"));
	copyFileSync(join(root, "app", "icons", "icon.png"), join(output, "assets", "icon.png"));
	const visuals = join(root, "docs", "images", "readme");
	copyFileSync(join(visuals, "social.png"), join(output, "assets", "social.png"));
	for (const language of Object.keys(LOCALES)) {
		mkdirSync(join(output, "assets", language), { recursive: true });
		for (const name of ["hero.webp"].concat(FEATURES.map(([, image]) => image + ".png"))) {
			copyFileSync(join(visuals, language, name), join(output, "assets", language, name));
		}
	}
	writeFileSync(join(output, "robots.txt"), "User-agent: *\nAllow: /\nSitemap: " + PAGES + "sitemap.xml\n");
	writeFileSync(join(output, "sitemap.xml"), sitemap());
	writeFileSync(join(output, ".nojekyll"), "");
	return { stable: stable && stable.tag_name, beta: beta && beta.tag_name };
}

export function winget(release, sha256) {
	const version = release.tag_name.replace(/^v/, "");
	const setup = installers(release).setup;
	const head = "PackageIdentifier: " + PACKAGE + "\nPackageVersion: " + version + "\n";
	const tail = "ManifestVersion: 1.6.0\n";
	const common = "Publisher: Claude Halo contributors\nPublisherUrl: https://github.com/Zeldown\nPublisherSupportUrl: https://github.com/" + REPOSITORY + "/issues\nPackageName: Claude Halo\nPackageUrl: " + PAGES + "\nLicense: MIT\nLicenseUrl: https://github.com/" + REPOSITORY + "/blob/main/LICENSE\nReleaseNotesUrl: " + release.html_url + "\n";
	return {
		[PACKAGE + ".yaml"]: head + "DefaultLocale: en-US\nManifestType: version\n" + tail,
		[PACKAGE + ".installer.yaml"]: head + "InstallerLocale: en-US\nInstallerType: nullsoft\nScope: user\nUpgradeBehavior: install\nReleaseDate: " + release.published_at.slice(0, 10) + "\nInstallers:\n- Architecture: x64\n  InstallerUrl: " + setup.browser_download_url + "\n  InstallerSha256: " + sha256.toUpperCase() + "\nManifestType: installer\n" + tail,
		[PACKAGE + ".locale.en-US.yaml"]: head + "PackageLocale: en-US\n" + common + "ShortDescription: " + LOCALES.en.tagline + "\nDescription: " + LOCALES.en.lead + "\nTags:\n- claude\n- claude-code\n- dynamic-island\n- launcher\n- ai\nManifestType: defaultLocale\n" + tail,
		[PACKAGE + ".locale.fr-FR.yaml"]: head + "PackageLocale: fr-FR\n" + common + "ShortDescription: " + LOCALES.fr.tagline + "\nDescription: " + LOCALES.fr.lead + "\nManifestType: locale\n" + tail
	};
}

async function readUrl(url) {
	const response = await fetch(url, { redirect: "follow" });
	if (!response.ok) {
		throw new Error(url + ": HTTP " + response.status);
	}
	return Buffer.from(await response.arrayBuffer());
}

async function main(args) {
	const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
	const command = args[0];
	if (command === "version") {
		console.log(readVersion(root));
	} else if (command === "prepare") {
		console.log(prepare(root, args[1], args[2] || new Date().toISOString().slice(0, 10)));
	} else if (command === "rewrite") {
		rewrite(root);
		console.log("[Claude Halo] patchnote rewritten for " + readVersion(root) + ": review CHANGELOG.md and CHANGELOG.fr.md");
	} else if (command === "notes") {
		const version = args[1] || readVersion(root);
		if (section(changelog(root, "en"), version) === null || section(changelog(root, "fr"), version) === null) {
			throw new Error("Both changelogs need a section for " + version);
		}
		process.stdout.write(releaseNotes(changelog(root, "en"), changelog(root, "fr"), version));
	} else if (command === "site") {
		const result = await site(root, readReleases(readFileSync(args[1], "utf8")), resolve(args[2]), async (url) => (await readUrl(url)).toString("utf8"));
		console.log("[Claude Halo] site built: stable " + (result.stable || "none") + ", beta " + (result.beta || "none"));
	} else if (command === "winget") {
		const release = readReleases(readFileSync(args[1], "utf8")).find((candidate) => candidate.tag_name === args[2]);
		const sha256 = createHash("sha256").update(await readUrl(installers(release).setup.browser_download_url)).digest("hex");
		const output = resolve(args[3]);
		mkdirSync(output, { recursive: true });
		for (const [name, text] of Object.entries(winget(release, sha256))) {
			writeFileSync(join(output, name), text);
		}
		console.log("[Claude Halo] winget manifests written to " + output);
	} else {
		throw new Error("Usage: node tools/release.mjs version | prepare <patch|minor|major|beta|x.y.z> [date] | rewrite | notes [version] | site <releases.jsonl> <dir> | winget <releases.jsonl> <tag> <dir>");
	}
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
	main(process.argv.slice(2)).catch((error) => {
		console.error("[Claude Halo] " + error.message);
		process.exit(1);
	});
}