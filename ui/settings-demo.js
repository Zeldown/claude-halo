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
		["updateChannel", "updates", choice(["stable", "beta"]), "stable"]
	].map(([key, section, kind, value]) => ({ key, section, kind, default: value }));
	const SCHEMA = { sections: ["general", "appearance", "shortcuts", "voice", "terminal", "remote", "updates", "plugins", "about"], specs: SPECS, reserved: ["Shift+Win+S", "Ctrl+Win+Q", "Shift+Win+3", "Shift+Win+4", "Shift+Win+5", "Ctrl+Win+F"], pluginSettings: [] };
	const VOICE = [
		{ id: "runtime", size: 31457280, installed: true, installing: false },
		{ id: "parakeet-v3", size: 503316480, installed: true, installing: false },
		{ id: "piper-fr", size: 66060288, installed: true, installing: false },
		{ id: "kokoro-en", size: 346030080, installed: true, installing: false },
		{ id: "whisper-turbo", size: 1006632960, installed: false, installing: false }
	];
	const PLUGINS = [{ id: "dev.example.builds", name: "Builds", version: "1.0.0", enabled: true, crashed: false }, { id: "dev.example.reviews", name: "Reviews", version: "0.3.1", enabled: false, crashed: false }, { id: "dev.example.metrics", name: "Metrics", version: "2.4.0", enabled: false, crashed: true }];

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
			plugins: PLUGINS,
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
		"plugins-empty": (state) => Object.assign(state, { section: "plugins", info: Object.assign(info(), { plugins: [] }) }),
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
		if (command === "set_setting") {
			if (args.key.startsWith("plugin:")) {
				state.info.plugins = state.info.plugins.map((plugin) => plugin.id === args.key.slice(7) ? Object.assign({}, plugin, { enabled: Boolean(args.value) }) : plugin);
				return JSON.parse(JSON.stringify(state.info));
			}
			const values = Object.assign({}, state.info, { [args.key]: args.value });
			state.info = Object.assign(normalize(values), { plugins: state.info.plugins });
			return JSON.parse(JSON.stringify(state.info));
		}
		if (command === "reset_setting") {
			const values = args.key ? Object.assign({}, state.info, { [args.key]: SPECS.find((spec) => spec.key === args.key).default }) : defaults();
			state.info = Object.assign(normalize(values), { plugins: state.info.plugins });
			return JSON.parse(JSON.stringify(state.info));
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