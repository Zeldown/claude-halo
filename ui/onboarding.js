(function () {
	const { Translator, loadTranslator } = window.HaloI18n;
	const tauri = window.__TAURI__ || null;
	const params = new URLSearchParams(location.search);
	const root = document.getElementById("wizard");
	const demo = window.HaloSetupDemo && params.get("state") ? window.HaloSetupDemo : null;
	const NUMBERED = ["claude", "answers", "shortcuts", "game", "system", "review"];
	const ORDER = ["intro"].concat(NUMBERED);
	const NAMES = { claude: "welcome.names.claude", answers: "welcome.names.answers", shortcuts: "welcome.names.shortcuts", game: "welcome.names.game", system: "welcome.names.system", review: "welcome.names.review" };
	const STEP_LABELS = { settings: "welcome.step.settings", backup: "welcome.step.backup", hooks: "welcome.step.hooks", wsl: "welcome.step.wsl", startup: "welcome.step.startup", test: "welcome.step.test" };
	const STEP_ORDER = ["settings", "backup", "hooks", "wsl", "startup", "test"];

	let tr = new Translator("en", {});

	function installCommand() {
		return tr.platform === "windows" ? "irm https://claude.ai/install.ps1 | iex" : "curl -fsSL https://claude.ai/install.sh | bash";
	}
	let languages = [];
	let state = {
		page: "intro",
		info: null,
		checking: true,
		choices: { answers: true, gameFollowOnly: false, gameSound: false, startup: true, wsl: [], language: null, updateMode: "auto", updateChannel: "stable" },
		plan: null,
		diff: -1,
		steps: [],
		applying: false,
		tour: 0,
		copied: false
	};

	const t = (key, values) => tr.t(key, values);
	const escape = (text) => String(text === null || text === undefined ? "" : text).replace(/[&<>"']/g, (character) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", "\"": "&quot;", "'": "&#39;" })[character]);
	const still = () => Boolean(window.HaloMotion && window.HaloMotion.still && window.HaloMotion.still());

	const svg = (body, extra) => "<svg class=\"icon" + (extra || "") + "\" viewBox=\"0 0 16 16\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.5\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\">" + body + "</svg>";
	const ICONS = {
		logo: () => "<svg class=\"logo\" viewBox=\"0 0 16 16\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.1\" aria-hidden=\"true\"><rect x=\"1.75\" y=\"2.75\" width=\"12.5\" height=\"10.5\" rx=\"3\"/><rect x=\"5\" y=\"5\" width=\"6\" height=\"2\" rx=\"1\" fill=\"currentColor\" stroke=\"none\"/></svg>",
		ok: () => svg("<circle cx=\"8\" cy=\"8\" r=\"6.25\"/><path d=\"M5.4 8.2 L7.2 10 L10.6 6.3\"/>", " ok"),
		bad: () => svg("<circle cx=\"8\" cy=\"8\" r=\"6.25\"/><path d=\"M6 6 L10 10 M10 6 L6 10\"/>", " bad"),
		warn: () => svg("<circle cx=\"8\" cy=\"8\" r=\"6.25\"/><path d=\"M8 4.9 V8.6\"/><circle cx=\"8\" cy=\"11\" r=\"0.5\" fill=\"currentColor\"/>", " warn"),
		waiting: () => svg("<circle cx=\"8\" cy=\"8\" r=\"6.25\" stroke-dasharray=\"2 2.6\"/>", " muted"),
		spinner: () => "<svg class=\"icon spin\" viewBox=\"0 0 16 16\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.6\" stroke-linecap=\"round\" aria-hidden=\"true\"><path d=\"M8 4.8 L8 1.8\" stroke-opacity=\"1\"/><path d=\"M5.74 5.74 L3.62 3.62\" stroke-opacity=\"0.89\"/><path d=\"M4.8 8 L1.8 8\" stroke-opacity=\"0.78\"/><path d=\"M5.74 10.26 L3.62 12.38\" stroke-opacity=\"0.67\"/><path d=\"M8 11.2 L8 14.2\" stroke-opacity=\"0.56\"/><path d=\"M10.26 10.26 L12.38 12.38\" stroke-opacity=\"0.45\"/><path d=\"M11.2 8 L14.2 8\" stroke-opacity=\"0.34\"/><path d=\"M10.26 5.74 L12.38 3.62\" stroke-opacity=\"0.23\"/></svg>",
		copy: () => svg("<rect x=\"5\" y=\"5\" width=\"8.5\" height=\"8.5\" rx=\"1.75\"/><path d=\"M11 5 V3.75 C11 3.06 10.44 2.5 9.75 2.5 H3.75 C3.06 2.5 2.5 3.06 2.5 3.75 V9.75 C2.5 10.44 3.06 11 3.75 11 H5\"/>"),
		check: () => svg("<path d=\"M3.5 8.4 L6.5 11.2 L12.5 4.8\"/>"),
		terminal: () => svg("<rect x=\"1.75\" y=\"2.75\" width=\"12.5\" height=\"10.5\" rx=\"2\"/><path d=\"M4.75 6.5 L6.75 8 L4.75 9.5 M8.25 10 H11\"/>"),
		external: () => svg("<path d=\"M9.5 2.75 H13.25 V6.5 M13 3 L7.5 8.5 M11.5 9.5 V12.25 C11.5 12.8 11.05 13.25 10.5 13.25 H3.75 C3.2 13.25 2.75 12.8 2.75 12.25 V5.5 C2.75 4.95 3.2 4.5 3.75 4.5 H6.5\"/>"),
		file: () => svg("<path d=\"M4 1.75 H9.25 L12.5 5 V13.25 C12.5 13.8 12.05 14.25 11.5 14.25 H4 C3.45 14.25 3 13.8 3 13.25 V2.75 C3 2.2 3.45 1.75 4 1.75 Z M9 1.75 V5.25 H12.5\"/>"),
		power: () => svg("<path d=\"M8 2 V7.5 M4.6 4.3 A5 5 0 1 0 11.4 4.3\"/>"),
		search: () => svg("<circle cx=\"7\" cy=\"7\" r=\"4.25\"/><path d=\"M10.25 10.25 L13.5 13.5\"/>"),
		chat: () => svg("<path d=\"M3 3.5 H13 V10.5 H8.6 L5.6 13 V10.5 H3 Z\"/>"),
		folder: () => svg("<path d=\"M2 4.5 C2 3.95 2.45 3.5 3 3.5 H6.2 L7.7 5 H13 C13.55 5 14 5.45 14 6 V12 C14 12.55 13.55 13 13 13 H3 C2.45 13 2 12.55 2 12 Z\"/>"),
		pencil: () => svg("<path d=\"M10.5 2.75 L13.25 5.5 L6 12.75 L2.75 13.25 L3.25 10 Z\"/>"),
		shield: () => svg("<path d=\"M8 1.6 L13.4 3.6 V7.6 C13.4 10.9 11.1 13.3 8 14.4 C4.9 13.3 2.6 10.9 2.6 7.6 V3.6 Z\"/>"),
		lock: () => svg("<rect x=\"3\" y=\"7\" width=\"10\" height=\"7\" rx=\"1.75\"/><path d=\"M5.25 7 V5 C5.25 3.48 6.48 2.25 8 2.25 C9.52 2.25 10.75 3.48 10.75 5 V7\"/>"),
		focus: () => svg("<circle cx=\"8\" cy=\"8\" r=\"2.25\"/><path d=\"M2 5.5 V3 C2 2.45 2.45 2 3 2 H5.5 M10.5 2 H13 C13.55 2 14 2.45 14 3 V5.5 M14 10.5 V13 C14 13.55 13.55 14 13 14 H10.5 M5.5 14 H3 C2.45 14 2 13.55 2 13 V10.5\"/>"),
		undo: () => svg("<path d=\"M4.5 6.5 H10 C11.93 6.5 13.5 8.07 13.5 10 C13.5 11.93 11.93 13.5 10 13.5 H6.5 M6.5 3.5 L3.5 6.5 L6.5 9.5\"/>"),
		hand: () => svg("<path d=\"M5.5 8 V3.5 C5.5 2.95 5.95 2.5 6.5 2.5 C7.05 2.5 7.5 2.95 7.5 3.5 V7.5 M7.5 7 V2.75 C7.5 2.2 7.95 1.75 8.5 1.75 C9.05 1.75 9.5 2.2 9.5 2.75 V7.5 M9.5 7.25 V3.75 C9.5 3.2 9.95 2.75 10.5 2.75 C11.05 2.75 11.5 3.2 11.5 3.75 V9.5 C11.5 12 9.75 14.25 7.5 14.25 C5.75 14.25 4.75 13.25 3.75 11.5 L2.75 9.75 C2.45 9.25 2.65 8.6 3.15 8.35 C3.6 8.15 4.15 8.3 4.45 8.7 L5.5 10\"/>")
	};

	function keys(combo) {
		const names = { Ctrl: t("keys.ctrl"), Alt: t("keys.alt"), Shift: t("keys.shift"), Space: t("keys.space"), Win: t("keys.win") };
		const parts = String(combo || "").split("+").filter(Boolean);
		return "<span class=\"keys\" role=\"img\" aria-label=\"" + escape(parts.map((part) => names[part] || part).join(" + ")) + "\">" + parts.map((part) => "<span class=\"kbd\">" + escape(names[part] || part) + "</span>").join("<span class=\"plus\">+</span>") + "</span>";
	}

	function comboText(combo) {
		const names = { Ctrl: t("keys.ctrl"), Alt: t("keys.alt"), Shift: t("keys.shift"), Space: t("keys.space"), Win: t("keys.win") };
		return String(combo || "").split("+").filter(Boolean).map((part) => names[part] || part).join("+");
	}

	async function invoke(command, args) {
		if (demo) {
			return demo.invoke(command, args, state);
		}
		return tauri ? tauri.core.invoke(command, args) : null;
	}

	function enter() {
		return "<span class=\"kbd\" aria-hidden=\"true\">↵</span>";
	}

	function primary(label, action, disabled) {
		return "<button class=\"btn primary\" data-action=\"" + action + "\" data-primary" + (disabled ? " disabled" : "") + ">" + escape(label) + enter() + "</button>";
	}

	function footer(note, buttons) {
		return "<div class=\"footer\"><span class=\"note\">" + escape(note) + "</span>" + buttons + "</div>";
	}

	function back() {
		return "<button class=\"btn ghost\" data-action=\"back\">" + escape(t("welcome.back")) + "</button>";
	}

	function progress() {
		const index = NUMBERED.indexOf(state.page);
		const segments = NUMBERED.map((_, position) => "<i" + (position <= index ? " class=\"on\"" : "") + "></i>").join("");
		const label = t("welcome.progress", { step: index + 1, total: NUMBERED.length, name: t(NAMES[state.page]) });
		return "<div class=\"progress\" role=\"progressbar\" aria-valuemin=\"1\" aria-valuemax=\"" + NUMBERED.length + "\" aria-valuenow=\"" + (index + 1) + "\" aria-valuetext=\"" + escape(label) + "\"><span class=\"label\">" + escape(label) + "</span><span class=\"segs\" aria-hidden=\"true\">" + segments + "</span></div>";
	}

	function choice(group, value, selected, title, detail, recommended) {
		return "<button class=\"choice\" role=\"radio\" aria-checked=\"" + (selected ? "true" : "false") + "\" tabindex=\"" + (selected ? "0" : "-1") + "\" data-choice=\"" + group + "\" data-value=\"" + escape(JSON.stringify(value)) + "\"><span class=\"radio\" aria-hidden=\"true\"></span><span class=\"body\"><span class=\"t\">" + escape(title) + (recommended ? "<span class=\"tag\">" + escape(t("welcome.recommended")) + "</span>" : "") + "</span><span class=\"d\">" + escape(detail) + "</span></span></button>";
	}

	function toggle(key, on, label) {
		return "<button class=\"switch\" role=\"switch\" aria-checked=\"" + (on ? "true" : "false") + "\" aria-label=\"" + escape(label) + "\" data-toggle=\"" + key + "\"><i></i></button>";
	}

	function segmented(key, options, current, label) {
		return "<span class=\"seg\" role=\"radiogroup\" aria-label=\"" + escape(label) + "\">" + options.map(([value, text]) => "<button role=\"radio\" aria-checked=\"" + (value === current ? "true" : "false") + "\" tabindex=\"" + (value === current ? "0" : "-1") + "\" data-seg=\"" + key + "\" data-value=\"" + escape(JSON.stringify(value)) + "\">" + escape(text) + "</button>").join("") + "</span>";
	}

	function prop(label, control, hint, warn) {
		return "<div class=\"prop\" role=\"group\"><div class=\"prop-label\">" + escape(label) + "</div><div class=\"prop-value\"><div class=\"ctl\">" + control + "</div>" + (hint ? "<div class=\"hint" + (warn ? " warn" : "") + "\">" + escape(hint) + "</div>" : "") + "</div></div>";
	}

	function languageOptions() {
		return [[null, t("locale.system")]].concat(languages.map((language) => [language.code, language.name]));
	}

	function islandPill(text, meta) {
		return "<div class=\"island pill\" aria-hidden=\"true\">" + ICONS.pencil() + "<span class=\"t\">api-server</span><span class=\"m\">" + escape(text) + "</span>" + (meta ? "<span class=\"m\">" + escape(meta) + "</span>" : "") + "</div>";
	}

	function permissionCard(follow) {
		const modifiers = state.info ? state.info.answerModifiers : "Ctrl+Alt";
		const acts = follow
			? "<div class=\"note2\">" + escape(t("welcome.answers.inTerminal")) + "</div><div class=\"acts\"><span class=\"ib\">" + ICONS.terminal() + escape(t("welcome.answers.openTerminal")) + "</span></div>"
			: "<div class=\"acts\"><span class=\"ib primary\">" + escape(t("welcome.answers.allow")) + "<span class=\"k\">1</span></span><span class=\"ib\">" + escape(t("welcome.answers.deny")) + "<span class=\"k\">2</span></span><span class=\"ib\">" + escape(t("welcome.answers.always")) + "<span class=\"k\">3</span></span></div>";
		return "<div class=\"island card amber\" aria-hidden=\"true\" data-modifiers=\"" + escape(modifiers) + "\"><div class=\"head\">" + ICONS.hand() + "<span class=\"lab\">" + escape(t("welcome.answers.permission")) + "</span><span class=\"m\">api-server</span></div><div class=\"q\">" + escape(t("welcome.answers.question")) + "</div><div class=\"code\">npm test -- --watch=false</div>" + acts + "</div>";
	}

	function renderIntro() {
		const shortcut = state.info && state.info.launcherShortcut ? state.info.launcherShortcut : "Alt+Space";
		let html = "<div class=\"page\"><div class=\"hero\">" + ICONS.logo();
		html += "<h1 tabindex=\"-1\">" + escape(t("welcome.intro.title")) + "</h1><p class=\"lead\">" + escape(t("welcome.intro.lead")) + "</p>";
		html += "<div class=\"stage\" aria-hidden=\"true\">" + islandPill(t("welcome.intro.activity"), "2 min") + "<div class=\"wbar\">" + ICONS.search() + "<span class=\"ph\">" + escape(t("welcome.intro.ask")) + "</span>" + keys(shortcut) + "</div></div>";
		html += "<div class=\"facts\"><span>" + ICONS.lock() + escape(t("welcome.intro.local")) + "</span><span>" + ICONS.focus() + escape(t("welcome.intro.focus")) + "</span><span>" + ICONS.undo() + escape(t("welcome.intro.clean")) + "</span></div></div></div>";
		html += "<div class=\"footer\">" + segmented("language", languageOptions(), state.choices.language, t("welcome.intro.language")) + "<span class=\"note\"></span>" + primary(t("welcome.start"), "next") + "</div>";
		return html;
	}

	function checkRow(icon, title, detail, word) {
		return "<div class=\"check\"><span class=\"st\" role=\"img\" aria-label=\"" + escape(word) + "\">" + icon + "</span><span class=\"txt\"><span class=\"l1\" title=\"" + escape(title) + "\">" + escape(title) + "</span><span class=\"l2\" title=\"" + escape(detail) + "\">" + escape(detail) + "</span></span></div>";
	}

	function renderClaude() {
		const info = state.info;
		const claude = info ? info.claude : null;
		const busy = state.checking || !info;
		const pass = (ok) => ok ? [ICONS.ok(), t("welcome.passed")] : [ICONS.bad(), t("welcome.failed")];
		const wait = [ICONS.waiting(), t("welcome.pending")];
		let rows = "";
		if (busy) {
			rows += checkRow(ICONS.spinner(), t("welcome.claude.installed"), t("welcome.claude.checking"), t("welcome.claude.checking"));
			rows += checkRow(wait[0], t("welcome.claude.signedIn"), t("welcome.pending"), wait[1]);
			rows += checkRow(wait[0], t("welcome.claude.settings"), t("welcome.pending"), wait[1]);
			if (tr.platform === "windows") {
				rows += checkRow(wait[0], t("welcome.claude.wsl"), t("welcome.pending"), wait[1]);
			}
		} else {
			const missing = claude.state === "missing";
			const outdated = claude.state === "outdated";
			const [installedIcon, installedWord] = missing ? pass(false) : outdated ? [ICONS.warn(), t("welcome.failed")] : pass(true);
			const installedTitle = missing ? t("welcome.claude.missing") : outdated ? t("welcome.claude.outdated", { version: claude.version || "?" }) : t("welcome.claude.installed");
			const installedDetail = missing ? t("welcome.claude.missingDetail") : outdated ? t("welcome.claude.outdatedDetail") : [claude.path, claude.version].filter(Boolean).join(" · ");
			rows += checkRow(installedIcon, installedTitle, installedDetail, installedWord);
			if (missing) {
				rows += checkRow(wait[0], t("welcome.claude.signedIn"), t("welcome.pending"), wait[1]);
			} else {
				const signed = claude.state !== "signedOut";
				rows += checkRow(pass(signed)[0], t(signed ? "welcome.claude.signedIn" : "welcome.claude.signedOut"), t(signed ? "welcome.claude.signedInDetail" : "welcome.claude.signedOutDetail"), pass(signed)[1]);
			}
			const broken = info.files.find((file) => file.error);
			const first = info.files[0];
			rows += checkRow(broken ? ICONS.warn() : ICONS.ok(), t("welcome.claude.settings"), broken ? t("welcome.claude.unreadable", { path: broken.path }) : t("welcome.claude.readable", { path: first ? first.path : "~/.claude/settings.json" }), broken ? t("welcome.failed") : t("welcome.passed"));
			const wsl = info.wsl || [];
			rows += tr.platform !== "windows" ? "" : checkRow(wsl.length ? ICONS.ok() : ICONS.waiting(), t("welcome.claude.wsl"), wsl.length ? t("welcome.claude.wslFound", { list: wsl.map((install) => install.distro).join(", ") }) : t("welcome.claude.wslNone"), wsl.length ? t("welcome.passed") : t("welcome.pending"));
		}
		let fix = "";
		if (!busy && claude.state === "missing") {
			fix = "<div class=\"fix\"><div class=\"ft\">" + escape(t("welcome.claude.fixMissing")) + "</div><div class=\"fd\">" + escape(t("welcome.claude.fixMissingDetail")) + "</div><div class=\"cmd\"><code>" + escape(installCommand()) + "</code><button class=\"icon-btn\" data-action=\"copy\" title=\"" + escape(t(state.copied ? "welcome.copied" : "welcome.copy")) + "\" aria-label=\"" + escape(t(state.copied ? "welcome.copied" : "welcome.copy")) + "\">" + (state.copied ? ICONS.check() : ICONS.copy()) + "</button></div><div class=\"row\"><button class=\"btn small\" data-action=\"docs\">" + ICONS.external() + escape(t("welcome.claude.guide")) + "</button><button class=\"btn small\" data-action=\"recheck\">" + escape(t("welcome.claude.recheck")) + "</button></div></div>";
		} else if (!busy && claude.state === "signedOut") {
			fix = "<div class=\"fix\"><div class=\"ft\">" + escape(t("welcome.claude.fixSignIn")) + "</div><div class=\"fd\">" + escape(t("welcome.claude.fixSignInDetail")) + "</div><div class=\"row\"><button class=\"btn small\" data-action=\"signIn\">" + ICONS.terminal() + escape(t("welcome.claude.openTerminal")) + "</button><button class=\"btn small\" data-action=\"recheck\">" + escape(t("welcome.claude.recheck")) + "</button></div></div>";
		} else if (!busy && claude.state === "outdated") {
			fix = "<div class=\"fix\"><div class=\"ft\">" + escape(t("welcome.claude.fixUpdate")) + "</div><div class=\"fd\">" + escape(t("welcome.claude.fixUpdateDetail")) + "</div><div class=\"row\"><button class=\"btn small\" data-action=\"update\">" + ICONS.terminal() + escape(t("welcome.claude.update")) + "</button><button class=\"btn small\" data-action=\"recheck\">" + escape(t("welcome.claude.recheck")) + "</button></div></div>";
		}
		const ready = !busy && claude.state === "ready";
		let html = "<div class=\"page\">" + progress() + "<div class=\"cols\"><div class=\"left wide\"><h1 tabindex=\"-1\">" + escape(t("welcome.claude.title")) + "</h1><p class=\"lead\">" + escape(t("welcome.claude.lead")) + "</p>";
		html += "<div class=\"checks\" aria-live=\"polite\">" + rows + "</div>" + fix + "</div></div></div>";
		return html + footer(t("welcome.note"), back() + primary(t("welcome.next"), "next", !ready));
	}

	function renderAnswers() {
		const on = state.choices.answers;
		let html = "<div class=\"page\">" + progress() + "<div class=\"cols\"><div class=\"left\"><h1 tabindex=\"-1\">" + escape(t("welcome.answers.title")) + "</h1><p class=\"lead\">" + escape(t("welcome.answers.lead")) + "</p>";
		html += "<div class=\"stack\" role=\"radiogroup\" aria-label=\"" + escape(t("welcome.answers.title")) + "\">" + choice("answers", true, on, t("welcome.answers.island"), t("welcome.answers.islandDetail"), true) + choice("answers", false, !on, t("welcome.answers.follow"), t("welcome.answers.followDetail")) + "</div>";
		html += "<p class=\"note-text\">" + escape(t("welcome.answers.note")) + "</p></div>";
		html += "<div class=\"right\"><div class=\"preview\" aria-hidden=\"true\">" + permissionCard(!on) + "<div class=\"cap\">" + escape(t(on ? "welcome.answers.previewIsland" : "welcome.answers.previewFollow")) + "</div></div></div></div></div>";
		return html + footer(t("welcome.note"), back() + primary(t("welcome.next"), "next"));
	}

	function renderShortcuts() {
		const info = state.info || {};
		const used = info.launcherShortcut || "";
		const wanted = info.launcherWanted || "Alt+Space";
		const taken = used !== wanted;
		const barHint = info.wayland ? t("welcome.shortcuts.wayland") : !used ? t("welcome.shortcuts.none") : taken ? t("welcome.shortcuts.taken", { wanted: comboText(wanted), used: comboText(used) }) : t("welcome.shortcuts.barHint");
		const modifiers = info.answerModifiers || "Ctrl+Alt";
		let html = "<div class=\"page\">" + progress() + "<div class=\"cols\"><div class=\"left\"><h1 tabindex=\"-1\">" + escape(t("welcome.shortcuts.title")) + "</h1><p class=\"lead\">" + escape(t("welcome.shortcuts.lead")) + "</p><div class=\"grid stk\">";
		html += prop(t("welcome.shortcuts.bar"), used ? keys(used) : keys(wanted), barHint, taken);
		html += prop(t("welcome.shortcuts.pin"), keys(info.pinShortcut || "Ctrl+Alt+Space"), t("welcome.shortcuts.pinHint"));
		html += prop(t("welcome.shortcuts.answerKeys"), keys(modifiers + "+1…9"), t("welcome.shortcuts.answerKeysHint"));
		html += "</div></div><div class=\"right\"><div class=\"preview\" aria-hidden=\"true\"><div class=\"minibar\"><div class=\"in\">" + ICONS.search() + "<span>" + escape(t("welcome.intro.ask")) + "</span></div>";
		html += "<div class=\"it sel\">" + ICONS.chat() + "<span class=\"grow\">" + escape(t("welcome.shortcuts.ask")) + "</span><span class=\"m2\">↵</span></div><div class=\"it\">" + ICONS.terminal() + "<span class=\"grow\">" + escape(t("welcome.shortcuts.task")) + "</span><span class=\"m2\">Tab</span></div><div class=\"it\">" + ICONS.folder() + "<span class=\"grow\">api-server</span><span class=\"m2\">" + escape(t("welcome.shortcuts.session")) + "</span></div></div>";
		html += "<div class=\"keyshow\">" + (used || wanted).split("+").map((part) => "<span class=\"kbd\">" + escape(comboText(part)) + "</span>").join("") + "</div><div class=\"cap\">" + escape(t("welcome.shortcuts.preview")) + "</div></div></div></div></div>";
		return html + footer(t("welcome.note"), back() + primary(t("welcome.next"), "next"));
	}

	function renderGame() {
		const modifiers = comboText(state.info ? state.info.answerModifiers : "Ctrl+Alt");
		const small = !state.choices.gameFollowOnly;
		let html = "<div class=\"page\">" + progress() + "<div class=\"cols\"><div class=\"left\"><h1 tabindex=\"-1\">" + escape(t("welcome.game.title")) + "</h1><p class=\"lead\">" + escape(t("welcome.game.lead")) + "</p>";
		html += "<div class=\"stack\" role=\"radiogroup\" aria-label=\"" + escape(t("welcome.game.title")) + "\">" + choice("gameFollowOnly", false, small, t("welcome.game.small"), t("welcome.game.smallDetail", { keys: modifiers }), true) + choice("gameFollowOnly", true, !small, t("welcome.game.essential"), t("welcome.game.essentialDetail")) + "</div>";
		html += "<div class=\"grid stk\">" + prop(t("welcome.game.sound"), toggle("gameSound", state.choices.gameSound, t("welcome.game.sound")), t("welcome.game.soundHint")) + "</div></div>";
		html += "<div class=\"right\"><div class=\"preview\" aria-hidden=\"true\"><div class=\"game\"><i class=\"sky\"></i><i class=\"hill\"></i><i class=\"hill b\"></i><i class=\"ground\"></i></div>";
		html += small ? "<div class=\"island mini amber\">" + ICONS.hand() + "<span class=\"t\">" + escape(t("welcome.game.pill", { keys: modifiers })) + "</span></div>" : "";
		html += "<div class=\"cap\">" + escape(t("welcome.game.preview")) + "</div></div></div></div></div>";
		return html + footer(t("welcome.note"), back() + primary(t("welcome.next"), "next"));
	}

	function renderSystem() {
		const choices = state.choices;
		const wsl = state.info ? state.info.wsl || [] : [];
		let html = "<div class=\"page\">" + progress() + "<div class=\"cols\"><div class=\"left wide\"><h1 tabindex=\"-1\">" + escape(t("welcome.system.title")) + "</h1><p class=\"lead\">" + escape(t("welcome.system.lead")) + "</p><div class=\"grid\">";
		html += prop(t("welcome.system.startup"), toggle("startup", choices.startup, t("welcome.system.startup")), t("welcome.system.startupHint"));
		html += prop(t("welcome.system.language"), segmented("language", languageOptions(), choices.language, t("welcome.system.language")), t("welcome.system.languageHint"));
		html += prop(t("welcome.system.updates"), segmented("updateMode", [["auto", t("welcome.system.updatesAuto")], ["manual", t("welcome.system.updatesManual")]], choices.updateMode, t("welcome.system.updates")), t(choices.updateMode === "manual" ? "welcome.system.updatesManualHint" : "welcome.system.updatesAutoHint"));
		html += prop(t("welcome.system.channel"), segmented("updateChannel", [["stable", t("welcome.system.stable")], ["beta", t("welcome.system.beta")]], choices.updateChannel, t("welcome.system.channel")), t("welcome.system.channelHint"));
		const distros = wsl.length ? wsl.map((install) => "<span class=\"distro\">" + toggle("wsl:" + install.distro, choices.wsl.includes(install.distro), install.distro) + "<span>" + escape(install.distro) + "</span></span>").join("") : "<span class=\"distro muted\">" + escape(t("welcome.system.wslNone")) + "</span>";
		if (tr.platform === "windows") {
			html += prop(t("welcome.system.wsl"), distros, wsl.length ? t("welcome.system.wslHint") : "");
		}
		html += "</div></div></div></div>";
		return html + footer(t("welcome.note"), back() + primary(t("welcome.next"), "next"));
	}

	function diffLines(lines) {
		return "<div class=\"diff\">" + lines.map((line) => "<div class=\"dl " + line.kind + "\"><span class=\"ln\">" + (line.number || "") + "</span><span class=\"sg\">" + (line.kind === "add" ? "+" : line.kind === "del" ? "−" : line.kind === "gap" ? "⋯" : "") + "</span><span>" + escape(line.text) + "</span></div>").join("") + "</div>";
	}

	function renderReview() {
		const plan = state.plan;
		let body;
		if (!plan) {
			body = "<div class=\"checks\">" + checkRow(ICONS.spinner(), t("welcome.review.title"), t("welcome.claude.checking"), t("welcome.claude.checking")) + "</div>";
		} else {
			const files = plan.filter((file) => file.error || file.added || file.removed);
			body = files.length ? "<div class=\"files\">" + files.map((file, index) => {
				const startup = file.kind === "startup";
				const summary = file.error ? t("welcome.review.broken", { error: file.error }) : startup ? t(file.added ? "welcome.review.startupOn" : "welcome.review.startupOff") : file.wsl ? t("welcome.review.wslHooks") : t("welcome.review.hooks");
				const open = state.diff === index;
				const counts = file.error ? "" : "<span class=\"cnt\"><span class=\"ok\">+" + file.added + "</span><span class=\"bad\">−" + file.removed + "</span></span>";
				const toggleButton = file.lines && file.lines.length ? "<button class=\"btn small ghost toggle\" data-diff=\"" + index + "\" aria-expanded=\"" + open + "\">" + escape(t(open ? "welcome.review.hideDiff" : "welcome.review.showDiff")) + "</button>" : "";
				return "<div class=\"file\"><div class=\"fh\">" + (startup ? ICONS.power() : ICONS.file()) + "<span class=\"fn\"><span class=\"p\" title=\"" + escape(file.path) + "\">" + escape(file.path) + "</span><span class=\"s" + (file.error ? " bad" : "") + "\" title=\"" + escape(summary) + "\">" + escape(summary) + "</span></span>" + counts + toggleButton + "</div>" + (open ? diffLines(file.lines) : "") + "</div>";
			}).join("") + "</div>" : "<div class=\"empty\">" + escape(t("welcome.review.nothing")) + "</div>";
		}
		let html = "<div class=\"page\">" + progress() + "<div class=\"cols\"><div class=\"left wide\"><h1 tabindex=\"-1\">" + escape(t("welcome.review.title")) + "</h1><p class=\"lead\">" + escape(t("welcome.review.lead")) + "</p>" + body + "</div></div></div>";
		return html + footer(t("welcome.review.note"), back() + primary(t("welcome.install"), "apply", !plan));
	}

	function stepDetail(step) {
		if (!step.ok) {
			return "<span class=\"r bad\">" + escape(t("welcome.failed")) + "</span>";
		}
		const text = step.id === "settings" ? t("welcome.detail.saved") : step.id === "backup" || step.id === "hooks" ? t("welcome.detail.files", { count: step.count }) : step.id === "wsl" ? step.detail || "" : step.id === "startup" ? t(step.count ? "welcome.detail.on" : "welcome.detail.off") : t("welcome.detail.received", { count: step.count });
		return "<span class=\"r\">" + escape(text) + "</span>";
	}

	function stepsList() {
		const ids = STEP_ORDER.filter((id) => id !== "wsl" || state.choices.wsl.length || state.steps.some((step) => step.id === "wsl"));
		return "<div class=\"steps-list\" aria-live=\"polite\">" + ids.map((id, index) => {
			const step = state.steps.find((entry) => entry.id === id);
			const running = !step && state.applying && index === state.steps.length;
			const icon = step ? (step.ok ? ICONS.ok() : ICONS.bad()) : running ? ICONS.spinner() : ICONS.waiting();
			const word = step ? t(step.ok ? "welcome.passed" : "welcome.failed") : t("welcome.pending");
			return "<div class=\"s" + (step ? "" : " waiting") + "\"><span class=\"st\" role=\"img\" aria-label=\"" + escape(word) + "\">" + icon + "</span><span class=\"l\">" + escape(t(STEP_LABELS[id])) + "</span>" + (step ? stepDetail(step) : "") + "</div>";
		}).join("") + "</div>";
	}

	function renderApplying() {
		let html = "<div class=\"page\"><div class=\"hero\">" + ICONS.logo() + "<h1 tabindex=\"-1\">" + escape(t("welcome.applying.title")) + "</h1><p class=\"lead\">" + escape(t("welcome.applying.lead")) + "</p>" + stepsList() + "</div></div>";
		return html + footer("", "");
	}

	function renderDone() {
		const failed = state.steps.filter((step) => !step.ok);
		const problem = failed.map((step) => step.detail).filter(Boolean).join(" · ");
		let html = "<div class=\"page\"><div class=\"hero\">" + (failed.length ? ICONS.warn().replace("icon warn", "badge-ok bad") : ICONS.ok().replace("icon ok", "badge-ok"));
		html += "<h1 tabindex=\"-1\">" + escape(t(failed.length ? "welcome.done.failedTitle" : "welcome.done.title")) + "</h1><p class=\"lead\">" + escape(t(failed.length ? "welcome.done.failedLead" : "welcome.done.lead")) + "</p>" + stepsList() + (problem ? "<p class=\"problem\">" + escape(problem) + "</p>" : "") + "</div></div>";
		return html + footer(t("welcome.done.note"), "<button class=\"btn ghost\" data-action=\"finish\">" + escape(t("welcome.close")) + "</button>" + primary(t("welcome.done.tour"), "tour"));
	}

	function renderTour() {
		const info = state.info || {};
		const modifiers = comboText(info.answerModifiers || "Ctrl+Alt");
		const shortcut = comboText(info.launcherShortcut || info.launcherWanted || "Alt+Space");
		const pages = [
			[t("welcome.tour.islandTitle"), t("welcome.tour.islandText"), "<div class=\"island card\" style=\"top: 24px;\"><div class=\"head\">" + ICONS.pencil() + "<span class=\"t\">api-server</span><span class=\"m\">" + escape(t("welcome.intro.activity")) + "</span></div><div class=\"agents\"><span class=\"agent\"><i class=\"dot\"></i>Explore · src/routes</span><span class=\"agent\"><i class=\"dot\"></i>Test runner</span></div><div class=\"gauge\"><i></i></div></div>"],
			[t("welcome.tour.permissionTitle"), t("welcome.tour.permissionText", { keys: modifiers }), permissionCard(false)],
			[t("welcome.tour.barTitle"), t("welcome.tour.barText", { shortcut }), "<div class=\"minibar\"><div class=\"in\">" + ICONS.search() + "<span>" + escape(t("welcome.intro.ask")) + "</span></div><div class=\"it sel\">" + ICONS.chat() + "<span class=\"grow\">" + escape(t("welcome.shortcuts.ask")) + "</span><span class=\"m2\">↵</span></div><div class=\"it\">" + ICONS.terminal() + "<span class=\"grow\">" + escape(t("welcome.shortcuts.task")) + "</span><span class=\"m2\">Tab</span></div><div class=\"it\">" + ICONS.folder() + "<span class=\"grow\">api-server</span><span class=\"m2\">" + escape(t("welcome.shortcuts.session")) + "</span></div></div>"]
		];
		const [title, text, preview] = pages[state.tour];
		const last = state.tour === pages.length - 1;
		let html = "<div class=\"page\"><div class=\"cols\"><div class=\"left\"><div class=\"coach\"><div class=\"cn\">" + escape(t("welcome.tour.count", { step: state.tour + 1, total: pages.length })) + "</div><h1 class=\"ct\" tabindex=\"-1\">" + escape(title) + "</h1><p class=\"cd\">" + escape(text) + "</p><div class=\"dots\" aria-hidden=\"true\">" + pages.map((_, index) => "<i" + (index === state.tour ? " class=\"on\"" : "") + "></i>").join("") + "</div></div></div>";
		html += "<div class=\"right\"><div class=\"preview\" aria-hidden=\"true\">" + preview + "</div></div></div></div>";
		const buttons = (state.tour > 0 ? back() : "") + (last ? "<button class=\"btn ghost\" data-action=\"finish\">" + escape(t("welcome.tour.finish")) + "</button>" + primary(t("welcome.tour.openBar"), "openBar") : primary(t("welcome.tour.next"), "tourNext"));
		return html + footer(t("welcome.done.note"), buttons);
	}

	const RENDERERS = { intro: renderIntro, claude: renderClaude, answers: renderAnswers, shortcuts: renderShortcuts, game: renderGame, system: renderSystem, review: renderReview, applying: renderApplying, done: renderDone, tour: renderTour };

	function render(moved) {
		const active = document.activeElement;
		const focusKey = active && root.contains(active) ? [active.dataset.action, active.dataset.choice, active.dataset.seg, active.dataset.toggle, active.dataset.diff, active.dataset.value].join("|") : null;
		root.innerHTML = RENDERERS[state.page]();
		document.title = t("welcome.window");
		root.setAttribute("aria-label", t("welcome.window"));
		if (moved) {
			const heading = root.querySelector("h1");
			if (heading) {
				heading.focus({ preventScroll: true });
			}
			const page = root.querySelector(".page");
			if (page && !still() && typeof page.animate === "function") {
				page.animate([{ opacity: 0, transform: "translateX(" + (moved > 0 ? 12 : -12) + "px)" }, { opacity: 1, transform: "none" }], { duration: 200, easing: "cubic-bezier(0.2, 0.8, 0.2, 1)" });
			}
		} else if (focusKey) {
			const match = [...root.querySelectorAll("button")].find((button) => [button.dataset.action, button.dataset.choice, button.dataset.seg, button.dataset.toggle, button.dataset.diff, button.dataset.value].join("|") === focusKey);
			if (match) {
				match.focus({ preventScroll: true });
			}
		}
	}

	async function refresh() {
		state.checking = true;
		if (state.page === "claude") {
			render();
		}
		const info = await invoke("welcome_state");
		state.checking = false;
		if (info) {
			const first = !state.info;
			state.info = info;
			if (first) {
				state.choices.wsl = (info.wsl || []).map((install) => install.distro);
			}
		}
		if (["claude", "shortcuts", "intro"].includes(state.page)) {
			render();
		}
	}

	async function plan() {
		state.plan = null;
		state.diff = -1;
		render();
		state.plan = (await invoke("welcome_plan", { choices: state.choices })) || [];
		if (state.page === "review") {
			render();
		}
	}

	function go(page) {
		const before = ORDER.indexOf(state.page);
		const after = ORDER.indexOf(page);
		state.page = page;
		render(after >= before ? 1 : -1);
		if (page === "claude" && after > before) {
			refresh();
		}
		if (page === "review") {
			plan();
		}
	}

	async function apply() {
		state.steps = [];
		state.applying = true;
		state.page = "applying";
		render(1);
		const steps = (await invoke("welcome_apply", { choices: state.choices })) || [];
		state.steps = steps;
		state.applying = false;
		state.page = "done";
		render(1);
	}

	async function setLanguage(language) {
		state.choices.language = language;
		tr = await loadTranslator([language, navigator.language].filter(Boolean));
		document.documentElement.lang = tr.language;
		render();
	}

	async function act(action) {
		switch (action) {
			case "next": {
				const index = ORDER.indexOf(state.page);
				if (index >= 0 && index < ORDER.length - 1) {
					go(ORDER[index + 1]);
				}
				break;
			}
			case "back": {
				if (state.page === "tour" && state.tour > 0) {
					state.tour -= 1;
					render(-1);
					break;
				}
				const index = ORDER.indexOf(state.page);
				if (index > 0) {
					go(ORDER[index - 1]);
				}
				break;
			}
			case "apply":
				apply();
				break;
			case "tour":
				state.tour = 0;
				state.page = "tour";
				render(1);
				break;
			case "tourNext":
				state.tour += 1;
				render(1);
				break;
			case "finish":
				invoke("welcome_finish", { openBar: false });
				break;
			case "openBar":
				invoke("welcome_finish", { openBar: true });
				break;
			case "recheck":
				refresh();
				break;
			case "copy":
				try {
					await navigator.clipboard.writeText(installCommand());
				} catch {
					return;
				}
				state.copied = true;
				render();
				setTimeout(() => {
					state.copied = false;
					if (state.page === "claude") {
						render();
					}
				}, 1600);
				break;
			case "docs":
			case "signIn":
			case "update":
				invoke("welcome_claude", { action });
				break;
			default:
				break;
		}
	}

	root.addEventListener("click", (event) => {
		const target = event.target.closest("button");
		if (!target || target.disabled) {
			return;
		}
		if (target.dataset.action) {
			act(target.dataset.action);
		} else if (target.dataset.choice) {
			state.choices[target.dataset.choice] = JSON.parse(target.dataset.value);
			render();
		} else if (target.dataset.seg) {
			const value = JSON.parse(target.dataset.value);
			if (target.dataset.seg === "language") {
				setLanguage(value);
			} else {
				state.choices[target.dataset.seg] = value;
				render();
			}
		} else if (target.dataset.toggle) {
			const key = target.dataset.toggle;
			if (key.startsWith("wsl:")) {
				const distro = key.slice(4);
				state.choices.wsl = state.choices.wsl.includes(distro) ? state.choices.wsl.filter((entry) => entry !== distro) : state.choices.wsl.concat(distro);
			} else {
				state.choices[key] = !state.choices[key];
			}
			render();
		} else if (target.dataset.diff) {
			const index = Number(target.dataset.diff);
			state.diff = state.diff === index ? -1 : index;
			render();
		}
	});

	document.addEventListener("keydown", (event) => {
		const target = document.activeElement;
		if (event.key === "Escape") {
			if (["claude", "answers", "shortcuts", "game", "system", "review", "tour"].includes(state.page)) {
				event.preventDefault();
				act("back");
			}
			return;
		}
		if (["ArrowDown", "ArrowUp", "ArrowLeft", "ArrowRight"].includes(event.key) && target && target.getAttribute("role") === "radio") {
			const group = [...target.parentElement.querySelectorAll("[role=radio]")];
			const index = group.indexOf(target);
			const step = event.key === "ArrowDown" || event.key === "ArrowRight" ? 1 : -1;
			const next = group[(index + step + group.length) % group.length];
			event.preventDefault();
			next.click();
			const key = [next.dataset.choice, next.dataset.seg, next.dataset.value].join("|");
			requestAnimationFrame(() => {
				const again = [...root.querySelectorAll("[role=radio]")].find((button) => [button.dataset.choice, button.dataset.seg, button.dataset.value].join("|") === key);
				if (again) {
					again.focus();
				}
			});
			return;
		}
		if (event.key === "Enter" && !(target && target.tagName === "BUTTON" && !target.hasAttribute("data-primary"))) {
			const main = root.querySelector("[data-primary]");
			if (main && !main.disabled) {
				event.preventDefault();
				main.click();
			}
		}
	});

	function stepDone(step) {
		if (state.page === "applying" && !state.steps.some((entry) => entry.id === step.id)) {
			state.steps = state.steps.concat(step);
			render();
		}
	}

	window.addEventListener("halo-welcome-step", (event) => stepDone(event.detail));

	window.addEventListener("focus", () => {
		if (state.page === "claude" && !demo) {
			refresh();
		}
	});

	async function start() {
		const forced = params.get("theme");
		if (forced) {
			document.documentElement.dataset.theme = forced;
		}
		if (demo) {
			document.body.classList.add("demo");
			tr = await loadTranslator([params.get("lang"), navigator.language]);
			languages = demo.languages;
			demo.apply(params.get("state"), state);
			document.documentElement.lang = tr.language;
			render();
			window.__ready = true;
			return;
		}
		if (tauri) {
			tauri.event.listen("welcome://step", (event) => stepDone(event.payload));
		}
		const info = tauri ? await tauri.core.invoke("locale_info") : null;
		languages = info ? info.languages || [] : [];
		state.choices.language = info ? info.setting || null : null;
		tr = await loadTranslator([info ? info.language : navigator.language]);
		document.documentElement.lang = tr.language;
		render();
		window.__ready = true;
		refresh();
	}

	start();
})();