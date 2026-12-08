(function () {
	const { Translator, loadTranslator } = window.HaloI18n;
	const tauri = window.__TAURI__ || null;
	const params = new URLSearchParams(location.search);
	const demo = !tauri && window.HaloSettingsDemo && params.get("state") ? window.HaloSettingsDemo : null;
	const root = document.getElementById("prefs");
	const BASE_VOICE = ["runtime", "parakeet-v3", "piper-fr", "kokoro-en"];
	const MODIFIERS = ["Ctrl", "Alt", "Shift", "Win"];

	const SECTIONS = {
		general: { label: "prefs.section.general", lead: "prefs.lead.general", icon: "sliders" },
		appearance: { label: "prefs.section.appearance", lead: "prefs.lead.appearance", icon: "contrast" },
		shortcuts: { label: "prefs.section.shortcuts", lead: "prefs.lead.shortcuts", icon: "keyboard" },
		voice: { label: "prefs.section.voice", lead: "prefs.lead.voice", icon: "mic" },
		terminal: { label: "prefs.section.terminal", lead: "prefs.lead.terminal", icon: "terminal" },
		remote: { label: "prefs.section.remote", lead: "prefs.lead.remote", icon: "phone" },
		updates: { label: "prefs.section.updates", lead: "prefs.lead.updates", icon: "refresh" },
		plugins: { label: "prefs.section.plugins", lead: "prefs.lead.plugins", icon: "blocks" },
		about: { label: "prefs.section.about", lead: "prefs.lead.about", icon: "info" }
	};

	const TEXTS = {
		language: { label: "preferences.language", hint: () => "preferences.languageHint" },
		startup: { label: "preferences.startup", hint: () => "preferences.startupHint" },
		answers: { label: "preferences.answers", hint: (values) => values.answers ? "preferences.answersOn" : "preferences.answersOff" },
		holdSeconds: { label: "preferences.hold", hint: (values) => values.answers ? "preferences.holdHint" : "preferences.holdDisabled" },
		gameFollowOnly: { label: "prefs.field.gameFollowOnly", hint: (values) => values.gameFollowOnly ? "preferences.gameOff" : "preferences.gameOn" },
		gameSound: { label: "preferences.gameSound", hint: () => "preferences.gameSoundHint" },
		sounds: { label: "preferences.sounds", hint: () => "preferences.soundsHint" },
		theme: { label: "prefs.field.theme", hint: () => "prefs.hint.theme", options: { system: "prefs.option.system", dark: "prefs.option.dark", light: "prefs.option.light" } },
		accent: { label: "prefs.field.accent", hint: () => "prefs.hint.accent" },
		barBackground: { label: "prefs.field.barBackground", hint: () => "prefs.hint.barBackground", options: { opaque: "prefs.option.opaque", translucent: "prefs.option.translucent" } },
		compactMode: { label: "preferences.compact", hint: (values) => ({ detailed: "preferences.compactHint.detailed", auto: "preferences.compactHint.auto", hidden: "preferences.compactHint.hidden" })[values.compactMode], options: { detailed: "preferences.compactDetailed", auto: "preferences.compactAuto", hidden: "preferences.compactHidden" } },
		launcherShortcut: { label: "prefs.field.launcherShortcut", hint: () => "prefs.hint.launcherShortcut" },
		pinShortcut: { label: "prefs.field.pinShortcut", hint: () => "prefs.hint.pinShortcut" },
		dictateShortcut: { label: "prefs.field.dictateShortcut", hint: () => "prefs.hint.dictateShortcut" },
		readShortcut: { label: "prefs.field.readShortcut", hint: () => "prefs.hint.readShortcut" },
		answerModifiers: { label: "preferences.answerKeys", hint: () => "preferences.answerKeysHint" },
		voiceEngine: { label: "preferences.voiceEngine", hint: () => "preferences.voiceEngineHint", options: { parakeet: "preferences.voiceParakeet", whisper: "preferences.voiceWhisper" } },
		voiceCorrection: { label: "preferences.voiceCorrection", hint: () => "preferences.voiceCorrectionHint", options: { preview: "preferences.voicePreview", auto: "preferences.voiceAuto", off: "preferences.voiceOff" } },
		voiceVocabulary: { label: "preferences.voiceVocabulary", hint: () => "preferences.voiceVocabularyHint", placeholder: "prefs.vocabularyAdd" },
		terminal: { label: "preferences.terminal", hint: () => "preferences.terminalHint" },
		claudePath: { label: "prefs.field.claudePath", hint: () => "prefs.hint.claudePath", placeholder: "prefs.claudePathAuto" },
		remoteAuto: { label: "preferences.remote", hint: (values) => values.remoteAuto ? "preferences.remoteOn" : "preferences.remoteOff" },
		updateMode: { label: "preferences.updates", hint: () => "prefs.hint.updateMode", options: { auto: "preferences.updatesAuto", manual: "preferences.updatesManual" } },
		updateChannel: { label: "preferences.channel", hint: () => "preferences.channelHint", options: { stable: "preferences.channelStable", beta: "preferences.channelBeta" } },
		pluginDeveloper: { label: "prefs.field.pluginDeveloper", hint: (values) => values.pluginDeveloper ? "prefs.hint.pluginDeveloperOn" : "prefs.hint.pluginDeveloper" }
	};
	const UPDATE_STATES = { idle: "preferences.updateState.idle", checking: "preferences.updateState.checking", upToDate: "preferences.updateState.upToDate", downloading: "preferences.updateState.downloading", ready: "preferences.updateState.ready", available: "preferences.updateState.available", error: "preferences.updateState.error" };
	const CLAUDE_STATES = { ready: "claudeCode.ready", missing: "claudeCode.missing", signedOut: "claudeCode.signedOut", outdated: "claudeCode.outdated" };
	const CLAUDE_ACTIONS = { missing: "claudeCode.installAction", signedOut: "claudeCode.signInAction", outdated: "claudeCode.updateAction" };
	const SWATCH_NAMES = { indigo: "prefs.swatch.indigo", blue: "prefs.swatch.blue", teal: "prefs.swatch.teal", green: "prefs.swatch.green", amber: "prefs.swatch.amber", pink: "prefs.swatch.pink" };

	let tr = new Translator("en", {});
	const state = { schema: null, info: null, section: "general", query: "", recording: null, held: [], errors: {}, armed: false, uninstallArmed: false, voice: null, voiceProgress: null, voiceBatch: [], voiceError: false, update: null, claude: null, remoteHealth: "ok", preview: null, pluginOpen: null, pluginLog: null, pluginArmed: null, pluginInstall: null, pluginBusy: null, pluginError: null, registryUrl: "", registryKey: "", pluginFolder: "" };
	let armTimer = 0;
	let toastTimer = 0;

	const t = (key, values) => tr.t(key, values);
	const escape = (text) => String(text === null || text === undefined ? "" : text).replace(/[&<>"']/g, (character) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", "\"": "&quot;", "'": "&#39;" })[character]);
	const fold = (text) => String(text || "").normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase();

	const svg = (body) => "<svg class=\"icon\" viewBox=\"0 0 16 16\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.5\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\">" + body + "</svg>";
	const ICONS = {
		sliders: () => svg("<path d=\"M2.5 4.5 H13.5 M2.5 11.5 H13.5\"/><circle cx=\"6\" cy=\"4.5\" r=\"1.75\" fill=\"var(--side)\"/><circle cx=\"10\" cy=\"11.5\" r=\"1.75\" fill=\"var(--side)\"/>"),
		contrast: () => svg("<circle cx=\"8\" cy=\"8\" r=\"5.75\"/><path d=\"M8 2.25 A5.75 5.75 0 0 1 8 13.75 Z\" fill=\"currentColor\"/>"),
		keyboard: () => svg("<rect x=\"1.75\" y=\"3.75\" width=\"12.5\" height=\"8.5\" rx=\"1.75\"/><path d=\"M4.5 6.5 H4.51 M7 6.5 H7.01 M9.5 6.5 H9.51 M12 6.5 H12.01 M5.5 9.5 H10.5\"/>"),
		mic: () => svg("<rect x=\"5.75\" y=\"1.75\" width=\"4.5\" height=\"8\" rx=\"2.25\"/><path d=\"M3.5 7.5 C3.5 10 5.5 12 8 12 C10.5 12 12.5 10 12.5 7.5 M8 12 V14.25\"/>"),
		terminal: () => svg("<rect x=\"1.75\" y=\"2.75\" width=\"12.5\" height=\"10.5\" rx=\"2\"/><path d=\"M4.75 6.5 L6.75 8 L4.75 9.5 M8.25 10 H11\"/>"),
		phone: () => svg("<rect x=\"4.25\" y=\"1.75\" width=\"7.5\" height=\"12.5\" rx=\"1.75\"/><path d=\"M7 11.75 H9\"/>"),
		refresh: () => svg("<path d=\"M13.25 8 A5.25 5.25 0 1 1 11.7 4.3 M13.25 2.5 V5 H10.75\"/>"),
		blocks: () => svg("<rect x=\"2\" y=\"2\" width=\"5\" height=\"5\" rx=\"1.25\"/><rect x=\"9\" y=\"2\" width=\"5\" height=\"5\" rx=\"1.25\"/><rect x=\"2\" y=\"9\" width=\"5\" height=\"5\" rx=\"1.25\"/><rect x=\"9\" y=\"9\" width=\"5\" height=\"5\" rx=\"1.25\"/>"),
		info: () => svg("<circle cx=\"8\" cy=\"8\" r=\"6.25\"/><path d=\"M8 7.25 V11\"/><circle cx=\"8\" cy=\"5\" r=\"0.5\" fill=\"currentColor\"/>"),
		search: () => svg("<circle cx=\"7\" cy=\"7\" r=\"4.25\"/><path d=\"M10.25 10.25 L13.5 13.5\"/>"),
		close: () => svg("<path d=\"M4.5 4.5 L11.5 11.5 M11.5 4.5 L4.5 11.5\"/>"),
		reset: () => svg("<path d=\"M3 8 A5 5 0 1 0 4.5 4.4 M3 2.5 V5 H5.5\"/>"),
		chevron: () => svg("<path d=\"M4.5 6.25 L8 9.75 L11.5 6.25\"/>"),
		external: () => svg("<path d=\"M9.5 2.75 H13.25 V6.5 M13 3 L7.5 8.5 M11.5 9.5 V12.25 C11.5 12.8 11.05 13.25 10.5 13.25 H3.75 C3.2 13.25 2.75 12.8 2.75 12.25 V5.5 C2.75 4.95 3.2 4.5 3.75 4.5 H6.5\"/>"),
		spinner: () => "<svg class=\"icon spin\" viewBox=\"0 0 16 16\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.6\" stroke-linecap=\"round\" aria-hidden=\"true\"><path d=\"M8 4.8 L8 1.8\" stroke-opacity=\"1\"/><path d=\"M5.74 5.74 L3.62 3.62\" stroke-opacity=\"0.89\"/><path d=\"M4.8 8 L1.8 8\" stroke-opacity=\"0.78\"/><path d=\"M5.74 10.26 L3.62 12.38\" stroke-opacity=\"0.67\"/><path d=\"M8 11.2 L8 14.2\" stroke-opacity=\"0.56\"/><path d=\"M10.26 10.26 L12.38 12.38\" stroke-opacity=\"0.45\"/><path d=\"M11.2 8 L14.2 8\" stroke-opacity=\"0.34\"/><path d=\"M10.26 5.74 L12.38 3.62\" stroke-opacity=\"0.23\"/></svg>",
		pencil: () => svg("<path d=\"M10.5 2.75 L13.25 5.5 L6 12.75 L2.75 13.25 L3.25 10 Z\"/>"),
		chat: () => svg("<path d=\"M3 3.5 H13 V10.5 H8.6 L5.6 13 V10.5 H3 Z\"/>"),
		folder: () => svg("<path d=\"M2 4.5 C2 3.95 2.45 3.5 3 3.5 H6.2 L7.7 5 H13 C13.55 5 14 5.45 14 6 V12 C14 12.55 13.55 13 13 13 H3 C2.45 13 2 12.55 2 12 Z\"/>")
	};

	async function invoke(command, args) {
		if (demo) {
			return demo.invoke(command, args || {}, state);
		}
		return tauri ? tauri.core.invoke(command, args) : null;
	}

	function spec(key) {
		return state.schema ? state.schema.specs.find((entry) => entry.key === key) : null;
	}

	function values() {
		const current = Object.assign({}, state.info || {});
		if (state.preview) {
			current[state.preview.key] = state.preview.value;
		}
		return current;
	}

	function keyName(part) {
		const names = { Ctrl: "keys.ctrl", Alt: "keys.alt", Shift: "keys.shift", Win: "keys.win", Space: "keys.space" };
		return names[part] ? t(names[part]) : part;
	}

	function keys(combo) {
		const parts = String(combo || "").split("+").filter(Boolean);
		return "<span class=\"keys\" aria-hidden=\"true\">" + parts.map((part) => "<span class=\"kbd\">" + escape(keyName(part)) + "</span>").join("") + "</span>";
	}

	function comboText(combo) {
		return String(combo || "").split("+").filter(Boolean).map(keyName).join(" + ");
	}

	function normalizeCombo(text) {
		const held = [false, false, false, false];
		let key = null;
		for (const part of String(text || "").split("+").map((entry) => entry.trim())) {
			const lower = part.toLowerCase();
			if (lower === "ctrl" || lower === "control") {
				held[0] = true;
			} else if (lower === "alt" || lower === "option") {
				held[1] = true;
			} else if (lower === "shift") {
				held[2] = true;
			} else if (["win", "cmd", "super", "meta"].includes(lower)) {
				held[3] = true;
			} else if (lower === "space") {
				key = "Space";
			} else if (/^[a-z0-9]$/.test(lower)) {
				key = lower.toUpperCase();
			} else if (/^f([1-9]|1[0-9]|2[0-4])$/.test(lower)) {
				key = lower.toUpperCase();
			} else {
				return null;
			}
		}
		const modifiers = MODIFIERS.filter((name, index) => held[index]);
		if (!key || !modifiers.length || (modifiers.length === 1 && modifiers[0] === "Shift")) {
			return null;
		}
		return modifiers.concat(key).join("+");
	}

	function reserved(combo) {
		const parts = combo.split("+");
		const key = parts[parts.length - 1];
		const function13 = /^F(1[3-9]|2[0-4])$/.test(key);
		return (parts.length - 1 < 2 && combo !== "Alt+Space" && !function13) || (state.schema.reserved || []).includes(combo);
	}

	function conflict(key, combo) {
		const other = state.schema.specs.find((entry) => entry.kind.type === "shortcut" && entry.key !== key && normalizeCombo(state.info[entry.key]) === combo);
		if (other) {
			return other.key;
		}
		const parts = combo.split("+");
		const last = parts.pop();
		return /^[1-9]$/.test(last) && parts.join("+") === normalizeCombo(state.info.answerModifiers + "+1").split("+").slice(0, -1).join("+") ? "answerModifiers" : null;
	}

	function labelOf(key) {
		return TEXTS[key] ? t(TEXTS[key].label) : key;
	}

	function errorText(error) {
		if (!error) {
			return null;
		}
		if (error.kind === "conflict") {
			return t("prefs.error.conflict", { other: labelOf(error.other) });
		}
		const messages = { reserved: "prefs.error.reserved", taken: "preferences.shortcutTaken", modifier: "prefs.error.modifier", invalid: "prefs.error.invalid", save: "prefs.error.save" };
		return t(messages[error.kind] || "prefs.error.invalid");
	}

	function parseError(error) {
		const text = String(error || "invalid");
		if (text.startsWith("conflict:")) {
			return { kind: "conflict", other: text.slice(9) };
		}
		if (text.startsWith("taken")) {
			return { kind: "taken" };
		}
		return { kind: ["reserved", "save"].includes(text) ? text : "invalid" };
	}

	function highlight(text) {
		const query = state.query.trim();
		const plain = escape(text);
		if (!query) {
			return plain;
		}
		const index = String(text).toLowerCase().indexOf(query.toLowerCase());
		if (index < 0) {
			return plain;
		}
		return escape(String(text).slice(0, index)) + "<mark>" + escape(String(text).slice(index, index + query.length)) + "</mark>" + escape(String(text).slice(index + query.length));
	}

	function row(id, label, control, hint, options) {
		const settings = options || {};
		const hintHtml = hint ? "<div class=\"hint" + (settings.tone ? " " + settings.tone : "") + "\" id=\"h-" + escape(id) + "\"" + (settings.tone === "error" ? " role=\"alert\"" : "") + ">" + escape(hint) + "</div>" : "";
		const reset = settings.reset ? "<button class=\"icon-btn\" id=\"r-" + escape(id) + "\" data-reset=\"" + escape(id) + "\" title=\"" + escape(t("prefs.reset", { label })) + "\" aria-label=\"" + escape(t("prefs.reset", { label })) + "\">" + ICONS.reset() + "</button>" : "";
		return "<div class=\"prop" + (settings.disabled ? " disabled" : "") + "\" role=\"group\" aria-labelledby=\"l-" + escape(id) + "\" data-row=\"" + escape(id) + "\"><div class=\"prop-label\" id=\"l-" + escape(id) + "\">" + highlight(label) + "</div><div class=\"prop-value\"><div class=\"ctl\">" + control + "</div>" + hintHtml + "</div><div class=\"reset-col\">" + reset + "</div></div>";
	}

	function described(key) {
		return " aria-labelledby=\"l-" + escape(key) + "\" aria-describedby=\"h-" + escape(key) + "\"";
	}

	function toggleControl(key, on, disabled) {
		return "<button class=\"switch\" role=\"switch\" id=\"c-" + escape(key) + "\" aria-checked=\"" + Boolean(on) + "\"" + described(key) + " data-set=\"" + escape(key) + "\" data-value=\"" + !on + "\"" + (disabled ? " disabled" : "") + "><i></i></button>";
	}

	function segmented(key, options, current) {
		return "<span class=\"seg\" role=\"radiogroup\"" + described(key) + ">" + options.map(([value, text], index) => {
			const selected = JSON.stringify(value) === JSON.stringify(current);
			return "<button role=\"radio\" id=\"c-" + escape(key) + "-" + index + "\" aria-checked=\"" + selected + "\" tabindex=\"" + (selected ? "0" : "-1") + "\" data-set=\"" + escape(key) + "\" data-value=\"" + escape(JSON.stringify(value)) + "\">" + escape(text) + "</button>";
		}).join("") + "</span>";
	}

	function selectControl(key, options, current) {
		return "<span class=\"select\"><select id=\"c-" + escape(key) + "\" data-select=\"" + escape(key) + "\"" + described(key) + ">" + options.map(([value, text]) => "<option value=\"" + escape(JSON.stringify(value)) + "\"" + (JSON.stringify(value) === JSON.stringify(current) ? " selected" : "") + ">" + escape(text) + "</option>").join("") + "</select>" + ICONS.chevron() + "</span>";
	}

	function duration(seconds) {
		const minutes = Math.floor(seconds / 60);
		const rest = seconds % 60;
		if (!minutes) {
			return t("prefs.duration.seconds", { seconds: rest });
		}
		return rest ? t("prefs.duration.both", { minutes, seconds: rest }) : t("prefs.duration.minutes", { minutes });
	}

	function sliderControl(key, kind, current, disabled) {
		const fill = ((current - kind.min) / (kind.max - kind.min) * 100).toFixed(1) + "%";
		return "<span class=\"slider\"><input type=\"range\" id=\"c-" + escape(key) + "\" min=\"" + kind.min + "\" max=\"" + kind.max + "\" step=\"" + kind.step + "\" value=\"" + current + "\" style=\"--fill: " + fill + ";\" data-slider=\"" + escape(key) + "\" aria-valuetext=\"" + escape(duration(current)) + "\"" + described(key) + (disabled ? " disabled" : "") + "><output id=\"o-" + escape(key) + "\" aria-hidden=\"true\">" + escape(duration(current)) + "</output></span>";
	}

	function recorderControl(key, current) {
		const recording = state.recording === key;
		const content = recording ? (state.held.length ? keys(state.held.join("+")) : "<span>" + escape(t("preferences.shortcutPress")) + "</span>") : keys(current);
		const label = labelOf(key) + " : " + (recording ? t("preferences.shortcutPress") : comboText(current));
		return "<button class=\"recorder" + (recording ? " recording" : "") + "\" id=\"c-" + escape(key) + "\" data-record=\"" + escape(key) + "\" aria-label=\"" + escape(label) + "\" aria-describedby=\"h-" + escape(key) + "\" aria-pressed=\"" + recording + "\">" + content + "</button>";
	}

	function colorControl(key, kind, current) {
		const swatches = "<span class=\"swatches\" role=\"radiogroup\"" + described(key) + ">" + kind.swatches.map((swatch, index) => {
			const selected = swatch.dark === current;
			return "<button class=\"swatch\" role=\"radio\" id=\"c-" + escape(key) + "-" + index + "\" style=\"--swatch: " + swatch.dark + ";\" aria-checked=\"" + selected + "\" tabindex=\"" + (selected || (index === 0 && !kind.swatches.some((entry) => entry.dark === current)) ? "0" : "-1") + "\" aria-label=\"" + escape(t(SWATCH_NAMES[swatch.id])) + "\" title=\"" + escape(t(SWATCH_NAMES[swatch.id])) + "\" data-set=\"" + escape(key) + "\" data-value=\"" + escape(JSON.stringify(swatch.dark)) + "\"></button>";
		}).join("") + "</span>";
		return swatches + "<label class=\"hex\"><i style=\"--swatch: " + escape(current) + ";\"></i><input id=\"c-" + escape(key) + "-hex\" data-hex=\"" + escape(key) + "\" value=\"" + escape(current) + "\" maxlength=\"7\" spellcheck=\"false\" aria-label=\"" + escape(t("prefs.hexLabel")) + "\"></label>";
	}

	function listControl(key, items) {
		const chips = items.length ? "<span class=\"chips\" role=\"list\">" + items.map((item, index) => "<span class=\"chip\" role=\"listitem\"><span title=\"" + escape(item) + "\">" + escape(item) + "</span><button id=\"x-" + escape(key) + "-" + index + "\" data-remove=\"" + escape(key) + "\" data-index=\"" + index + "\" aria-label=\"" + escape(t("prefs.removeTerm", { term: item })) + "\" title=\"" + escape(t("prefs.removeTerm", { term: item })) + "\">" + ICONS.close() + "</button></span>").join("") + "</span>" : "";
		return chips + "<input class=\"field\" id=\"c-" + escape(key) + "\" data-add=\"" + escape(key) + "\" spellcheck=\"false\" placeholder=\"" + escape(t(TEXTS[key].placeholder)) + "\"" + described(key) + ">";
	}

	function textControl(key, current) {
		return "<input class=\"field mono\" id=\"c-" + escape(key) + "\" data-text=\"" + escape(key) + "\" value=\"" + escape(current) + "\" spellcheck=\"false\" placeholder=\"" + escape(t(TEXTS[key].placeholder)) + "\"" + described(key) + ">";
	}

	function dynamicOptions(key, info) {
		if (key === "language") {
			return [[null, t("locale.system")]].concat(((info.locale && info.locale.languages) || []).map((language) => [language.code, language.name]));
		}
		const terminals = info.terminals || [];
		return [["", terminals.length ? t("prefs.terminalAuto", { name: terminals[0].name }) : t("preferences.terminalNone")]].concat(terminals.map((terminal) => [terminal.id, terminal.name]));
	}

	function settingRow(entry) {
		const key = entry.key;
		const info = values();
		const kind = entry.kind;
		const current = info[key];
		const disabled = (key === "holdSeconds" && !info.answers) || (key === "remoteAuto" && remoteBroken());
		let control;
		if (kind.type === "toggle") {
			control = toggleControl(key, key === "remoteAuto" ? current && !remoteBroken() : current, disabled);
		} else if (kind.type === "choice" && !kind.options.length) {
			control = selectControl(key, dynamicOptions(key, info), current);
		} else if (kind.type === "choice") {
			const names = TEXTS[key].options || {};
			control = segmented(key, kind.options.map((option) => [option, names[option] ? t(names[option]) : comboText(option)]), current);
		} else if (kind.type === "slider") {
			control = sliderControl(key, kind, current, disabled);
		} else if (kind.type === "shortcut") {
			control = recorderControl(key, current);
		} else if (kind.type === "color") {
			control = colorControl(key, kind, current);
		} else if (kind.type === "list") {
			control = listControl(key, current || []);
		} else {
			control = textControl(key, current || "");
		}
		const error = errorText(state.errors[key]);
		let hint = t(TEXTS[key].hint(info));
		let tone = null;
		if (error) {
			hint = error;
			tone = "error";
		} else if (state.recording === key) {
			hint = t("preferences.shortcutCapture");
		} else if (key === "launcherShortcut" && info.launcherActive && normalizeCombo(info.launcherActive) !== normalizeCombo(current)) {
			hint = t("prefs.hint.launcherFallback", { shortcut: comboText(info.launcherActive) });
			tone = "warn";
		} else if (key === "remoteAuto" && remoteBroken()) {
			hint = t("preferences.remoteBroken");
			tone = "warn";
		} else if (key === "voiceEngine" && current === "whisper" && whisperMissing()) {
			hint = t("preferences.voiceWhisperMissing", { size: whisperSize() });
		} else if (key === "voiceEngine") {
			hint = t("preferences.voiceEngineHint", { size: whisperSize() });
		}
		return row(key, labelOf(key), control, hint, { tone, disabled, reset: (info.changed || []).includes(key) && !state.preview });
	}

	function remoteBroken() {
		return state.remoteHealth === "registry" || state.remoteHealth === "prompt";
	}

	function whisper() {
		return (state.voice || []).find((component) => component.id === "whisper-turbo");
	}

	function whisperMissing() {
		const model = whisper();
		return Boolean(model && !model.installed);
	}

	function whisperSize() {
		const model = whisper();
		return model ? Math.round(model.size / 1048576) : 0;
	}

	function batchPercent(progress) {
		const position = state.voiceBatch.findIndex((entry) => entry.id === progress.id);
		if (position < 0) {
			return Math.min(100, Math.floor(progress.received / Math.max(1, progress.total) * 100));
		}
		const total = state.voiceBatch.reduce((sum, entry) => sum + entry.size, 0);
		const done = state.voiceBatch.slice(0, position).reduce((sum, entry) => sum + entry.size, 0);
		return Math.min(100, Math.floor((done + Math.min(progress.received, state.voiceBatch[position].size)) / Math.max(1, total) * 100));
	}

	function extraRows(section) {
		const info = state.info || {};
		const rows = [];
		if (section === "voice") {
			const components = state.voice || [];
			const base = components.filter((component) => BASE_VOICE.includes(component.id));
			const installed = base.length > 0 && base.every((component) => component.installed);
			const installing = components.some((component) => component.installing);
			const missing = base.filter((component) => !component.installed).reduce((total, component) => total + component.size, 0);
			const progress = state.voiceProgress && state.voiceProgress.state === "downloading" ? batchPercent(state.voiceProgress) : 0;
			const control = installing ? ICONS.spinner() + "<span class=\"value\" id=\"voice-progress\">" + escape(t(state.voiceProgress && state.voiceProgress.state === "extracting" ? "preferences.voiceExtracting" : "preferences.voiceDownloading", { percent: progress })) + "</span>" : installed ? "<span class=\"value ok\">" + escape(t("preferences.voiceInstalled")) + "</span>" : "<button class=\"btn\" id=\"c-voiceModels\" data-action=\"voiceInstall\">" + escape(t("preferences.voiceInstall", { size: Math.round(missing / 1048576) })) + "</button>";
			rows.push({ id: "voiceModels", label: t("prefs.field.voiceModels"), hint: state.voiceError ? t("preferences.voiceError") : t("preferences.voiceHint", { dictate: comboText(info.dictateShortcut), read: comboText(info.readShortcut) }), tone: state.voiceError ? "error" : null, control });
		}
		if (section === "terminal") {
			const claude = state.claude || { state: "ready" };
			const version = claude.version ? claude.version.replace(/\s*\(Claude Code\)/, "") : "";
			const status = "<span class=\"value" + (claude.state === "ready" ? "" : " muted") + "\">" + escape(t(CLAUDE_STATES[claude.state] || "claudeCode.ready", { version })) + "</span>";
			const action = CLAUDE_ACTIONS[claude.state] ? "<button class=\"btn\" id=\"c-claudeStatus\" data-action=\"claudeHelp\">" + escape(t(CLAUDE_ACTIONS[claude.state])) + "</button>" : "";
			rows.push({ id: "claudeStatus", label: t("preferences.claude"), hint: claude.path || "", control: status + action });
		}
		if (section === "updates") {
			const status = state.update || { state: "idle", managed: false };
			const busy = status.state === "checking" || status.state === "downloading";
			const action = !status.managed ? "" : status.state === "ready" ? "<button class=\"btn\" id=\"c-updateState\" data-action=\"updateInstall\">" + escape(t("preferences.updateRestart")) + "</button>" : status.state === "available" ? "<button class=\"btn\" id=\"c-updateState\" data-action=\"updateInstall\">" + escape(t("preferences.updateInstall")) + "</button>" : "<button class=\"btn\" id=\"c-updateState\" data-action=\"updateCheck\"" + (busy ? " disabled" : "") + ">" + (busy ? ICONS.spinner() : "") + escape(t("preferences.updateCheck")) + "</button>";
			const hint = status.restored ? t("preferences.restored", { from: status.restored.from, to: status.restored.to }) : status.managed ? t(UPDATE_STATES[status.state] || "preferences.updateState.idle", { version: status.version || "" }) : t("preferences.updateState.unmanaged");
			rows.push({ id: "updateState", label: t("prefs.field.updateState"), hint, tone: status.restored ? "warn" : null, control: "<span class=\"value\">" + escape(t("preferences.version", { version: info.version || "" })) + "</span>" + action });
		}
		if (section === "plugins") {
			rows.push.apply(rows, pluginRows(info));
		}
		if (section === "about") {
			rows.push({ id: "version", label: t("prefs.field.version"), hint: t("preferences.license"), control: "<span class=\"value\">" + escape(t("preferences.version", { version: info.version || "" })) + "</span>" });
			rows.push({ id: "repository", label: t("prefs.field.repository"), hint: info.repository || "", control: "<button class=\"btn\" id=\"c-repository\" data-action=\"repository\">" + ICONS.external() + escape(t("preferences.repository")) + "</button>" });
			rows.push({ id: "welcome", label: t("prefs.field.welcome"), hint: t("prefs.hint.welcome"), control: "<button class=\"btn\" id=\"c-welcome\" data-action=\"welcome\">" + escape(t("preferences.welcome")) + "</button>" });
			if (tr.platform !== "windows") {
				rows.push({ id: "uninstall", label: t("prefs.field.uninstall"), hint: t("prefs.hint.uninstall"), control: "<button class=\"btn danger\" id=\"c-uninstall\" data-action=\"uninstall\">" + escape(t(state.uninstallArmed ? "preferences.uninstallConfirm" : "preferences.uninstall")) + "</button>" });
			}
		}
		return rows;
	}

	function ago(at) {
		if (!at) {
			return t("prefs.plugins.never");
		}
		const minutes = Math.max(0, Math.round((Date.now() - at) / 60000));
		if (minutes < 1) {
			return t("prefs.plugins.justNow");
		}
		return minutes < 60 ? t("prefs.plugins.minutesAgo", { count: minutes }) : t("prefs.plugins.hoursAgo", { count: Math.round(minutes / 60) });
	}

	function permissionList(lines, added) {
		const fresh = added || [];
		return "<ul class=\"perm-list\">" + lines.map((line) => "<li>" + (fresh.includes(line) ? "<span class=\"tag new\">" + escape(t("prefs.plugins.new")) + "</span>" : "") + "<span>" + escape(line) + "</span></li>").join("") + "</ul>";
	}

	function signature(key) {
		return key ? t("prefs.plugins.signed", { key: key.slice(0, 8) }) : t("prefs.plugins.unsigned");
	}

	function pluginCard(plugin) {
		const open = state.pluginOpen === plugin.id;
		const on = plugin.enabled && !plugin.crashed;
		const id = escape(plugin.id);
		const status = plugin.crashed ? ["bad", t("extensions.state.crashed")] : plugin.pending ? ["warn", t("prefs.plugins.updateWaiting", { version: plugin.pending.version })] : plugin.key ? null : ["warn", signature(null)];
		const parts = [plugin.version].concat(plugin.key ? [signature(plugin.key)] : []);
		const sub = parts.join(" · ") + (status ? " · " + status[1] : "");
		const head = "<div class=\"pcard-head\"><button class=\"switch\" role=\"switch\" id=\"c-plugin-" + id + "\" aria-checked=\"" + on + "\" aria-label=\"" + escape(plugin.name) + "\" data-set=\"plugin:" + id + "\" data-value=\"" + !on + "\"><i></i></button><button class=\"pcard-open\" id=\"o-plugin-" + id + "\" data-action=\"pluginOpen\" data-id=\"" + id + "\" aria-expanded=\"" + open + "\"><span class=\"ptext\"><span class=\"name\" title=\"" + escape(plugin.name) + "\">" + escape(plugin.name) + "</span><span class=\"sub\" title=\"" + escape(sub) + "\">" + escape(parts.join(" · ")) + (status ? " · <span class=\"" + status[0] + "\">" + escape(status[1]) + "</span>" : "") + "</span></span>" + ICONS.chevron() + "</button></div>";
		if (!open) {
			return "<div class=\"pcard\">" + head + "</div>";
		}
		const busy = state.pluginBusy === plugin.id;
		const description = plugin.description ? "<p class=\"pcard-text\">" + escape(plugin.description) + "</p>" : "";
		const origin = "<p class=\"pcard-meta\">" + escape(plugin.registry ? t("prefs.plugins.from", { registry: plugin.registry }) : t("prefs.plugins.local")) + (plugin.key ? " · " + escape(t("prefs.plugins.key", { key: plugin.key })) : "") + "</p>";
		const pending = plugin.pending ? "<div class=\"pcard-update\"><div class=\"pcard-title\">" + escape(t("prefs.plugins.updateTitle", { version: plugin.pending.version })) + "</div>" + (plugin.pending.added.length ? "<p class=\"pcard-text\">" + escape(t("prefs.plugins.updateAsks")) + "</p>" + permissionList(plugin.pending.added, plugin.pending.added) : "") + "<div class=\"pcard-actions\"><button class=\"btn primary\" id=\"u-plugin-" + id + "\" data-action=\"pluginUpdate\" data-id=\"" + id + "\"" + (busy ? " disabled" : "") + ">" + (busy ? ICONS.spinner() : "") + escape(t("prefs.plugins.updateAccept")) + "</button></div></div>" : "";
		const permissions = "<div class=\"pcard-title\">" + escape(t("prefs.plugins.granted")) + "</div>" + permissionList(plugin.permissions || []);
		const log = state.pluginLog && state.pluginLog.id === plugin.id ? "<pre class=\"plog\" tabindex=\"0\" aria-label=\"" + escape(t("prefs.plugins.log")) + "\">" + (state.pluginLog.lines.length ? state.pluginLog.lines.map(escape).join("\n") : escape(t("prefs.plugins.logEmpty"))) + "</pre>" : "";
		const armed = state.pluginArmed === plugin.id;
		const actions = "<div class=\"pcard-actions\"><button class=\"btn\" id=\"l-plugin-" + id + "\" data-action=\"pluginLog\" data-id=\"" + id + "\" aria-pressed=\"" + Boolean(log) + "\">" + escape(t(log ? "prefs.plugins.logHide" : "prefs.plugins.log")) + "</button><button class=\"btn danger\" id=\"x-plugin-" + id + "\" data-action=\"pluginUninstall\" data-id=\"" + id + "\"" + (busy ? " disabled" : "") + ">" + escape(t(armed ? "prefs.plugins.uninstallConfirm" : "prefs.plugins.uninstall")) + "</button></div>";
		return "<div class=\"pcard open\">" + head + "<div class=\"pcard-body\">" + description + origin + pending + permissions + actions + log + "</div></div>";
	}

	function catalogCard(entry) {
		const key = entry.registry + "/" + entry.id;
		const confirming = state.pluginInstall === key;
		const busy = state.pluginBusy === key;
		const size = entry.size >= 1048576 ? t("prefs.plugins.sizeMb", { size: (entry.size / 1048576).toFixed(1) }) : t("prefs.plugins.sizeKb", { size: Math.max(1, Math.round(entry.size / 1024)) });
		const sub = [entry.version, entry.author].filter(Boolean).join(" · ");
		const head = "<div class=\"pcard-head\"><span class=\"ptext\"><span class=\"name\" title=\"" + escape(entry.name) + "\">" + escape(entry.name) + "</span><span class=\"sub\" title=\"" + escape(sub) + "\">" + escape(sub) + "</span></span>" + (confirming ? "" : "<button class=\"btn\" id=\"i-" + escape(entry.registry) + "-" + escape(entry.id) + "\" data-action=\"pluginInstallAsk\" data-id=\"" + escape(key) + "\">" + escape(t("prefs.plugins.install")) + "</button>") + "</div>";
		const description = entry.description ? "<p class=\"pcard-text\">" + escape(entry.description) + "</p>" : "";
		const confirm = confirming ? "<div class=\"pcard-body\"><p class=\"pcard-meta\">" + escape(t("prefs.plugins.from", { registry: entry.registry })) + " · " + escape(t("prefs.plugins.key", { key: entry.key })) + " · " + escape(size) + "</p><div class=\"pcard-title\">" + escape(t("prefs.plugins.asks")) + "</div>" + permissionList(entry.permissions) + "<div class=\"pcard-actions\"><button class=\"btn primary\" id=\"ic-" + escape(entry.registry) + "-" + escape(entry.id) + "\" data-action=\"pluginInstall\" data-id=\"" + escape(key) + "\"" + (busy ? " disabled" : "") + ">" + (busy ? ICONS.spinner() : "") + escape(t("prefs.plugins.installAccept")) + "</button><button class=\"btn ghost\" id=\"ix-" + escape(entry.registry) + "-" + escape(entry.id) + "\" data-action=\"pluginInstallCancel\">" + escape(t("prefs.plugins.cancel")) + "</button></div></div>" : "";
		return "<div class=\"pcard" + (confirming ? " open" : "") + "\">" + head + (confirming ? "" : description) + confirm + "</div>";
	}

	function pluginRows(info) {
		const rows = [];
		const plugins = info.plugins || [];
		const error = state.pluginError || {};
		if (info.pluginsSupported === false) {
			rows.push({ id: "pluginsInstalled", label: t("prefs.field.plugins"), hint: t("prefs.plugins.unsupported"), control: "<span class=\"value muted\">" + escape(t("preferences.noPlugins")) + "</span>" });
			return rows;
		}
		const installed = plugins.length ? "<div class=\"pcards\">" + plugins.map(pluginCard).join("") + "</div>" : "<span class=\"value muted\">" + escape(t("preferences.noPlugins")) + "</span>";
		rows.push({ id: "pluginsInstalled", label: t("prefs.field.plugins"), hint: error.row === "pluginsInstalled" ? error.text : t("prefs.plugins.installedHint"), tone: error.row === "pluginsInstalled" ? "error" : null, control: installed });
		const checking = state.pluginBusy === "check";
		rows.push({ id: "pluginUpdates", label: t("prefs.field.pluginUpdates"), hint: error.row === "pluginUpdates" ? error.text : t("prefs.plugins.updatesHint"), tone: error.row === "pluginUpdates" ? "error" : null, control: "<span class=\"value\">" + escape(t("prefs.plugins.checked", { when: ago(info.pluginsChecked) })) + "</span><button class=\"btn\" id=\"c-pluginUpdates\" data-action=\"pluginCheck\"" + (checking ? " disabled" : "") + ">" + (checking ? ICONS.spinner() : "") + escape(t("prefs.plugins.check")) + "</button>" });
		const catalog = info.pluginCatalog || [];
		rows.push({ id: "pluginCatalog", label: t("prefs.field.pluginCatalog"), hint: error.row === "pluginCatalog" ? error.text : t("prefs.plugins.catalogHint"), tone: error.row === "pluginCatalog" ? "error" : null, control: catalog.length ? "<div class=\"pcards\">" + catalog.map(catalogCard).join("") + "</div>" : "<span class=\"value muted\">" + escape(t("prefs.plugins.catalogEmpty")) + "</span>" });
		const registries = (info.pluginRegistries || []).map((source) => {
			const name = escape(source.name);
			const remove = source.official ? "<span class=\"icon-gap\" aria-hidden=\"true\"></span>" : "<button class=\"icon-btn\" id=\"x-registry-" + name + "\" data-action=\"registryRemove\" data-id=\"" + name + "\" title=\"" + escape(t("prefs.plugins.registryRemove", { name: source.name })) + "\" aria-label=\"" + escape(t("prefs.plugins.registryRemove", { name: source.name })) + "\">" + ICONS.close() + "</button>";
			return "<div class=\"reg-row\"><button class=\"switch\" role=\"switch\" id=\"c-registry-" + name + "\" aria-checked=\"" + source.enabled + "\" aria-label=\"" + escape(source.official ? t("prefs.plugins.official") : source.name) + "\" data-action=\"registryEnable\" data-id=\"" + name + "\" data-value=\"" + !source.enabled + "\"><i></i></button><span class=\"reg-text\"><span class=\"name\" title=\"" + escape(source.official ? t("prefs.plugins.official") : source.name) + "\">" + escape(source.official ? t("prefs.plugins.official") : source.name) + "</span><span class=\"url\" title=\"" + escape(source.url) + "\">" + escape(source.url) + "</span></span><span class=\"meta mono\" title=\"" + escape(t("prefs.plugins.key", { key: source.key })) + "\">" + escape(source.key.slice(0, 8)) + "</span>" + remove + "</div>";
		}).join("");
		const adding = state.pluginBusy === "registry";
		const form = "<div class=\"reg-add\"><input class=\"field mono\" id=\"c-registryUrl\" data-draft=\"registryUrl\" value=\"" + escape(state.registryUrl) + "\" spellcheck=\"false\" placeholder=\"https://…/index.json\" aria-label=\"" + escape(t("prefs.plugins.registryUrl")) + "\"><input class=\"field mono\" id=\"c-registryKey\" data-draft=\"registryKey\" value=\"" + escape(state.registryKey) + "\" spellcheck=\"false\" placeholder=\"" + escape(t("prefs.plugins.registryKeyPlaceholder")) + "\" aria-label=\"" + escape(t("prefs.plugins.registryKey")) + "\"><button class=\"btn\" id=\"c-registryAdd\" data-action=\"registryAdd\"" + (adding || !state.registryUrl.trim() || !state.registryKey.trim() ? " disabled" : "") + ">" + (adding ? ICONS.spinner() : "") + escape(t("prefs.plugins.registryAdd")) + "</button></div>";
		rows.push({ id: "pluginRegistries", label: t("prefs.field.pluginRegistries"), hint: error.row === "pluginRegistries" ? error.text : t("prefs.plugins.registriesHint"), tone: error.row === "pluginRegistries" ? "error" : null, control: "<div class=\"reg-list\">" + registries + "</div>" + form });
		if (info.pluginDeveloper) {
			const loading = state.pluginBusy === "folder";
			rows.push({ id: "pluginFolder", label: t("prefs.field.pluginFolder"), hint: error.row === "pluginFolder" ? error.text : t("prefs.plugins.folderHint"), tone: error.row === "pluginFolder" ? "error" : null, control: "<input class=\"field mono\" id=\"c-pluginFolder\" data-draft=\"pluginFolder\" value=\"" + escape(state.pluginFolder) + "\" spellcheck=\"false\" placeholder=\"C:\\…\\my-plugin\" aria-label=\"" + escape(t("prefs.field.pluginFolder")) + "\"><button class=\"btn\" id=\"c-pluginFolderLoad\" data-action=\"pluginFolder\"" + (loading || !state.pluginFolder.trim() ? " disabled" : "") + ">" + (loading ? ICONS.spinner() : "") + escape(t("prefs.plugins.folderLoad")) + "</button>" });
		}
		return rows;
	}

	async function pluginCall(busy, row, command, args, done) {
		state.pluginBusy = busy;
		state.pluginError = null;
		render();
		try {
			receive(await invoke(command, args));
			if (done) {
				done();
			}
			announce(t("prefs.saved"));
			window.HaloMotion.sound("ok");
		} catch (error) {
			const messages = { signature: "prefs.plugins.error.signature", key: "prefs.plugins.error.key", sha256: "prefs.plugins.error.sha256", unsigned: "prefs.plugins.error.unsigned", url: "prefs.plugins.error.url", exists: "prefs.plugins.error.exists", developer: "prefs.plugins.error.developer", folder: "prefs.plugins.error.folder", check: "prefs.plugins.error.check" };
			state.pluginError = { row, text: t(messages[String(error)] || "prefs.plugins.error.failed") };
			shakeRow(row);
		}
		state.pluginBusy = null;
		render();
	}

	async function pluginAction(name, element) {
		const id = element.dataset.id;
		if (name === "pluginOpen") {
			state.pluginOpen = state.pluginOpen === id ? null : id;
			state.pluginArmed = null;
			render();
		} else if (name === "pluginLog") {
			if (state.pluginLog && state.pluginLog.id === id) {
				state.pluginLog = null;
			} else {
				state.pluginLog = { id, lines: (await invoke("plugin_log", { id })) || [] };
			}
			render();
		} else if (name === "pluginUninstall") {
			if (state.pluginArmed !== id) {
				state.pluginArmed = id;
				render();
				setTimeout(() => {
					if (state.pluginArmed === id) {
						state.pluginArmed = null;
						render();
					}
				}, 4000);
				return;
			}
			state.pluginArmed = null;
			await pluginCall(id, "pluginsInstalled", "plugin_uninstall", { id }, () => toast(t("prefs.plugins.removed")));
		} else if (name === "pluginUpdate") {
			await pluginCall(id, "pluginsInstalled", "plugin_update", { id }, () => toast(t("prefs.plugins.updated")));
		} else if (name === "pluginCheck") {
			await pluginCall("check", "pluginUpdates", "plugin_check", {});
		} else if (name === "pluginInstallAsk") {
			state.pluginInstall = id;
			render();
			const confirm = document.getElementById("ic-" + id.replace("/", "-"));
			if (confirm) {
				confirm.focus();
			}
		} else if (name === "pluginInstallCancel") {
			state.pluginInstall = null;
			render();
		} else if (name === "pluginInstall") {
			const [registry, plugin] = id.split("/");
			await pluginCall(id, "pluginCatalog", "plugin_install", { registry, id: plugin }, () => {
				state.pluginInstall = null;
				toast(t("prefs.plugins.installed"));
			});
		} else if (name === "registryEnable") {
			await pluginCall("registry", "pluginRegistries", "registry_enable", { name: id, enabled: element.dataset.value === "true" });
		} else if (name === "registryRemove") {
			await pluginCall("registry", "pluginRegistries", "registry_remove", { name: id });
		} else if (name === "registryAdd") {
			await pluginCall("registry", "pluginRegistries", "registry_add", { url: state.registryUrl.trim(), key: state.registryKey.trim() }, () => {
				state.registryUrl = "";
				state.registryKey = "";
			});
		} else if (name === "pluginFolder") {
			await pluginCall("folder", "pluginFolder", "plugin_developer_load", { path: state.pluginFolder.trim() }, () => toast(t("prefs.plugins.loaded")));
		}
	}

	function pluginGroups() {
		return (state.schema && state.schema.pluginSettings) || [];
	}

	function entries(section) {
		const specs = state.schema ? state.schema.specs.filter((entry) => entry.section === section) : [];
		const extras = extraRows(section).map((extra) => ({ id: extra.id, section, label: extra.label, text: extra.label + " " + extra.hint, html: () => row(extra.id, extra.label, extra.control, extra.hint, { tone: extra.tone }) }));
		const settings = specs.map((entry) => {
			const names = TEXTS[entry.key].options || {};
			const text = [labelOf(entry.key), t(TEXTS[entry.key].hint(values()))].concat(Object.values(names).map((name) => t(name))).join(" ");
			return { id: entry.key, section, label: labelOf(entry.key), text, html: () => settingRow(entry) };
		});
		const order = { voice: ["voiceModels"], terminal: [], updates: [], plugins: ["pluginsInstalled", "pluginUpdates", "pluginCatalog", "pluginRegistries"], about: [] };
		const first = extras.filter((extra) => (order[section] || []).includes(extra.id));
		const last = extras.filter((extra) => !(order[section] || []).includes(extra.id));
		const plugins = section === "plugins" ? pluginGroups().flatMap((group) => (group.specs || []).map((entry) => ({ id: "plugin:" + group.id + ":" + entry.key, section, label: entry.label || entry.key, text: (entry.label || "") + " " + (entry.hint || ""), html: () => row("plugin-" + group.id + "-" + entry.key, entry.label || entry.key, "<span class=\"value muted\">" + escape(JSON.stringify((group.values || {})[entry.key] === undefined ? entry.default : group.values[entry.key])) + "</span>", entry.hint || "") }))) : [];
		return first.concat(settings, last, plugins);
	}

	function matches(entry) {
		const words = fold(state.query).split(/\s+/).filter(Boolean);
		const haystack = fold(entry.text + " " + t(SECTIONS[entry.section].label));
		return words.every((word) => haystack.includes(word));
	}

	function previewHtml() {
		const info = values();
		const accent = info.accent || "#7C86F2";
		const swatch = ((spec("accent") || { kind: { swatches: [] } }).kind.swatches || []).find((entry) => entry.dark === accent);
		const lightBar = window.HaloAppearance.light(info.theme);
		const barAccent = lightBar ? (swatch ? swatch.light : accent) : accent;
		const mode = info.compactMode;
		const island = mode === "hidden" ? "<div class=\"isl ghost\">" + escape(t("preferences.compactHidden")) + "</div>" : mode === "detailed" ? "<div class=\"isl\" style=\"--p-accent: " + escape(accent) + ";\">" + ICONS.pencil() + "<span>api-server</span><span class=\"m\">" + escape(t("welcome.intro.activity")) + "</span><span class=\"m\">2 min</span></div>" : "<div class=\"isl small\" style=\"--p-accent: " + escape(accent) + ";\">" + ICONS.spinner() + "<span>api-server</span></div>";
		const bar = "<div class=\"pbar " + (lightBar ? "light" : "dark") + (info.barBackground === "translucent" ? " translucent" : "") + "\" style=\"--p-accent: " + escape(barAccent) + ";\"><div class=\"in\">" + ICONS.search() + "<span class=\"caret\"></span><span>" + escape(t("welcome.intro.ask")) + "</span></div><div class=\"r on\">" + ICONS.chat() + "<span>api-server</span><span class=\"m\">2 min</span></div><div class=\"r\">" + ICONS.folder() + "<span>web-app</span><span class=\"m\">1 h</span></div></div>";
		return "<div class=\"preview-block\"><div class=\"preview\" aria-hidden=\"true\"><div class=\"win a\"></div><div class=\"win b\"></div>" + island + bar + "</div><div class=\"preview-cap\">" + escape(t("prefs.previewCaption")) + "</div></div>";
	}

	function renderNav() {
		const counts = {};
		if (state.query.trim()) {
			for (const section of state.schema.sections) {
				counts[section] = entries(section).filter(matches).length;
			}
		}
		const nav = root.querySelector(".nav");
		nav.innerHTML = state.schema.sections.map((section) => {
			const current = !state.query.trim() && section === state.section;
			const count = state.query.trim() ? "<span class=\"count\" aria-hidden=\"true\">" + counts[section] + "</span>" : "";
			const label = t(SECTIONS[section].label);
			return "<button id=\"n-" + section + "\" data-section=\"" + section + "\" class=\"" + (state.query.trim() && !counts[section] ? "empty" : "") + "\"" + (current ? " aria-current=\"page\"" : "") + " tabindex=\"" + (current || (state.query.trim() && section === state.schema.sections[0]) ? "0" : "-1") + "\" aria-label=\"" + escape(state.query.trim() ? t("prefs.navCount", { section: label, count: counts[section] }) : label) + "\">" + ICONS[SECTIONS[section].icon]() + "<span class=\"label\">" + escape(label) + "</span>" + count + "</button>";
		}).join("");
		const changed = (state.info.changed || []).length;
		root.querySelector(".side-foot").innerHTML = "<button class=\"btn ghost\" id=\"reset-all\" data-action=\"resetAll\"" + (changed ? "" : " disabled") + ">" + ICONS.reset() + escape(t(state.armed ? "prefs.resetAllConfirm" : "prefs.resetAll")) + "</button><div class=\"note\" aria-live=\"polite\">" + escape(state.armed ? t("prefs.resetAllHint") : (changed ? t("prefs.changedCount", { count: changed }) : t("prefs.allDefault"))) + "</div>";
	}

	function renderMain() {
		const head = root.querySelector(".head");
		const body = root.querySelector(".body");
		const query = state.query.trim();
		if (query) {
			const groups = state.schema.sections.map((section) => [section, entries(section).filter(matches)]).filter(([, found]) => found.length);
			const total = groups.reduce((sum, [, found]) => sum + found.length, 0);
			head.innerHTML = "<h1 id=\"title\">" + escape(t("prefs.results", { query })) + "</h1><p class=\"lead\">" + escape(t("prefs.resultsCount", { count: total })) + "</p>";
			body.innerHTML = total ? groups.map(([section, found]) => "<h2 class=\"group-title\">" + escape(t(SECTIONS[section].label)) + "</h2>" + found.map((entry) => entry.html()).join("")).join("") : "<div class=\"empty-state\"><div class=\"t\">" + escape(t("prefs.noResults")) + "</div><div class=\"d\">" + escape(t("prefs.noResultsHint")) + "</div></div>";
			return;
		}
		const section = SECTIONS[state.section];
		head.innerHTML = "<h1 id=\"title\">" + escape(t(section.label)) + "</h1><p class=\"lead\">" + escape(t(section.lead)) + "</p>";
		body.innerHTML = (state.section === "appearance" ? previewHtml() : "") + entries(state.section).map((entry) => entry.html()).join("");
	}

	function render() {
		if (!state.schema || !state.info) {
			return;
		}
		const focused = document.activeElement && document.activeElement.id;
		renderNav();
		renderMain();
		if (focused && focused !== "search") {
			const again = document.getElementById(focused);
			if (again && again !== document.activeElement) {
				again.focus({ preventScroll: true });
			}
		}
	}

	function updatePreview() {
		const block = root.querySelector(".preview-block");
		if (block) {
			block.outerHTML = previewHtml();
		}
	}

	function applyAppearance() {
		window.HaloAppearance.apply(state.info);
		if (params.get("theme")) {
			document.documentElement.dataset.theme = params.get("theme");
		}
	}

	function announce(text) {
		const live = document.getElementById("live");
		if (live) {
			live.textContent = "";
			setTimeout(() => {
				live.textContent = text;
			}, 30);
		}
	}

	function toast(text) {
		let element = root.querySelector(".toast");
		if (!element) {
			element = document.createElement("div");
			element.className = "toast";
			element.setAttribute("aria-hidden", "true");
			root.appendChild(element);
		}
		element.textContent = text;
		window.HaloMotion.appear(element);
		clearTimeout(toastTimer);
		toastTimer = setTimeout(() => {
			const leaving = root.querySelector(".toast");
			if (leaving) {
				const animation = window.HaloMotion.play(leaving, [{ opacity: 1 }, { opacity: 0 }], window.HaloMotion.MOTION.quick, window.HaloMotion.MOTION.exit);
				leaving.style.opacity = "0";
				(animation && animation.finished ? animation.finished : Promise.resolve()).then(() => leaving.remove(), () => leaving.remove());
			}
		}, 1600);
	}

	function shakeRow(key) {
		const element = root.querySelector("[data-row=\"" + key + "\"] .ctl");
		if (element && window.HaloMotion.shake) {
			window.HaloMotion.shake(element);
		}
	}

	function receive(info) {
		if (!info) {
			return;
		}
		state.info = info;
		applyAppearance();
		window.HaloMotion.setSounds(info.sounds);
	}

	async function commit(key, value) {
		const previous = state.info;
		state.preview = null;
		delete state.errors[key];
		if (!key.startsWith("plugin:")) {
			state.info = Object.assign({}, state.info, { [key]: value });
		}
		render();
		try {
			const info = await invoke("set_setting", { key, value });
			receive(info);
			if (key === "language") {
				await relocalize();
			}
			if (key === "voiceEngine" && value === "whisper" && whisperMissing()) {
				invoke("voice_install", { ids: ["whisper-turbo"] }).then(loadVoice);
			}
			announce(t("prefs.saved"));
			window.HaloMotion.sound("ok");
		} catch (error) {
			state.info = previous;
			state.errors[key] = parseError(error);
			window.HaloMotion.sound("error");
		}
		render();
		if (state.errors[key]) {
			shakeRow(key);
		}
	}

	async function resetKey(key) {
		state.preview = null;
		delete state.errors[key];
		try {
			receive(await invoke("reset_setting", { key }));
			if (key === "language") {
				await relocalize();
			}
			announce(t("prefs.resetOne", { label: labelOf(key) }));
		} catch (error) {
			state.errors[key] = parseError(error);
		}
		render();
		const control = document.getElementById("c-" + key) || root.querySelector("[data-row=\"" + key + "\"] [data-set], [data-row=\"" + key + "\"] input");
		if (control) {
			control.focus({ preventScroll: true });
		}
	}

	async function resetAll() {
		if (!state.armed) {
			state.armed = true;
			clearTimeout(armTimer);
			armTimer = setTimeout(() => {
				state.armed = false;
				render();
			}, 4000);
			render();
			return;
		}
		clearTimeout(armTimer);
		state.armed = false;
		state.errors = {};
		try {
			receive(await invoke("reset_setting", { key: null }));
			await relocalize();
			toast(t("prefs.resetDone"));
			announce(t("prefs.resetDone"));
		} catch (error) {
			state.errors[String(error).split(":")[1] || "launcherShortcut"] = parseError(error);
		}
		render();
	}

	function startRecording(key) {
		if (state.recording === key) {
			stopRecording();
			render();
			return;
		}
		state.recording = key;
		state.held = [];
		delete state.errors[key];
		invoke("settings_recording", { active: true });
		render();
		const recorder = document.getElementById("c-" + key);
		if (recorder) {
			recorder.focus({ preventScroll: true });
		}
	}

	function stopRecording() {
		if (state.recording) {
			state.recording = null;
			state.held = [];
			invoke("settings_recording", { active: false });
		}
	}

	function recordKey(event) {
		const key = state.recording;
		event.preventDefault();
		event.stopPropagation();
		const held = [event.ctrlKey && "Ctrl", event.altKey && "Alt", event.shiftKey && "Shift", event.metaKey && "Win"].filter(Boolean);
		if (event.key === "Escape" && !held.length) {
			stopRecording();
			render();
			return;
		}
		const name = event.code === "Space" ? "Space" : /^Key[A-Z]$/.test(event.code) ? event.code.slice(3) : /^Digit[0-9]$/.test(event.code) ? event.code.slice(5) : /^F([1-9]|1[0-9]|2[0-4])$/.test(event.code) ? event.code : null;
		if (!name) {
			state.held = held;
			render();
			return;
		}
		const combo = normalizeCombo(held.concat(name).join("+"));
		if (!combo) {
			state.held = [];
			state.errors[key] = { kind: "modifier" };
			render();
			shakeRow(key);
			return;
		}
		stopRecording();
		if (reserved(combo)) {
			state.errors[key] = { kind: "reserved" };
			render();
			shakeRow(key);
			return;
		}
		const other = conflict(key, combo);
		if (other) {
			state.errors[key] = { kind: "conflict", other };
			render();
			shakeRow(key);
			return;
		}
		commit(key, combo);
	}

	function addTerms(key, input) {
		const terms = input.value.split(/[,\n]/).map((term) => term.trim()).filter(Boolean);
		if (!terms.length) {
			return;
		}
		input.value = "";
		commit(key, (state.info[key] || []).concat(terms));
	}

	function goto(target) {
		if (!target || !state.schema) {
			return;
		}
		state.query = "";
		const search = document.getElementById("search");
		if (search) {
			search.value = "";
		}
		if (SECTIONS[target]) {
			state.section = target;
			render();
			return;
		}
		const found = spec(target);
		if (!found) {
			return;
		}
		state.section = found.section;
		render();
		const element = root.querySelector("[data-row=\"" + target + "\"]");
		if (element) {
			element.scrollIntoView({ block: "center" });
			element.classList.add("flash");
			const control = element.querySelector("button, input, select");
			if (control) {
				control.focus({ preventScroll: true });
			}
		}
	}

	function selectSection(section, focusNav) {
		state.section = section;
		state.query = "";
		document.getElementById("search").value = "";
		state.preview = null;
		render();
		root.querySelector(".body").scrollTop = 0;
		window.HaloMotion.play(root.querySelector(".main"), [{ opacity: 0, transform: "translateY(4px)" }, { opacity: 1, transform: "none" }], window.HaloMotion.MOTION.quick);
		if (focusNav) {
			document.getElementById("n-" + section).focus();
		}
	}

	function moveRadio(element, step) {
		const group = [...element.parentElement.querySelectorAll("[role=radio]")];
		const index = (group.indexOf(element) + step + group.length) % group.length;
		const target = group[index];
		commit(target.dataset.set, JSON.parse(target.dataset.value)).then(() => {
			const again = document.getElementById(target.id);
			if (again) {
				again.focus();
			}
		});
	}

	function loadVoice() {
		return invoke("voice_status").then((components) => {
			if (components) {
				state.voice = components;
				render();
			}
		});
	}

	function voiceEvent(progress) {
		state.voiceProgress = progress;
		state.voiceError = !["downloading", "extracting", "installed"].includes(progress.state);
		const text = document.getElementById("voice-progress");
		if ((progress.state === "downloading" || progress.state === "extracting") && text) {
			text.textContent = t(progress.state === "extracting" ? "preferences.voiceExtracting" : "preferences.voiceDownloading", { percent: batchPercent(progress) });
			return;
		}
		loadVoice();
	}

	async function relocalize() {
		const info = state.info;
		const wanted = info && info.locale ? info.locale.language : null;
		if (wanted && wanted !== tr.language) {
			tr = await loadTranslator([wanted]);
			document.documentElement.lang = tr.language;
			document.title = t("prefs.window");
			skeleton();
		}
	}

	function skeleton() {
		root.innerHTML = "<aside class=\"side\"><div class=\"search\">" + ICONS.search() + "<input id=\"search\" type=\"search\" autocomplete=\"off\" spellcheck=\"false\" placeholder=\"" + escape(t("prefs.search")) + "\" aria-label=\"" + escape(t("prefs.search")) + "\" aria-keyshortcuts=\"Control+F\" value=\"" + escape(state.query) + "\"><button class=\"clear\" data-action=\"clearSearch\" title=\"" + escape(t("prefs.clearSearch")) + "\" aria-label=\"" + escape(t("prefs.clearSearch")) + "\"" + (state.query ? "" : " hidden") + ">" + ICONS.close() + "</button><span class=\"kbd\" aria-hidden=\"true\"" + (state.query ? " hidden" : "") + ">" + escape(keyName("Ctrl")) + " F</span></div><nav class=\"nav\" aria-label=\"" + escape(t("prefs.nav")) + "\"></nav><div class=\"side-foot\"></div></aside><main class=\"main\" aria-labelledby=\"title\"><div class=\"head\"></div><div class=\"body\"></div></main><div class=\"sr\" id=\"live\" aria-live=\"polite\"></div>";
		render();
	}

	root.addEventListener("click", (event) => {
		const nav = event.target.closest("[data-section]");
		if (nav) {
			selectSection(nav.dataset.section, false);
			return;
		}
		const reset = event.target.closest("[data-reset]");
		if (reset) {
			resetKey(reset.dataset.reset);
			return;
		}
		const record = event.target.closest("[data-record]");
		if (record) {
			startRecording(record.dataset.record);
			return;
		}
		const remove = event.target.closest("[data-remove]");
		if (remove) {
			const key = remove.dataset.remove;
			const index = Number(remove.dataset.index);
			commit(key, (state.info[key] || []).filter((item, position) => position !== index)).then(() => {
				const next = document.getElementById("x-" + key + "-" + Math.min(index, (state.info[key] || []).length - 1)) || document.getElementById("c-" + key);
				if (next) {
					next.focus();
				}
			});
			return;
		}
		const setting = event.target.closest("[data-set]");
		if (setting && !setting.disabled) {
			if (state.recording) {
				stopRecording();
			}
			commit(setting.dataset.set, JSON.parse(setting.dataset.value));
			return;
		}
		const action = event.target.closest("[data-action]");
		if (!action || action.disabled) {
			return;
		}
		const name = action.dataset.action;
		if (name.startsWith("plugin") || name.startsWith("registry")) {
			pluginAction(name, action);
			return;
		}
		if (name === "clearSearch") {
			state.query = "";
			const search = document.getElementById("search");
			search.value = "";
			action.hidden = true;
			root.querySelector(".search .kbd").hidden = false;
			render();
			search.focus();
		} else if (name === "resetAll") {
			resetAll();
		} else if (name === "voiceInstall") {
			state.voiceError = false;
			state.voiceBatch = (state.voice || []).filter((component) => BASE_VOICE.includes(component.id) && !component.installed).map((component) => ({ id: component.id, size: component.size }));
			state.voice = (state.voice || []).map((component) => state.voiceBatch.some((entry) => entry.id === component.id) ? Object.assign({}, component, { installing: true }) : component);
			state.voiceProgress = { id: state.voiceBatch.length ? state.voiceBatch[0].id : "", state: "downloading", received: 0, total: 1 };
			render();
			invoke("voice_install", { ids: state.voiceBatch.map((entry) => entry.id) }).then(loadVoice);
		} else if (name === "claudeHelp") {
			invoke("claude_help");
			action.disabled = true;
		} else if (name === "updateCheck") {
			state.update = Object.assign({}, state.update, { state: "checking" });
			render();
			invoke("update_check");
		} else if (name === "updateInstall") {
			state.update = Object.assign({}, state.update, { state: "downloading" });
			render();
			invoke("update_install");
		} else if (name === "repository") {
			invoke("open_repository");
			toast(t("prefs.opened"));
		} else if (name === "welcome") {
			invoke("welcome_open");
			toast(t("prefs.opened"));
		} else if (name === "uninstall") {
			if (state.uninstallArmed) {
				invoke("uninstall");
				return;
			}
			state.uninstallArmed = true;
			render();
			setTimeout(() => {
				state.uninstallArmed = false;
				render();
			}, 4000);
		}
	});

	root.addEventListener("change", (event) => {
		const select = event.target.closest("[data-select]");
		if (select) {
			commit(select.dataset.select, JSON.parse(select.value));
			return;
		}
		const slider = event.target.closest("[data-slider]");
		if (slider) {
			commit(slider.dataset.slider, Number(slider.value));
			return;
		}
		const text = event.target.closest("[data-text]");
		if (text && text.value.trim() !== (state.info[text.dataset.text] || "")) {
			commit(text.dataset.text, text.value);
			return;
		}
		const hex = event.target.closest("[data-hex]");
		if (hex) {
			const value = hex.value.trim().startsWith("#") ? hex.value.trim() : "#" + hex.value.trim();
			if (/^#[0-9a-fA-F]{6}$/.test(value)) {
				commit(hex.dataset.hex, value.toUpperCase());
			} else {
				state.errors[hex.dataset.hex] = { kind: "invalid" };
				state.preview = null;
				render();
				shakeRow(hex.dataset.hex);
			}
		}
	});

	root.addEventListener("input", (event) => {
		if (event.target.id === "search") {
			state.query = event.target.value;
			root.querySelector(".search .clear").hidden = !state.query;
			root.querySelector(".search .kbd").hidden = Boolean(state.query);
			state.preview = null;
			renderNav();
			renderMain();
			root.querySelector(".body").scrollTop = 0;
			return;
		}
		const draft = event.target.closest("[data-draft]");
		if (draft) {
			state[draft.dataset.draft] = draft.value;
			const button = draft.dataset.draft === "pluginFolder" ? document.getElementById("c-pluginFolderLoad") : document.getElementById("c-registryAdd");
			if (button) {
				button.disabled = draft.dataset.draft === "pluginFolder" ? !state.pluginFolder.trim() : !state.registryUrl.trim() || !state.registryKey.trim();
			}
			return;
		}
		const slider = event.target.closest("[data-slider]");
		if (slider) {
			const entry = spec(slider.dataset.slider);
			const value = Number(slider.value);
			slider.style.setProperty("--fill", ((value - entry.kind.min) / (entry.kind.max - entry.kind.min) * 100).toFixed(1) + "%");
			slider.setAttribute("aria-valuetext", duration(value));
			document.getElementById("o-" + entry.key).textContent = duration(value);
			return;
		}
		const hex = event.target.closest("[data-hex]");
		if (hex) {
			const value = hex.value.trim().startsWith("#") ? hex.value.trim() : "#" + hex.value.trim();
			if (/^#[0-9a-fA-F]{6}$/.test(value)) {
				state.preview = { key: hex.dataset.hex, value: value.toUpperCase() };
				hex.parentElement.querySelector("i").style.setProperty("--swatch", value);
				updatePreview();
			}
		}
	});

	root.addEventListener("pointerover", (event) => {
		const option = event.target.closest(".body [data-set]");
		if (!option || !root.querySelector(".preview-block") || !["theme", "accent", "barBackground", "compactMode"].includes(option.dataset.set)) {
			return;
		}
		const value = JSON.parse(option.dataset.value);
		if (!state.preview || state.preview.key !== option.dataset.set || state.preview.value !== value) {
			state.preview = { key: option.dataset.set, value };
			updatePreview();
		}
	});

	root.addEventListener("pointerout", (event) => {
		const option = event.target.closest(".body [data-set]");
		if (option && state.preview && !option.contains(event.relatedTarget) && !(document.activeElement && document.activeElement.dataset && document.activeElement.dataset.hex)) {
			state.preview = null;
			updatePreview();
		}
	});

	root.addEventListener("focusout", (event) => {
		if (!state.recording || !(event.target.closest && event.target.closest("[data-record]"))) {
			return;
		}
		setTimeout(() => {
			const active = document.activeElement;
			if (state.recording && !(active && active.closest && active.closest("[data-record]"))) {
				stopRecording();
				render();
			}
		}, 0);
	});

	document.addEventListener("keydown", (event) => {
		if (state.recording) {
			recordKey(event);
			return;
		}
		const target = event.target;
		const typing = target && (target.tagName === "INPUT" || target.tagName === "SELECT");
		if ((event.ctrlKey || event.metaKey) && !event.altKey && event.key.toLowerCase() === "f") {
			event.preventDefault();
			document.getElementById("search").focus();
			document.getElementById("search").select();
			return;
		}
		if (event.key === "/" && !typing) {
			event.preventDefault();
			document.getElementById("search").focus();
			return;
		}
		if ((event.ctrlKey || event.metaKey) && /^[1-9]$/.test(event.key) && state.schema.sections[Number(event.key) - 1]) {
			event.preventDefault();
			selectSection(state.schema.sections[Number(event.key) - 1], true);
			return;
		}
		if (event.key === "Escape") {
			if (state.query) {
				state.query = "";
				document.getElementById("search").value = "";
				root.querySelector(".search .clear").hidden = true;
				root.querySelector(".search .kbd").hidden = false;
				render();
				document.getElementById("search").focus();
			} else if (state.armed) {
				state.armed = false;
				render();
			}
			return;
		}
		if (target.id === "search" && event.key === "ArrowDown") {
			event.preventDefault();
			const first = root.querySelector(".body button:not([disabled]), .body input, .body select");
			if (first) {
				first.focus();
			}
			return;
		}
		if (target.dataset && target.dataset.section && ["ArrowDown", "ArrowUp", "Home", "End"].includes(event.key)) {
			event.preventDefault();
			const sections = state.schema.sections;
			const index = sections.indexOf(target.dataset.section);
			const next = event.key === "Home" ? 0 : event.key === "End" ? sections.length - 1 : (index + (event.key === "ArrowDown" ? 1 : -1) + sections.length) % sections.length;
			selectSection(sections[next], true);
			return;
		}
		if (target.getAttribute && target.getAttribute("role") === "radio" && ["ArrowRight", "ArrowDown", "ArrowLeft", "ArrowUp"].includes(event.key)) {
			event.preventDefault();
			moveRadio(target, event.key === "ArrowRight" || event.key === "ArrowDown" ? 1 : -1);
			return;
		}
		if (target.dataset && target.dataset.add && event.key === "Enter") {
			event.preventDefault();
			addTerms(target.dataset.add, target);
			return;
		}
		if (target.dataset && target.dataset.text && event.key === "Enter") {
			event.preventDefault();
			target.blur();
			return;
		}
		if (target.dataset && target.dataset.hex && event.key === "Enter") {
			event.preventDefault();
			target.dispatchEvent(new Event("change", { bubbles: true }));
		}
	});

	root.addEventListener("focusout", (event) => {
		const add = event.target.isConnected && event.target.closest && event.target.closest("[data-add]");
		if (add && add.value.trim()) {
			addTerms(add.dataset.add, add);
		}
	});

	window.addEventListener("blur", () => {
		if (state.recording) {
			stopRecording();
			render();
		}
	});

	async function start() {
		if (demo) {
			document.body.classList.add("demo");
			demo.apply(params.get("state"), state);
			document.body.classList.toggle("narrow", Boolean(state.narrow));
			tr = await loadTranslator([params.get("lang"), navigator.language]);
		} else {
			const locale = tauri ? await invoke("locale_info") : null;
			tr = await loadTranslator([locale ? locale.language : navigator.language]);
		}
		document.documentElement.lang = tr.language;
		document.title = t("prefs.window");
		state.schema = await invoke("settings_schema");
		receive(await invoke("settings_info"));
		const [voice, update, claude, health] = await Promise.all([invoke("voice_status"), invoke("update_status"), invoke("claude_status"), invoke("remote_health")]);
		state.voice = voice || state.voice;
		state.update = update || state.update;
		state.claude = claude || state.claude;
		state.remoteHealth = health || state.remoteHealth;
		skeleton();
		if (tauri) {
			tauri.event.listen("halo://settings", (event) => {
				receive(event.payload);
				render();
			});
			tauri.event.listen("halo://language", async (event) => {
				if (state.info) {
					state.info = Object.assign({}, state.info, { locale: event.payload });
				}
				await relocalize();
			});
			tauri.event.listen("halo://voice-install", (event) => voiceEvent(event.payload));
			tauri.event.listen("halo://update", (event) => {
				state.update = event.payload;
				render();
			});
			tauri.event.listen("halo://claude", (event) => {
				state.claude = event.payload;
				render();
			});
			tauri.event.listen("halo://remote-health", (event) => {
				state.remoteHealth = event.payload;
				render();
			});
			tauri.event.listen("settings://goto", (event) => goto(event.payload));
			if (window.matchMedia) {
				window.matchMedia("(prefers-color-scheme: light)").addEventListener("change", () => {
					applyAppearance();
					render();
				});
			}
		}
		goto(params.get("goto"));
		if (!params.get("goto") && !demo) {
			document.getElementById("n-" + state.section).focus();
		}
		window.__ready = true;
		if (tauri) {
			invoke("settings_shown");
		}
	}

	start();
})();