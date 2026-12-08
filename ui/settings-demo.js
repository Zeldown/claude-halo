(function (root) {
	const SWATCHES = [
		{ id: "indigo", dark: "#7C86F2", light: "#4E59C9" },
		{ id: "blue", dark: "#4C9AFF", light: "#1F63C4" },
		{ id: "teal", dark: "#3CB8A6", light: "#0F7063" },
		{ id: "green", dark: "#4CB782", light: "#1F7A50" },
		{ id: "amber", dark: "#F2B84B", light: "#8A5A00" },
		{ id: "pink", dark: "#EC7FAE", light: "#B3346C" }
	];
	const choice = (options) => ({ type: "choice", options });
	const SPECS = [
		["language", "general", choice([]), null],
		["startup", "general", { type: "toggle" }, true],
		["answers", "general", { type: "toggle" }, true],
		["holdSeconds", "general", { type: "slider", min: 10, max: 600, step: 10, unit: "seconds" }, 90],
		["gameFollowOnly", "general", { type: "toggle" }, false],
		["gameSound", "general", { type: "toggle" }, false],
		["sounds", "general", { type: "toggle" }, false],
		["theme", "appearance", choice(["system", "dark", "light"]), "system"],
		["accent", "appearance", { type: "color", swatches: SWATCHES }, "#7C86F2"],
		["barBackground", "appearance", choice(["opaque", "translucent"]), "opaque"],
		["compactMode", "appearance", choice(["detailed", "auto", "hidden"]), "auto"],
		["launcherShortcut", "shortcuts", { type: "shortcut" }, "Alt+Space"],
		["pinShortcut", "shortcuts", { type: "shortcut" }, "Ctrl+Alt+Space"],
		["dictateShortcut", "shortcuts", { type: "shortcut" }, "Ctrl+Alt+D"],
		["readShortcut", "shortcuts", { type: "shortcut" }, "Ctrl+Alt+L"],
		["answerModifiers", "shortcuts", choice(["Ctrl+Alt", "Ctrl+Shift", "Alt+Shift"]), "Ctrl+Alt"],
		["voiceEngine", "voice", choice(["parakeet", "whisper"]), "parakeet"],
		["voiceCorrection", "voice", choice(["preview", "auto", "off"]), "preview"],
		["voiceVocabulary", "voice", { type: "list", max: 200 }, []],
		["terminal", "terminal", choice([]), ""],
		["claudePath", "terminal", { type: "text", max: 400 }, ""],
		["remoteAuto", "remote", { type: "toggle" }, false],
		["updateMode", "updates", choice(["auto", "manual"]), "auto"],
		["updateChannel", "updates", choice(["stable", "beta"]), "stable"],
		["pluginDeveloper", "plugins", { type: "toggle" }, false]
	].map(([key, section, kind, value]) => ({ key, section, kind, default: value }));
	const SCHEMA = { sections: ["general", "appearance", "shortcuts", "voice", "terminal", "remote", "updates", "plugins", "about"], specs: SPECS, reserved: ["Shift+Win+S", "Ctrl+Win+Q", "Shift+Win+3", "Shift+Win+4", "Shift+Win+5", "Ctrl+Win+F"], pluginSettings: [] };
	const VOICE = [
		{ id: "runtime", size: 31457280, installed: true, installing: false },
		{ id: "parakeet-v3", size: 503316480, installed: true, installing: false },
		{ id: "piper-fr", size: 66060288, installed: true, installing: false },
		{ id: "kokoro-en", size: 346030080, installed: true, installing: false },
		{ id: "whisper-turbo", size: 1006632960, installed: false, installing: false }
	];
	const PERMISSIONS = {
		fr: ["Lancer des commandes : gh", "Commandes dans la barre : rerun (confirmée par Entrée), status (ne change rien)", "Outils pour Claude : status (ne change rien)", "Jusqu'à 64 Mo de mémoire", "Peut afficher son activité"],
		en: ["Run commands: gh", "Commands in the bar: rerun (confirmed with Enter), status (changes nothing)", "Tools for Claude: status (changes nothing)", "Up to 64 MB of memory", "Can show its activity"]
	};
	const ADDED = { fr: ["Accès réseau à api.github.com", "Outils pour Claude : rerun (confirmée par Entrée), status (ne change rien)"], en: ["Network access to api.github.com", "Tools for Claude: rerun (confirmed with Enter), status (changes nothing)"] };
	const LOG = ["1765222345120 started", "1765222345410 polling 3 workflows", "1765222405411 build #1284 passed in 3 min 12 s", "1765222465870 rate limit: 4 812 calls left", "1765222525902 warning: workflow deploy.yml has no runs yet"];
	const language = () => (new URLSearchParams(location.search).get("lang") || "fr").startsWith("en") ? "en" : "fr";
	const plugins = () => [
		{ id: "dev.example.builds", name: "Builds", version: "1.0.0", enabled: true, crashed: false, description: language() === "en" ? "Your CI builds in the island, and a table of the latest runs in the bar." : "Tes builds de CI dans l'island, et un tableau des derniers passages dans la barre.", registry: "official", key: "9F2C41D07A5B33E8", permissions: PERMISSIONS[language()], pending: null },
		{ id: "dev.example.reviews", name: "Reviews", version: "0.3.1", enabled: false, crashed: false, description: "", registry: "plugins-acme-dev", key: "41AA07C3D9E21B60", permissions: PERMISSIONS[language()].slice(3), pending: null },
		{ id: "dev.example.metrics", name: "Metrics", version: "2.4.0", enabled: false, crashed: true, description: "", registry: null, key: null, permissions: PERMISSIONS[language()].slice(3), pending: null }
	];
	const REGISTRIES = [
		{ name: "official", url: "https://zeldown.github.io/claude-halo-plugins/index.json", key: "828BC265994AE280", enabled: true, official: true },
		{ name: "plugins-acme-dev", url: "https://plugins.acme.dev/halo/index.json", key: "41AA07C3D9E21B60", enabled: true, official: false }
	];
	const catalog = () => [
		{ registry: "official", id: "dev.example.notes", name: "Notes", description: language() === "en" ? "Search your notes from the bar and add one with a form." : "Cherche dans tes notes depuis la barre et ajoute-en une par un formulaire.", author: "Example", version: "1.2.0", size: 1887436, key: "5D1E90B2C47A6F13", permissions: [language() === "en" ? "Read files: ~/Notes/**/*.md" : "Lire des fichiers : ~/Notes/**/*.md"].concat(PERMISSIONS[language()].slice(3)) },
		{ registry: "official", id: "dev.example.deploy", name: "Deploy", description: language() === "en" ? "Deploy and roll back services, with a preview before each action." : "Déploie et restaure des services, avec un aperçu avant chaque action.", author: "Example", version: "0.9.4", size: 734003, key: "5D1E90B2C47A6F13", permissions: PERMISSIONS[language()] }
	];

	function defaults() {
		const values = {};
		for (const spec of SPECS) {
			values[spec.key] = JSON.parse(JSON.stringify(spec.default));
		}
		return values;
	}

	function info(patch) {
		const values = Object.assign(defaults(), patch || {});
		return Object.assign(values, {
			quietUntil: 0,
			remoteConfirmed: false,
			wsl: [],
			accentLight: (SWATCHES.find((swatch) => swatch.dark === values.accent) || { light: values.accent }).light,
			changed: SPECS.filter((spec) => JSON.stringify(values[spec.key]) !== JSON.stringify(spec.default)).map((spec) => spec.key),
			locale: { language: "fr", setting: values.language, languages: [{ code: "en", name: "English" }, { code: "fr", name: "Français" }] },
			launcherActive: values.launcherShortcut,
			terminals: [{ id: "wt", name: "Windows Terminal", shell: "powerShell" }, { id: "pwsh", name: "PowerShell 7", shell: "powerShell" }, { id: "gitbash", name: "Git Bash", shell: "bash" }],
			plugins: plugins(),
			pluginsSupported: true,
			pluginRegistries: REGISTRIES,
			pluginCatalog: catalog(),
			pluginsChecked: Date.now() - 3 * 3600000,
			version: "0.2.0",
			repository: "https://github.com/Zeldown/claude-halo"
		});
	}

	const UPDATE = { state: "upToDate", managed: true, version: "0.2.0", restored: null };
	const STATES = {
		"general": (state) => Object.assign(state, { section: "general" }),
		"general-follow": (state) => Object.assign(state, { section: "general", info: info({ answers: false, gameFollowOnly: true }) }),
		"appearance": (state) => Object.assign(state, { section: "appearance" }),
		"appearance-custom": (state) => Object.assign(state, { section: "appearance", info: info({ accent: "#E0663A", barBackground: "translucent", theme: "light", compactMode: "hidden" }) }),
		"appearance-detailed": (state) => Object.assign(state, { section: "appearance", info: info({ accent: "#3CB8A6", compactMode: "detailed", theme: "dark" }) }),
		"shortcuts": (state) => Object.assign(state, { section: "shortcuts" }),
		"shortcuts-recording": (state) => Object.assign(state, { section: "shortcuts", recording: "dictateShortcut" }),
		"shortcuts-conflict": (state) => Object.assign(state, { section: "shortcuts", errors: { readShortcut: { kind: "conflict", other: "dictateShortcut" } } }),
		"shortcuts-taken": (state) => Object.assign(state, { section: "shortcuts", info: Object.assign(info(), { launcherActive: "Alt+Shift+Space" }), errors: { pinShortcut: { kind: "taken" } } }),
		"voice": (state) => Object.assign(state, { section: "voice", info: info({ voiceVocabulary: ["Tauri", "serde", "WebView2", "sherpa-onnx", "Kubernetes", "PostgreSQL"] }) }),
		"voice-install": (state) => Object.assign(state, { section: "voice", voice: VOICE.map((component) => Object.assign({}, component, { installed: component.id === "runtime" })) }),
		"voice-downloading": (state) => Object.assign(state, { section: "voice", voice: VOICE.map((component) => Object.assign({}, component, { installed: component.id === "runtime", installing: component.id !== "runtime" && component.id !== "whisper-turbo" })), voiceProgress: { id: "parakeet-v3", state: "downloading", received: 201326592, total: 503316480 } }),
		"terminal": (state) => Object.assign(state, { section: "terminal" }),
		"terminal-custom": (state) => Object.assign(state, { section: "terminal", info: info({ terminal: "gitbash", claudePath: "C:\\Users\\dev\\AppData\\Roaming\\npm\\node_modules\\@anthropic-ai\\claude-code\\bin\\claude.exe" }), claude: { state: "outdated", version: "2.0.14 (Claude Code)", path: null } }),
		"remote": (state) => Object.assign(state, { section: "remote", info: info({ remoteAuto: true }) }),
		"remote-broken": (state) => Object.assign(state, { section: "remote", info: info({ remoteAuto: true }), remoteHealth: "prompt" }),
		"updates": (state) => Object.assign(state, { section: "updates" }),
		"updates-ready": (state) => Object.assign(state, { section: "updates", info: info({ updateChannel: "beta", updateMode: "manual" }), update: { state: "available", managed: true, version: "0.3.0-beta.2", restored: null } }),
		"updates-restored": (state) => Object.assign(state, { section: "updates", update: { state: "upToDate", managed: true, version: "0.2.0", restored: { from: "0.2.1", to: "0.2.0" } } }),
		"plugins": (state) => Object.assign(state, { section: "plugins" }),
		"plugins-empty": (state) => Object.assign(state, { section: "plugins", info: Object.assign(info(), { plugins: [], pluginCatalog: [], pluginRegistries: REGISTRIES.slice(0, 1), pluginsChecked: 0 }) }),
		"plugins-open": (state) => Object.assign(state, { section: "plugins", pluginOpen: "dev.example.builds" }),
		"plugins-update": (state) => Object.assign(state, { section: "plugins", pluginOpen: "dev.example.builds", info: Object.assign(info(), { plugins: plugins().map((plugin, index) => index ? plugin : Object.assign(plugin, { pending: { version: "1.1.0", added: ADDED[language()] } })) }) }),
		"plugins-log": (state) => Object.assign(state, { section: "plugins", pluginOpen: "dev.example.builds", pluginLog: { id: "dev.example.builds", lines: LOG }, pluginArmed: "dev.example.builds" }),
		"plugins-install": (state) => Object.assign(state, { section: "plugins", pluginInstall: "official/dev.example.deploy" }),
		"plugins-developer": (state) => Object.assign(state, { section: "plugins", info: info({ pluginDeveloper: true }), pluginFolder: "C:\\Users\\dev\\code\\halo-plugins\\my-very-long-plugin-folder-name-for-testing\\plugin", pluginOpen: "dev.example.metrics" }),
		"plugins-error": (state) => Object.assign(state, { section: "plugins", registryUrl: "https://plugins.example.org/index.json", registryKey: "RWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3", pluginError: { row: "pluginRegistries", text: language() === "en" ? "This index is not signed by that key: nothing was added." : "Cet index n'est pas signé par cette clé : rien n'a été ajouté." } }),
		"plugins-long": (state) => Object.assign(state, { section: "plugins", pluginOpen: "dev.example.extremely-long-identifier", info: Object.assign(info(), { plugins: [{ id: "dev.example.extremely-long-identifier", name: "Extraordinarily Long Plugin Name For Continuous Integration Dashboards", version: "12.40.3-beta.17", enabled: true, crashed: false, description: "Supercalifragilisticexpialidocious-without-any-space-to-wrap-the-description-text-across-lines-0123456789", registry: "plugins-very-long-registry-host-name-example-org", key: "ABCDEF0123456789", permissions: PERMISSIONS[language()].concat([(language() === "en" ? "Read files: " : "Lire des fichiers : ") + "~/projects/**/*.json, ~/projects/**/*.yaml, ~/projects/**/*.toml, ~/work/**/*.md"]), pending: { version: "13.0.0", added: [language() === "en" ? "Full Internet access" : "Accès complet à Internet"] } }].concat(plugins()), pluginRegistries: REGISTRIES.concat([{ name: "plugins-very-long-registry-host-name-example-org", url: "https://plugins-very-long-registry-host-name-example.org/a/very/deep/path/to/the/halo/index.json", key: "0123456789ABCDEF", enabled: false, official: false }]) }) }),
		"plugins-unsupported": (state) => Object.assign(state, { section: "plugins", info: Object.assign(info(), { pluginsSupported: false, plugins: [] }) }),
		"narrow": (state) => Object.assign(state, { section: "appearance", narrow: true, info: info({ compactMode: "hidden" }) }),
		"narrow-shortcuts": (state) => Object.assign(state, { section: "shortcuts", narrow: true, errors: { readShortcut: { kind: "reserved" } } }),
		"about": (state) => Object.assign(state, { section: "about" }),
		"search": (state) => Object.assign(state, { section: "general", query: "raccourci" }),
		"search-empty": (state) => Object.assign(state, { section: "general", query: "xyzzy" }),
		"modified": (state) => Object.assign(state, { section: "general", info: info({ sounds: true, holdSeconds: 180, language: "fr", startup: false }) }),
		"reset-armed": (state) => Object.assign(state, { section: "general", info: info({ sounds: true }), armed: true })
	};

	function apply(name, state) {
		state.info = info();
		(STATES[name] || STATES.general)(state);
	}

	const wait = (milliseconds) => new Promise((done) => setTimeout(done, milliseconds));

	function normalize(values) {
		return info(Object.fromEntries(SPECS.map((spec) => [spec.key, values[spec.key]])));
	}

	async function invoke(command, args, state) {
		root.__invokes = (root.__invokes || []).concat(command + " " + JSON.stringify(args));
		await wait(20);
		if (command === "settings_schema") {
			return JSON.parse(JSON.stringify(SCHEMA));
		}
		if (command === "settings_info") {
			return JSON.parse(JSON.stringify(state.info));
		}
		const kept = () => ({ plugins: state.info.plugins, pluginsSupported: state.info.pluginsSupported, pluginRegistries: state.info.pluginRegistries, pluginCatalog: state.info.pluginCatalog, pluginsChecked: state.info.pluginsChecked });
		const copy = () => JSON.parse(JSON.stringify(state.info));
		if (command === "set_setting") {
			if (args.key.startsWith("plugin:")) {
				state.info.plugins = state.info.plugins.map((plugin) => plugin.id === args.key.slice(7) ? Object.assign({}, plugin, { enabled: Boolean(args.value), crashed: false }) : plugin);
				return copy();
			}
			const values = Object.assign({}, state.info, { [args.key]: args.value });
			state.info = Object.assign(normalize(values), kept());
			return copy();
		}
		if (command === "reset_setting") {
			const values = args.key ? Object.assign({}, state.info, { [args.key]: SPECS.find((spec) => spec.key === args.key).default }) : defaults();
			state.info = Object.assign(normalize(values), kept());
			return copy();
		}
		if (command === "plugin_log") {
			return LOG;
		}
		if (command === "plugin_uninstall") {
			state.info.plugins = state.info.plugins.filter((plugin) => plugin.id !== args.id);
			return copy();
		}
		if (command === "plugin_update") {
			state.info.plugins = state.info.plugins.map((plugin) => plugin.id === args.id ? Object.assign({}, plugin, { version: plugin.pending.version, pending: null }) : plugin);
			return copy();
		}
		if (command === "plugin_install") {
			await wait(400);
			const entry = state.info.pluginCatalog.find((item) => item.registry === args.registry && item.id === args.id);
			state.info.pluginCatalog = state.info.pluginCatalog.filter((item) => item !== entry);
			state.info.plugins = state.info.plugins.concat([{ id: entry.id, name: entry.name, version: entry.version, enabled: true, crashed: false, description: entry.description, registry: entry.registry, key: entry.key, permissions: entry.permissions, pending: null }]);
			return copy();
		}
		if (command === "plugin_check") {
			await wait(600);
			state.info.pluginsChecked = Date.now();
			return copy();
		}
		if (command === "registry_enable") {
			state.info.pluginRegistries = state.info.pluginRegistries.map((source) => source.name === args.name ? Object.assign({}, source, { enabled: args.enabled }) : source);
			return copy();
		}
		if (command === "registry_remove") {
			state.info.pluginRegistries = state.info.pluginRegistries.filter((source) => source.name !== args.name);
			return copy();
		}
		if (command === "registry_add") {
			await wait(300);
			if (!/^RW[A-Za-z0-9+/]{54}$/.test(args.key)) {
				throw "signature";
			}
			state.info.pluginRegistries = state.info.pluginRegistries.concat([{ name: args.url.replace(/^https:\/\//, "").split("/")[0].replace(/[^a-z0-9]/gi, "-").toLowerCase(), url: args.url, key: "7E31C0A95B2D4F86", enabled: true, official: false }]);
			return copy();
		}
		if (command === "plugin_developer_load") {
			await wait(300);
			state.info.plugins = state.info.plugins.concat([{ id: "dev.local.my-plugin", name: "My plugin", version: "0.1.0", enabled: true, crashed: false, description: "", registry: null, key: null, permissions: PERMISSIONS[language()].slice(3), pending: null }]);
			return copy();
		}
		if (command === "voice_status") {
			return state.voice || VOICE;
		}
		if (command === "update_status") {
			return state.update || UPDATE;
		}
		if (command === "claude_status") {
			return state.claude || { state: "ready", version: "2.1.240 (Claude Code)", path: "C:\\Users\\dev\\.local\\bin\\claude.exe" };
		}
		if (command === "remote_health") {
			return state.remoteHealth || "ok";
		}
		return null;
	}

	root.HaloSettingsDemo = { STATES, SCHEMA, apply, invoke };
})(typeof globalThis !== "undefined" ? globalThis : this);