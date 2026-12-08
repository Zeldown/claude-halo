(function () {
	const TAU = Math.PI * 2;
	const { SIZES, deriveMode, alertKey, modeKey } = window.HaloMode;
	const { Translator, loadTranslator, resolveLanguage } = window.HaloI18n;
	const tauri = window.__TAURI__;
	const params = new URLSearchParams(location.search);

	class Spring {
		constructor(value, response, damping) {
			this.value = value;
			this.target = value;
			this.velocity = 0;
			this.tune(response, damping);
		}
		tune(response, damping) {
			this.stiffness = Math.pow(TAU / response, 2);
			this.friction = 4 * Math.PI * damping / response;
		}
		step(dt) {
			const steps = Math.max(1, Math.ceil(dt / 0.002));
			const h = dt / steps;
			for (let i = 0; i < steps; i++) {
				const force = -this.stiffness * (this.value - this.target) - this.friction * this.velocity;
				this.velocity += force * h;
				this.value += this.velocity * h;
			}
		}
		snap() {
			this.value = this.target;
			this.velocity = 0;
		}
		settled(epsilon) {
			return Math.abs(this.value - this.target) < epsilon && Math.abs(this.velocity) < epsilon * 10;
		}
	}

	const island = document.getElementById("island");
	const bubble = document.getElementById("bubble");
	const caption = document.getElementById("caption");

	const width = new Spring(SIZES.hidden.w, 0.42, 0.86);
	const height = new Spring(SIZES.hidden.h, 0.42, 0.86);
	const radius = new Spring(SIZES.hidden.r, 0.42, 1);
	const presence = new Spring(0, 0.4, 1);
	const bubbleShow = new Spring(0, 0.38, 0.78);
	const springs = [width, height, radius, presence, bubbleShow];

	const ui = { surface: "hidden", hover: false, pinned: false, dismissed: [], dismissedAlerts: loadQuotaDismissed(), dismissedItems: [], selections: {}, voice: null, read: null, remote: {}, remoteConfirm: null, remoteHealth: "unchecked" };
	const QUOTA_ALERT_MS = 6000;
	const quotaTimers = new Map();
	let snapshot = null;
	let mode = { name: "hidden" };
	let currentKey = "hidden";
	let layers = [];
	let virtualNow = null;
	let clockOffset = 0;
	let animating = false;
	let last = 0;
	let hoverTimer = 0;
	let ticker = 0;
	let reportedBox = "";
	let tr = new Translator("en", {});
	let languages = [];
	let uninstallArmed = false;
	let languageSetting = null;
	let settingsInfo = null;

	function t(key, params) {
		return tr.t(key, params);
	}

	function nowMs() {
		return virtualNow !== null ? virtualNow : Date.now() + clockOffset;
	}

	function escape(text) {
		return String(text === null || text === undefined ? "" : text).replace(/[&<>"']/g, (character) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", "\"": "&quot;", "'": "&#39;" })[character]);
	}

	const TREE_TOP = 44;
	const TREE_ROW = 24;
	const TREE_LEFT = 24;
	const TREE_INDENT = 24;
	const TREE_RADIUS = 4;
	const treeShapes = new Map();

	const ICONS = {
		spinner: (small) => "<svg class=\"icon" + (small ? " small" : "") + " spin\" viewBox=\"0 0 16 16\" fill=\"none\" stroke=\"#EDEEF0\" stroke-width=\"1.6\" stroke-linecap=\"round\"><path d=\"M8.00 4.80 L8.00 1.80\" stroke-opacity=\"1.0\"/><path d=\"M5.74 5.74 L3.62 3.62\" stroke-opacity=\"0.89\"/><path d=\"M4.80 8.00 L1.80 8.00\" stroke-opacity=\"0.78\"/><path d=\"M5.74 10.26 L3.62 12.38\" stroke-opacity=\"0.67\"/><path d=\"M8.00 11.20 L8.00 14.20\" stroke-opacity=\"0.56\"/><path d=\"M10.26 10.26 L12.38 12.38\" stroke-opacity=\"0.45\"/><path d=\"M11.20 8.00 L14.20 8.00\" stroke-opacity=\"0.34\"/><path d=\"M10.26 5.74 L12.38 3.62\" stroke-opacity=\"0.23\"/></svg>",
		check: (small) => "<svg class=\"icon" + (small ? " small" : "") + "\" viewBox=\"0 0 16 16\"><circle cx=\"8\" cy=\"8\" r=\"7\" fill=\"#4CB782\"/><path d=\"M5 8.2 L7.1 10.2 L11 6\" fill=\"none\" stroke=\"#000\" stroke-width=\"1.6\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/></svg>",
		question: (small) => "<svg class=\"icon" + (small ? " small" : "") + "\" viewBox=\"0 0 16 16\"><circle cx=\"8\" cy=\"8\" r=\"6.25\" fill=\"none\" stroke=\"#7C86F2\" stroke-width=\"1.5\"/><path d=\"M6.3 6.4 C6.3 5.4 7.1 4.8 8 4.8 C8.9 4.8 9.7 5.4 9.7 6.3 C9.7 7.4 8 7.5 8 8.8\" fill=\"none\" stroke=\"#7C86F2\" stroke-width=\"1.5\" stroke-linecap=\"round\"/><circle cx=\"8\" cy=\"11\" r=\"0.95\" fill=\"#7C86F2\"/></svg>",
		shield: (small) => "<svg class=\"icon" + (small ? " small" : "") + "\" viewBox=\"0 0 16 16\"><path d=\"M8 1.6 L13.4 3.6 V7.6 C13.4 10.9 11.1 13.3 8 14.4 C4.9 13.3 2.6 10.9 2.6 7.6 V3.6 Z\" fill=\"none\" stroke=\"#F2B84B\" stroke-width=\"1.5\" stroke-linejoin=\"round\"/><path d=\"M8 5.4 V8.6\" stroke=\"#F2B84B\" stroke-width=\"1.5\" stroke-linecap=\"round\"/><circle cx=\"8\" cy=\"10.9\" r=\"0.9\" fill=\"#F2B84B\"/></svg>",
		chat: (small) => "<svg class=\"icon" + (small ? " small" : "") + "\" viewBox=\"0 0 16 16\"><path d=\"M3 3.5 H13 V10.5 H8.6 L5.6 13 V10.5 H3 Z\" fill=\"none\" stroke=\"#F2B84B\" stroke-width=\"1.5\" stroke-linejoin=\"round\"/></svg>",
		plan: (small) => "<svg class=\"icon" + (small ? " small" : "") + "\" viewBox=\"0 0 16 16\"><rect x=\"3\" y=\"2.75\" width=\"10\" height=\"11\" rx=\"2\" fill=\"none\" stroke=\"#F2B84B\" stroke-width=\"1.5\"/><path d=\"M5.75 6.5 H10.25 M5.75 9.5 H9\" stroke=\"#F2B84B\" stroke-width=\"1.5\" stroke-linecap=\"round\"/></svg>",
		warn: (small) => "<svg class=\"icon" + (small ? " small" : "") + "\" viewBox=\"0 0 16 16\"><path d=\"M8 2 L14.5 13.5 H1.5 Z\" fill=\"none\" stroke=\"#EB5757\" stroke-width=\"1.5\" stroke-linejoin=\"round\"/><path d=\"M8 6.4 V9.4\" stroke=\"#EB5757\" stroke-width=\"1.5\" stroke-linecap=\"round\"/><circle cx=\"8\" cy=\"11.5\" r=\"0.9\" fill=\"#EB5757\"/></svg>",
		remote: () => "<svg class=\"icon\" viewBox=\"0 0 16 16\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.4\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><rect x=\"4.75\" y=\"1.75\" width=\"6.5\" height=\"12.5\" rx=\"1.6\"/><path d=\"M7.1 11.9 H8.9\"/></svg>",
		speaker: () => "<svg class=\"icon\" viewBox=\"0 0 16 16\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.4\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><path d=\"M2.5 6 H5 L8.5 3 V13 L5 10 H2.5 Z\"/><path d=\"M11 5.5 C11.9 6.4 11.9 9.6 11 10.5 M12.9 3.8 C14.7 5.8 14.7 10.2 12.9 12.2\"/></svg>",
		stop: () => "<svg class=\"icon\" viewBox=\"0 0 16 16\"><rect x=\"4.5\" y=\"4.5\" width=\"7\" height=\"7\" rx=\"1.5\" fill=\"currentColor\"/></svg>",
		mic: (live) => "<svg class=\"icon" + (live ? " live" : "") + "\" viewBox=\"0 0 16 16\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.4\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><rect x=\"5.75\" y=\"1.75\" width=\"4.5\" height=\"8\" rx=\"2.25\"" + (live ? " fill=\"currentColor\"" : "") + "/><path d=\"M3.5 7.5 C3.5 10 5.5 12 8 12 C10.5 12 12.5 10 12.5 7.5 M8 12 V14.25\"/></svg>",
		pin: () => "<svg class=\"icon\" viewBox=\"0 0 16 16\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.4\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><path d=\"M10.2 2.2 L13.8 5.8 L12.6 6.6 L10.4 8.8 L10.6 11.4 L9.6 12.4 L3.6 6.4 L4.6 5.4 L7.2 5.6 L9.4 3.4 Z\"/><path d=\"M6.6 9.4 L2.6 13.4\"/></svg>",
		gear: () => "<svg class=\"icon\" viewBox=\"0 0 16 16\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.4\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><circle cx=\"8\" cy=\"8\" r=\"2.1\"/><path d=\"M8 1.8 V3.4 M8 12.6 V14.2 M1.8 8 H3.4 M12.6 8 H14.2 M3.6 3.6 L4.75 4.75 M11.25 11.25 L12.4 12.4 M3.6 12.4 L4.75 11.25 M11.25 4.75 L12.4 3.6\"/><circle cx=\"8\" cy=\"8\" r=\"4.6\"/></svg>",
		back: () => "<svg class=\"icon\" viewBox=\"0 0 16 16\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.5\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><path d=\"M10 3.5 L5.5 8 L10 12.5\"/></svg>",
		close: () => "<svg class=\"icon\" viewBox=\"0 0 16 16\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.5\" stroke-linecap=\"round\"><path d=\"M4.5 4.5 L11.5 11.5 M11.5 4.5 L4.5 11.5\"/></svg>",
		gauge: (small) => "<svg class=\"icon" + (small ? " small" : "") + "\" viewBox=\"0 0 16 16\"><path d=\"M2.6 11.5 A5.75 5.75 0 1 1 13.4 11.5\" fill=\"none\" stroke=\"#F2B84B\" stroke-width=\"1.5\" stroke-linecap=\"round\"/><path d=\"M8 9.2 L11 6.2\" stroke=\"#F2B84B\" stroke-width=\"1.5\" stroke-linecap=\"round\"/><circle cx=\"8\" cy=\"9.4\" r=\"1.1\" fill=\"#F2B84B\"/></svg>",
		update: () => "<svg class=\"icon\" viewBox=\"0 0 16 16\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.4\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><circle cx=\"8\" cy=\"8\" r=\"6.25\"/><path d=\"M8 11 V5.2 M5.6 7.4 L8 5 L10.4 7.4\"/></svg>",
		pause: (small) => "<svg class=\"icon" + (small ? " small" : "") + "\" viewBox=\"0 0 16 16\"><circle cx=\"8\" cy=\"8\" r=\"6.25\" fill=\"none\" stroke=\"#6B7079\" stroke-width=\"1.5\"/><path d=\"M6.5 6 V10 M9.5 6 V10\" stroke=\"#6B7079\" stroke-width=\"1.5\" stroke-linecap=\"round\"/></svg>"
	};

	function blockingIcon(kind, small) {
		if (kind === "question") {
			return ICONS.chat(small);
		}
		if (kind === "plan") {
			return ICONS.plan(small);
		}
		return ICONS.shield(small);
	}

	function sessionIcon(session, small) {
		switch (session.urgency) {
			case "blocking": return blockingIcon(session.blocking ? session.blocking.kind : "permission", small);
			case "problem": return ICONS.warn(small);
			case "question": return ICONS.question(small);
			case "working": return ICONS.spinner(small);
			case "done": return ICONS.check(small);
			default: return ICONS.pause(small);
		}
	}

	function duration(milliseconds) {
		const seconds = Math.max(0, Math.floor(milliseconds / 1000));
		const hours = Math.floor(seconds / 3600);
		const minutes = Math.floor((seconds % 3600) / 60);
		const rest = seconds % 60;
		if (hours > 0) {
			return t("time.hoursMinutes", { hours: String(hours), minutes: String(minutes).padStart(2, "0") });
		}
		return minutes + ":" + String(rest).padStart(2, "0");
	}

	function clockTime(timestamp) {
		return tr.time(timestamp);
	}

	function since(timestamp, format, extraClass) {
		return "<span class=\"" + (extraClass || "meta dim keep") + "\" data-since=\"" + timestamp + "\" data-format=\"" + format + "\">" + escape(formatSince(timestamp, format)) + "</span>";
	}

	function formatSince(timestamp, format) {
		const elapsed = nowMs() - timestamp;
		if (format === "duration") {
			return duration(elapsed);
		}
		if (format === "relative") {
			return tr.ago(elapsed);
		}
		return tr.elapsed(elapsed);
	}

	const PROBLEMS = {
		rateLimit: "problem.rateLimit",
		offline: "problem.offline",
		server: "problem.server",
		authentication: "problem.authentication",
		billing: "problem.billing",
		authStorage: "problem.authStorage",
		toolFailures: "problem.toolFailures",
		hooksMissing: "problem.hooksMissing",
		unknown: "problem.unknown"
	};

	const ORIGINS = {
		terminal: "origin.terminal",
		desktop: "origin.desktop",
		vscode: "origin.vscode",
		jetbrains: "origin.jetbrains",
		sdk: "origin.sdk"
	};

	const TOOLS = {
		Compact: "tool.compact"
	};

	const BLOCKING_STATUS = {
		permission: "status.permission",
		question: "status.question",
		plan: "status.plan",
		elicitation: "status.input",
		agentInput: "status.input"
	};

	const PERMISSIONS = {
		Bash: "permission.command",
		PowerShell: "permission.command",
		Edit: "permission.edit",
		MultiEdit: "permission.edit",
		Write: "permission.edit",
		NotebookEdit: "permission.edit",
		Read: "permission.read",
		WebFetch: "permission.fetch",
		WebSearch: "permission.search"
	};

	function problemTitle(kind) {
		return t(PROBLEMS[kind] || PROBLEMS.unknown);
	}

	function toolName(name) {
		return TOOLS[name] ? t(TOOLS[name]) : name;
	}

	function titleOf(session) {
		return session.title || t("island.untitled");
	}

	function sessionById(id) {
		return snapshot ? snapshot.sessions.find((session) => session.id === id) : null;
	}

	function toolLine(session) {
		if (!session.tool) {
			return "";
		}
		return session.detail ? toolName(session.tool) + " · " + session.detail : toolName(session.tool);
	}

	function statusMeta(session) {
		switch (session.urgency) {
			case "blocking": {
				const kind = session.blocking ? session.blocking.kind : "permission";
				return "<span class=\"meta keep\" style=\"color: var(--amber);\">" + escape(t(BLOCKING_STATUS[kind] || BLOCKING_STATUS.permission)) + "</span>";
			}
			case "problem": return "<span class=\"meta keep\" style=\"color: var(--red);\">" + escape(problemTitle(session.problem.kind)) + "</span>";
			case "question": return "<span class=\"meta keep\" style=\"color: var(--accent);\">" + escape(t("status.waiting")) + "</span>";
			case "working": return "<span class=\"meta\" title=\"" + escape(toolLine(session)) + "\">" + escape(toolLine(session) || (session.activeAgents > 0 ? t("status.agentsRunning", { count: session.activeAgents }) : t("status.thinking"))) + "</span>";
			case "done": return "<span class=\"meta keep\">" + escape(t("status.done")) + "</span>";
			default: return "<span class=\"meta dim keep\">" + escape(t(session.interrupted ? "status.interrupted" : "status.paused")) + "</span>";
		}
	}

	const TONES = { neutral: "#EDEEF0", accent: "#7C86F2", success: "#4CB782", warning: "#F2B84B", danger: "#EB5757" };

	function pluginIcon(name, tone, small) {
		const color = TONES[tone] || TONES.neutral;
		const open = "<svg class=\"icon" + (small ? " small" : "") + "\" viewBox=\"0 0 16 16\" fill=\"none\" stroke=\"" + color + "\" stroke-width=\"1.5\" stroke-linecap=\"round\" stroke-linejoin=\"round\">";
		const shapes = {
			dot: "<circle cx=\"8\" cy=\"8\" r=\"3\" fill=\"" + color + "\" stroke=\"none\"/>",
			check: "<circle cx=\"8\" cy=\"8\" r=\"6.25\"/><path d=\"M5.3 8.2 L7.2 10 L10.8 6.2\"/>",
			question: "<circle cx=\"8\" cy=\"8\" r=\"6.25\"/><path d=\"M6.3 6.4 C6.3 5.4 7.1 4.8 8 4.8 C8.9 4.8 9.7 5.4 9.7 6.3 C9.7 7.4 8 7.5 8 8.8\"/><circle cx=\"8\" cy=\"11\" r=\"0.6\"/>",
			warn: "<path d=\"M8 2 L14.5 13.5 H1.5 Z\"/><path d=\"M8 6.4 V9.4\"/><circle cx=\"8\" cy=\"11.5\" r=\"0.6\"/>",
			shield: "<path d=\"M8 1.6 L13.4 3.6 V7.6 C13.4 10.9 11.1 13.3 8 14.4 C4.9 13.3 2.6 10.9 2.6 7.6 V3.6 Z\"/>",
			chat: "<path d=\"M3 3.5 H13 V10.5 H8.6 L5.6 13 V10.5 H3 Z\"/>",
			plan: "<rect x=\"3\" y=\"2.75\" width=\"10\" height=\"11\" rx=\"2\"/><path d=\"M5.75 6.5 H10.25 M5.75 9.5 H9\"/>",
			pause: "<circle cx=\"8\" cy=\"8\" r=\"6.25\"/><path d=\"M6.5 6 V10 M9.5 6 V10\"/>",
			download: "<path d=\"M8 2.5 V10 M4.8 7 L8 10.2 L11.2 7 M3 13.25 H13\"/>",
			clock: "<circle cx=\"8\" cy=\"8\" r=\"6.25\"/><path d=\"M8 4.8 V8 L10.2 9.4\"/>"
		};
		if (name === "spinner") {
			return ICONS.spinner(small);
		}
		return open + (shapes[name] || shapes.dot) + "</svg>";
	}

	function pt(plugin, text) {
		if (text === null || text === undefined) {
			return "";
		}
		if (typeof text === "string") {
			return text;
		}
		return t(plugin + ":" + text.key, text.params || {});
	}

	function itemProgress(item) {
		if (item.template !== "progress" || item.value === null || item.value === undefined) {
			return "";
		}
		return "<span class=\"bar\"><i style=\"width: " + Math.round(item.value * 100) + "%;\"></i></span><span class=\"meta keep\">" + escape(tr.number(item.value, { style: "percent", maximumFractionDigits: 0 })) + "</span>";
	}

	function itemPill(item) {
		const meta = pt(item.plugin, item.meta);
		return "<div class=\"row pill\" data-toggle>" + pluginIcon(item.icon || "dot", item.tone) + "<span class=\"title grow\">" + escape(pt(item.plugin, item.title)) + "</span>" + (meta ? "<span class=\"meta\" style=\"max-width: 140px;\">" + escape(meta) + "</span>" : "") + itemProgress(item) + "</div>";
	}

	function itemActions(item, compact) {
		return (item.actions || []).map((action) => "<button class=\"btn " + (compact ? "chip" : action.style === "primary" ? "primary" : action.style === "ghost" ? "ghost" : "") + "\" data-plugin=\"" + escape(item.plugin) + "\" data-item=\"" + escape(item.id) + "\" data-plugin-action=\"" + escape(action.id) + "\">" + escape(pt(item.plugin, action.label)) + "</button>").join("");
	}

	function renderPluginAlert(current) {
		const item = current.item;
		const message = pt(item.plugin, item.message);
		const icon = pluginIcon(item.icon || "warn", item.tone || (item.urgency === "blocking" ? "warning" : "danger"));
		return "<div class=\"alert\"><div class=\"row head\">" + icon + "<span class=\"label\" style=\"color: " + (TONES[item.tone] || TONES.danger) + ";\">" + escape(pt(item.plugin, item.title)) + "</span><span class=\"meta dim\">· " + escape(item.pluginName) + "</span></div>" + (message ? "<div class=\"question\">" + escape(message) + "</div>" : "") + "<div class=\"row actions\"><button class=\"btn ghost\" data-action=\"dismiss\">" + escape(t("button.dismiss")) + "</button><span class=\"grow\"></span>" + itemActions(item, false) + "</div></div>";
	}

	function renderPluginNotice(current) {
		const notice = current.notice;
		const body = notice.notice || {};
		return "<div class=\"row pill\">" + pluginIcon(body.icon || "check", body.tone || "success") + "<span class=\"title\" style=\"flex: none; color: " + (TONES[body.tone] || TONES.success) + ";\">" + escape(pt(notice.plugin, body.title)) + "</span><span class=\"meta grow\">" + escape(notice.pluginName) + "</span></div>";
	}

	function renderPluginSection() {
		const items = (snapshot.plugins || []).filter((item) => item.template !== "metric");
		if (!items.length) {
			return "";
		}
		return "<div class=\"divider\"></div>" + items.map((item) => {
			const meta = pt(item.plugin, item.meta);
			let html = "<div class=\"session\" data-row><div class=\"row line1\">" + pluginIcon(item.icon || "dot", item.tone) + "<span class=\"title grow\">" + escape(pt(item.plugin, item.title)) + "</span>" + itemProgress(item) + (meta ? "<span class=\"meta\">" + escape(meta) + "</span>" : "") + itemActions(item, true) + "</div><div class=\"row line2\"><span class=\"meta dim\">" + escape(item.pluginName) + "</span></div>";
			const rows = (item.rows || []).slice(0, 8);
			html += renderTree("plugin:" + item.plugin + ":" + item.id, rows.map(() => 0));
			for (const row of rows) {
				const rowMeta = pt(item.plugin, row.meta);
				html += "<div class=\"row agent\">" + pluginIcon(row.icon || "dot", row.tone, true) + "<span class=\"desc grow\" style=\"color: var(--text);\">" + escape(pt(item.plugin, row.title)) + "</span>" + (rowMeta ? "<span class=\"time\">" + escape(rowMeta) + "</span>" : "") + "</div>";
			}
			return html + "</div>";
		}).join("");
	}

	function renderMetrics() {
		const metrics = (snapshot.plugins || []).filter((item) => item.template === "metric" && item.value !== null && item.value !== undefined).slice(0, 3);
		if (!metrics.length) {
			return "";
		}
		return "<div class=\"row head metrics\">" + metrics.map((item) => limitBar(pt(item.plugin, item.title), { percent: item.value * 100, resetsAt: null }, false, true)).join("<span class=\"sep\"></span>") + "</div>";
	}

	function renderClaude() {
		const messages = { missing: "claudeCode.install", signedOut: "claudeCode.signIn", outdated: "claudeCode.update" };
		return "<div class=\"row pill claude\"><button class=\"claude-action\" data-action=\"claudeHelp\">" + ICONS.warn(true) + "<span class=\"title\">" + escape(t(messages[claudeInfo.state])) + "</span></button><button class=\"icon-btn\" data-action=\"claudeDismiss\" title=\"" + escape(t("claudeCode.dismiss")) + "\">" + ICONS.close() + "</button></div>";
	}

	function claudeRow() {
		const claude = claudeInfo || { state: "ready" };
		const states = { ready: "claudeCode.ready", missing: "claudeCode.missing", signedOut: "claudeCode.signedOut", outdated: "claudeCode.outdated" };
		const actions = { missing: "claudeCode.installAction", signedOut: "claudeCode.signInAction", outdated: "claudeCode.updateAction" };
		const version = claude.version ? claude.version.replace(/\s*\(Claude Code\)/, "") : null;
		const status = t(states[claude.state] || "claudeCode.ready", { version: version || "" });
		const control = "<span class=\"meta\" style=\"color: var(--" + (claude.state === "ready" ? "text" : "amber") + ");\">" + escape(status) + "</span>" + (actions[claude.state] ? "<button class=\"link\" data-action=\"claudeHelp\">" + escape(t(actions[claude.state])) + "</button>" : "");
		return property(t("preferences.claude"), control);
	}

	function voiceActive() {
		const voice = ui.voice;
		if (!voice) {
			return false;
		}
		return voice.state === "listening" || voice.state === "transcribing" || voice.state === "confirm" || nowMs() - voice.at < 5000;
	}

	let voiceComponents = null;
	let voiceProgress = null;
	let voiceBatch = [];
	let voiceError = false;

	function loadVoiceStatus() {
		const pending = tauri ? invoke("voice_status") : Promise.resolve(window.HaloDemo && window.HaloDemo.voiceStatus);
		pending.then((components) => {
			if (components) {
				voiceComponents = components;
				if (mode.name === "settings") {
					refresh();
				}
			}
		});
	}

	function batchPercent(progress) {
		const position = voiceBatch.findIndex((entry) => entry.id === progress.id);
		if (position < 0) {
			return Math.min(100, Math.floor(progress.received / Math.max(1, progress.total) * 100));
		}
		const total = voiceBatch.reduce((sum, entry) => sum + entry.size, 0);
		const done = voiceBatch.slice(0, position).reduce((sum, entry) => sum + entry.size, 0);
		return Math.min(100, Math.floor((done + Math.min(progress.received, voiceBatch[position].size)) / Math.max(1, total) * 100));
	}

	function installEvent(progress) {
		voiceProgress = progress;
		voiceError = !["downloading", "extracting", "installed"].includes(progress.state);
		if (progress.state === "downloading" || progress.state === "extracting") {
			const layer = layers.find((entry) => entry.opacity.target === 1);
			const status = layer && mode.name === "settings" ? layer.element.querySelector("[data-voice-status]") : null;
			if (status) {
				const percent = batchPercent(progress);
				status.textContent = t(progress.state === "extracting" ? "preferences.voiceExtracting" : "preferences.voiceDownloading", { percent });
			} else {
				refresh();
			}
			return;
		}
		loadVoiceStatus();
	}

	function readActive() {
		const read = ui.read;
		if (!read) {
			return false;
		}
		return read.state === "reading" || read.state === "offer" || read.state === "summarizing" || nowMs() - read.at < (read.state === "done" ? 1200 : 4000);
	}

	function renderReading() {
		const read = ui.read;
		const messages = { voice: "read.noVoice", nothing: "read.nothing", summary: "read.noSummary" };
		const text = read.state === "unavailable" ? t(messages[read.reason] || "read.noVoice") : read.state === "summarizing" ? t("read.summarizing") : read.state === "done" ? t(read.reason === "stopped" ? "read.stopped" : "read.finished") : read.text;
		const tone = read.state === "unavailable" ? " warn" : read.state === "reading" ? "" : " dim";
		const stop = read.state === "reading" || read.state === "summarizing" ? "<button class=\"icon-btn read-stop\" data-read-stop title=\"" + escape(t("read.stop")) + "\">" + ICONS.stop() + "</button>" : "";
		return "<div class=\"row pill voice reading\"><span class=\"mic\">" + ICONS.speaker() + "</span><span class=\"voice-text grow" + tone + "\" title=\"" + escape(text) + "\">" + escape(text) + "</span>" + stop + "</div>";
	}

	function renderReadOffer() {
		const minutes = Math.max(1, Math.round(ui.read.seconds / 60));
		return "<div class=\"alert\"><div class=\"row head\"><span class=\"mic\">" + ICONS.speaker() + "</span><span class=\"label\">" + escape(t("read.longTitle")) + "</span><span class=\"meta dim\">· " + escape(t("read.minutes", { count: minutes })) + "</span></div><div class=\"question\">" + escape(t("read.longQuestion")) + "</div><div class=\"row actions\"><button class=\"btn ghost\" data-read-choice=\"cancel\">" + escape(t("read.cancel")) + "</button><span class=\"grow\"></span><button class=\"btn\" data-read-choice=\"all\">" + escape(t("read.all")) + "</button><button class=\"btn primary\" data-read-choice=\"summary\">" + escape(t("read.summary")) + "</button></div></div>";
	}

	function newsItems() {
		const news = updateStatus && updateStatus.news;
		if (!news) {
			return [];
		}
		return (news[tr.language] && news[tr.language].length ? news[tr.language] : news.en) || [];
	}

	function renderNews() {
		const items = newsItems();
		const list = items.slice(0, 4).map((item) => "<li>" + escape(item) + "</li>").join("");
		return "<div class=\"alert news\"><div class=\"row head\"><span class=\"mic\">" + ICONS.update() + "</span><span class=\"label\">" + escape(t("news.title")) + "</span><span class=\"meta dim\">· " + escape(t("news.version", { version: updateStatus.news.version })) + "</span></div><ul class=\"news-list\">" + list + "</ul><div class=\"row actions\"><span class=\"grow\"></span><button class=\"btn\" data-action=\"newsDone\">" + escape(t("news.ok")) + "</button><button class=\"btn primary\" data-action=\"newsOpen\">" + escape(t("news.all")) + "</button></div></div>";
	}

	function readEvent(update) {
		const previous = ui.read;
		ui.read = Object.assign({}, update, { at: nowMs() });
		const layer = layers.find((entry) => entry.opacity.target === 1);
		if (previous && previous.state === "reading" && update.state === "reading" && mode.name === "reading" && layer) {
			const text = layer.element.querySelector(".voice-text");
			if (text) {
				text.textContent = update.text;
				text.title = update.text;
			}
			return;
		}
		refresh();
		if (update.state === "done" || update.state === "unavailable") {
			setTimeout(refresh, update.state === "done" ? 1300 : 4100);
		}
	}

	function voiceText(voice) {
		if (voice.state === "unavailable") {
			return t({ model: "voice.noModel", microphone: "voice.noMicrophone" }[voice.reason] || "voice.noEngine");
		}
		if (voice.state === "done" && !voice.text) {
			return t("voice.silence");
		}
		return voice.text || t(voice.state === "transcribing" ? "voice.transcribing" : "voice.listening");
	}

	function renderVoice() {
		const voice = ui.voice;
		const live = voice.state === "listening";
		const bars = (voice.levels && voice.levels.length ? voice.levels : new Array(28).fill(0)).map((level) => "<i style=\"transform: scaleY(" + Math.max(0.12, level).toFixed(3) + ");\"></i>").join("");
		const tone = voice.state === "unavailable" ? " warn" : voice.state === "done" ? " done" : voice.text ? "" : " dim";
		const text = voiceText(voice);
		const labels = { inserted: "voice.inserted", sent: "voice.sent", copied: "voice.copied", correcting: "voice.correcting", kept: "voice.kept" };
		const label = labels[voice.reason] ? "<span class=\"meta keep voice-label" + (voice.reason === "copied" ? " warn" : "") + "\">" + escape(t(labels[voice.reason])) + "</span>" : "";
		const wave = voice.state === "done" || voice.state === "unavailable" || voice.reason === "correcting" ? "" : "<span class=\"wave\" aria-hidden=\"true\">" + bars + "</span>";
		return "<div class=\"row pill voice " + voice.state + "\"><span class=\"mic\">" + ICONS.mic(live) + "</span>" + wave + "<span class=\"voice-text grow" + tone + "\" title=\"" + escape(text) + "\">" + escape(text) + "</span>" + label + "</div>";
	}

	function diffWords(before, after) {
		const left = before.split(/\s+/).filter(Boolean);
		const right = after.split(/\s+/).filter(Boolean);
		const key = (word) => word.toLowerCase().replace(/[.,!?;:]+$/, "");
		const table = Array.from({ length: left.length + 1 }, () => new Array(right.length + 1).fill(0));
		for (let row = left.length - 1; row >= 0; row--) {
			for (let column = right.length - 1; column >= 0; column--) {
				table[row][column] = key(left[row]) === key(right[column]) ? table[row + 1][column + 1] + 1 : Math.max(table[row + 1][column], table[row][column + 1]);
			}
		}
		const parts = [];
		let row = 0;
		let column = 0;
		while (row < left.length || column < right.length) {
			if (row < left.length && column < right.length && key(left[row]) === key(right[column])) {
				parts.push({ kind: "same", word: right[column] });
				row++;
				column++;
			} else if (row < left.length && (column >= right.length || table[row + 1][column] >= table[row][column + 1])) {
				parts.push({ kind: "removed", word: left[row++] });
			} else {
				parts.push({ kind: "added", word: right[column++] });
			}
		}
		return parts;
	}

	function renderVoiceConfirm() {
		const voice = ui.voice;
		const changed = voice.raw && voice.raw.trim() !== voice.text.trim();
		const diff = changed ? diffWords(voice.raw, voice.text).map((part) => "<span class=\"" + part.kind + "\">" + escape(part.word) + "</span>").join(" ") : escape(voice.text);
		let html = "<div class=\"alert voice-confirm\"><div class=\"row head\"><span class=\"mic\">" + ICONS.mic(false) + "</span><span class=\"label\">" + escape(t("voice.confirmTitle")) + "</span>" + (changed ? "<span class=\"meta dim\">· " + escape(t("voice.corrected")) + "</span>" : "") + "</div><div class=\"question diff\" title=\"" + escape(voice.text) + "\">" + diff + "</div><div class=\"row actions\"><button class=\"btn ghost\" data-voice-send=\"cancel\">" + escape(t("voice.keep")) + "</button><span class=\"grow\"></span>";
		if (changed) {
			html += "<button class=\"btn\" data-voice-send=\"raw\" title=\"" + escape(voice.raw) + "\">" + escape(t("voice.sendRaw")) + "</button>";
		}
		return html + "<button class=\"btn primary\" data-voice-send=\"corrected\">" + escape(t("voice.send")) + "</button></div></div>";
	}

	function fitTail(element) {
		if (!element || ui.voice.state === "done" || ui.voice.state === "unavailable") {
			return;
		}
		const words = element.textContent.split(" ");
		while (words.length > 1 && element.scrollWidth > element.clientWidth) {
			words.shift();
			element.textContent = "…" + words.join(" ");
		}
	}

	function voiceEvent(update) {
		if (update.target === "bar") {
			if (ui.voice) {
				ui.voice = null;
				refresh();
			}
			return;
		}
		const previous = ui.voice;
		ui.voice = Object.assign({}, update, { at: nowMs() });
		const layer = layers.find((entry) => entry.opacity.target === 1);
		if (previous && previous.state === update.state && mode.name === "voice" && layer) {
			const bars = layer.element.querySelectorAll(".wave i");
			(update.levels || []).forEach((level, index) => {
				if (bars[index]) {
					bars[index].style.transform = "scaleY(" + Math.max(0.12, level).toFixed(3) + ")";
				}
			});
			const text = layer.element.querySelector(".voice-text");
			if (text) {
				const value = voiceText(ui.voice);
				text.textContent = value;
				text.title = value;
				text.classList.toggle("dim", !update.text);
				fitTail(text);
			}
			return;
		}
		refresh();
		const shown = layers.find((entry) => entry.opacity.target === 1);
		fitTail(shown && shown.element.querySelector(".voice-text"));
		if (update.state === "done" || update.state === "unavailable") {
			setTimeout(refresh, 5100);
		}
	}

	function renderMini(current) {
		const icon = current.item ? pluginIcon(current.item.icon || "dot", current.item.tone) : sessionIcon(current.session);
		return "<div class=\"row pill mini\" data-toggle>" + icon + (current.count > 1 ? "<span class=\"meta keep\" style=\"color: var(--text);\">" + current.count + "</span>" : "") + quotaChip() + "</div>";
	}

	function renderCompact(current) {
		if (current.item) {
			return itemPill(current.item);
		}
		const session = current.session;
		let middle = "";
		if (session.urgency === "question") {
			middle = "<span class=\"meta keep\" style=\"color: var(--accent);\">" + escape(t("status.waiting")) + "</span>";
		} else {
			const parts = [];
			if (session.tool) {
				parts.push("<span class=\"meta\" style=\"max-width: 110px;\">" + escape(toolName(session.tool)) + "</span>");
			}
			if (session.activeAgents > 0) {
				if (parts.length) {
					parts.push("<span class=\"sep\"></span>");
				}
				parts.push("<span class=\"meta keep\">" + escape(t("island.agents", { count: session.activeAgents })) + "</span>");
			}
			parts.push(since(session.since, "duration", "meta dim keep"));
			middle = parts.join("");
		}
		return "<div class=\"row pill\" data-toggle>" + sessionIcon(session) + "<span class=\"title grow\" title=\"" + escape(titleOf(session)) + "\">" + escape(titleOf(session)) + "</span>" + middle + quotaChip() + "</div>";
	}

	function renderMulti(current) {
		if (current.item) {
			return itemPill(current.item);
		}
		const sessions = current.active.filter((entry) => entry.session).map((entry) => entry.session);
		const working = current.active.filter((entry) => entry.item || ["working", "blocking"].includes(entry.session.urgency)).length;
		const questions = sessions.filter((session) => session.urgency === "question").length;
		let meta = "<span class=\"meta keep\">" + escape(t("island.running", { count: working })) + "</span>";
		if (questions > 0) {
			meta += "<span class=\"sep\"></span><span class=\"meta keep\" style=\"color: var(--accent);\">" + escape(t("island.questions", { count: questions })) + "</span>";
		}
		return "<div class=\"row pill\" data-toggle>" + sessionIcon(current.session) + "<span class=\"title grow\">" + escape(titleOf(current.session)) + "</span>" + meta + quotaChip() + "</div>";
	}

	function renderDone(current) {
		const session = current.session;
		return "<div class=\"row pill\" data-toggle>" + ICONS.check() + "<span class=\"title\" style=\"color: var(--green); flex: none;\">" + escape(t("status.done")) + "</span><span class=\"meta grow\">" + escape(titleOf(session)) + "</span></div>";
	}

	function limitBar(label, limit, resets, plain) {
		const percent = Math.max(0, Math.min(100, Math.floor(limit.percent)));
		const level = plain ? "" : percent >= 100 ? "full" : percent >= 80 ? "warn" : "";
		let html = "<span class=\"row usage\"><span class=\"meta keep\">" + escape(label) + "</span><span class=\"bar\"><i class=\"" + level + "\" data-fill=\"" + escape(label) + "\" data-percent=\"" + percent + "\" style=\"width: " + percent + "%;\"></i></span><span class=\"meta keep\" data-roll=\"" + escape(label) + "\" data-percent=\"" + percent + "\" style=\"color: var(--text);\">" + escape(tr.number(percent / 100, { style: "percent", maximumFractionDigits: 0 })) + "</span>";
		if (!plain && limit.resetsAt && limit.resetsAt > nowMs()) {
			html += "<span class=\"meta dim keep\">· <span data-reset=\"" + limit.resetsAt + "\">" + escape(tr.remaining(limit.resetsAt - nowMs())) + "</span></span>";
		}
		return html + "</span>";
	}

	function treeDepths(depths) {
		const result = [];
		for (const depth of depths) {
			result.push(Math.max(0, Math.min(depth, result.length ? result[result.length - 1] + 1 : 0)));
		}
		return result;
	}

	function renderTree(key, depths) {
		if (!depths.length) {
			return "";
		}
		const ratio = window.devicePixelRatio || 1;
		const stroke = Math.max(1, Math.round(ratio)) / ratio;
		const snap = (value) => (Math.round(value * ratio) + stroke * ratio / 2) / ratio;
		const paths = [];
		const branch = (parent, depth, startY) => {
			const children = [];
			for (let index = parent + 1; index < depths.length && depths[index] >= depth; index++) {
				if (depths[index] === depth) {
					children.push(index);
				}
			}
			if (!children.length) {
				return;
			}
			const x = snap(depth === 0 ? 8 : TREE_LEFT + TREE_INDENT * (depth - 1) + 7);
			const end = TREE_LEFT + TREE_INDENT * depth - 4;
			const middle = (index) => snap(TREE_TOP + TREE_ROW * index + TREE_ROW / 2);
			const last = middle(children[children.length - 1]);
			let d = "M" + x + " " + startY + "V" + (last - TREE_RADIUS) + "Q" + x + " " + last + " " + (x + TREE_RADIUS) + " " + last + "H" + end;
			for (const child of children.slice(0, -1)) {
				d += "M" + x + " " + middle(child) + "H" + end;
			}
			paths.push("<path data-tree=\"" + escape(key + ":" + parent) + "\" d=\"" + d + "\"/>");
			for (const child of children) {
				branch(child, depth + 1, TREE_TOP + TREE_ROW * child + TREE_ROW / 2 + 9);
			}
		};
		branch(-1, 0, 27);
		const height = TREE_TOP + TREE_ROW * depths.length;
		return "<svg class=\"tree\" width=\"" + (TREE_LEFT + TREE_INDENT * Math.max(...depths)) + "\" height=\"" + height + "\" fill=\"none\" stroke-width=\"" + stroke + "\">" + paths.join("") + "</svg>";
	}

	function lockPhases(element) {
		for (const spinner of element.querySelectorAll(".spin")) {
			for (const animation of spinner.getAnimations ? spinner.getAnimations() : []) {
				if (animation.startTime !== 0) {
					animation.startTime = 0;
				}
			}
		}
	}

	function animateTrees(element) {
		for (const path of element.querySelectorAll("path[data-tree]")) {
			const key = path.getAttribute("data-tree");
			const to = path.getAttribute("d");
			const from = treeShapes.get(key);
			treeShapes.set(key, to);
			if (from && from !== to && from.split(/[MVQH]/).length === to.split(/[MVQH]/).length && typeof path.animate === "function") {
				path.animate([{ d: "path(\"" + from + "\")" }, { d: "path(\"" + to + "\")" }], { duration: 220, easing: "cubic-bezier(0.2, 0, 0, 1)" });
			}
		}
	}

	function renderAgents(session) {
		const visible = session.agents.filter((agent) => !agent.endedAt || nowMs() - agent.endedAt < 120000);
		const depths = treeDepths(visible.map((agent) => agent.depth));
		return renderTree(session.id, depths) + visible.map((agent, index) => {
			const finished = Boolean(agent.endedAt);
			const icon = agent.blocked ? ICONS.shield(true) : agent.interrupted ? ICONS.pause(true) : finished ? ICONS.check(true) : agent.waiting ? ICONS.pause(true) : ICONS.spinner(true);
			const time = finished ? "<span class=\"time\">" + duration(agent.endedAt - agent.startedAt) + "</span>" : "<span class=\"time\" data-since=\"" + agent.startedAt + "\" data-format=\"duration\">" + duration(nowMs() - agent.startedAt) + "</span>";
			const primary = agent.description || agent.kind;
			const secondary = !finished && agent.waiting ? t("status.agentWaiting") + (agent.tool ? " · " + agent.tool : "") : agent.tool && !finished ? agent.tool : agent.description ? agent.kind : "";
			return "<div class=\"row agent" + (finished ? " faded" : "") + "\" style=\"padding-left: " + (TREE_LEFT + TREE_INDENT * depths[index]) + "px;\">" + icon + "<span class=\"type\">" + escape(primary) + "</span><span class=\"desc grow\">" + escape(secondary) + "</span>" + time + "</div>";
		}).join("");
	}

	function remoteOn(session) {
		const entry = ui.remote[session.id];
		if (entry && entry.state === "done") {
			if (entry.enabled === session.remote && nowMs() - entry.at > 15000) {
				delete ui.remote[session.id];
			}
			return entry.enabled;
		}
		return Boolean(session.remote);
	}

	function remoteButton(session) {
		if (session.ended || !session.pid) {
			return "";
		}
		const on = remoteOn(session);
		const entry = ui.remote[session.id];
		const pending = entry && entry.state === "waiting";
		const title = t(pending ? "remote.cancel" : on ? "remote.turnOff" : "remote.turnOn");
		return "<button class=\"icon-btn remote" + (on ? " on" : "") + (pending ? " pending" : "") + "\" data-remote=\"" + escape(session.id) + "\" title=\"" + escape(title) + "\" aria-pressed=\"" + on + "\">" + ICONS.remote() + "</button>";
	}

	function remoteNote(session) {
		if (ui.remoteConfirm === session.id) {
			return { text: t("remote.confirm"), tone: "accent" };
		}
		const entry = ui.remote[session.id];
		if (!entry || nowMs() - entry.at > (entry.state === "waiting" ? 3600000 : 8000)) {
			return null;
		}
		if (entry.state === "waiting") {
			return { text: t(entry.enabled ? "remote.waitingOn" : "remote.waitingOff"), tone: "accent" };
		}
		if (entry.state === "done") {
			return { text: t(entry.enabled ? "remote.doneOn" : "remote.doneOff"), tone: "green" };
		}
		if (entry.state === "fallback") {
			const reasons = { manual: "remote.fallback.manual", unrecognised: "remote.fallback.unrecognised", wsl: "remote.fallback.wsl", unreachable: "remote.fallback.unreachable", noProof: "remote.fallback.noProof", busy: "remote.fallback.busy", ended: "remote.fallback.ended" };
			return { text: t(reasons[entry.reason] || reasons.unreachable), tone: "amber" };
		}
		return null;
	}

	function remoteEvent(update) {
		ui.remote[update.sessionId] = Object.assign({}, update, { at: nowMs() });
		if (update.state === "cancelled") {
			delete ui.remote[update.sessionId];
		}
		refresh();
	}

	function toggleRemote(sessionId, element) {
		const session = snapshot && snapshot.sessions.find((entry) => entry.id === sessionId);
		if (!session) {
			return;
		}
		const entry = ui.remote[sessionId];
		if (entry && entry.state === "waiting") {
			invoke("remote_cancel", { sessionId });
			delete ui.remote[sessionId];
			refresh();
			return;
		}
		const enabled = !remoteOn(session);
		if (enabled && !(settingsInfo && settingsInfo.remoteConfirmed) && ui.remoteConfirm !== sessionId) {
			ui.remoteConfirm = sessionId;
			window.HaloMotion.appear(element.closest(".line2"));
			refresh();
			return;
		}
		if (ui.remoteConfirm === sessionId) {
			ui.remoteConfirm = null;
			invoke("set_setting", { key: "remoteConfirmed", value: true }).then((info) => {
				if (info) {
					settingsInfo = info;
				}
			});
			if (settingsInfo) {
				settingsInfo.remoteConfirmed = true;
			}
		}
		ui.remote[sessionId] = { sessionId, enabled, state: "waiting", reason: null, at: nowMs() };
		invoke("remote_set", { sessionId, enabled });
		refresh();
	}

	function renderExpanded() {
		const accounts = snapshot.accounts;
		const primary = accounts.find((account) => account.fiveHour || account.sevenDay) || accounts[0];
		let head = "<div class=\"row head\" data-toggle><span class=\"title\" style=\"flex: none;\">" + escape(t("island.brand")) + "</span>";
		if (accounts.length > 1) {
			head += "<span class=\"meta\">" + escape(t("island.accounts", { count: accounts.length })) + "</span>";
		} else if (primary && primary.label) {
			head += "<span class=\"meta\">" + escape(primary.label + (primary.plan ? " · " + primary.plan : "")) + "</span>";
		}
		head += "<span class=\"grow\"></span>";
		if (primary && primary.fiveHour) {
			head += limitBar(t("island.fiveHours"), primary.fiveHour, true);
		}
		if (primary && primary.fiveHour && primary.sevenDay) {
			head += "<span class=\"sep\"></span>";
		}
		if (primary && primary.sevenDay) {
			head += limitBar(t("island.sevenDays"), primary.sevenDay, false);
		}
		if (primary && primary.limitsAt && (primary.fiveHour || primary.sevenDay) && nowMs() - primary.limitsAt > 600000) {
			head += "<span class=\"meta dim keep\">" + escape(t("limit.asOf", { time: clockTime(primary.limitsAt) })) + "</span>";
		}
		head += "</div>" + renderMetrics() + "<div class=\"divider\"></div>";
		const sessions = snapshot.sessions;
		const shown = sessions.slice(0, 5);
		let rows = shown.map((session) => {
			const faded = session.urgency === "done" || session.urgency === "idle" || session.ended;
			const timeFormat = session.urgency === "working" ? "duration" : "ago";
			const time = "<span class=\"time\" data-since=\"" + session.since + "\" data-format=\"" + timeFormat + "\">" + escape(formatSince(session.since, timeFormat)) + "</span>";
			const origin = ORIGINS[session.origin] ? t(ORIGINS[session.origin]) : session.origin;
			const where = [session.project, session.branch, session.wsl ? t("origin.wsl", { distro: session.wsl }) : origin, session.account].filter(Boolean).join(" · ");
			const note = remoteNote(session);
			const second = note ? note.text : session.urgency === "problem" && session.problem.message ? session.problem.message : where;
			const secondClass = note ? ["meta", "grow", "remote-note", note.tone].join(" ") : "meta dim grow";
			return "<div class=\"session" + (faded ? " faded" : "") + "\" data-row data-session=\"" + escape(session.id) + "\"><div class=\"row line1\">" + sessionIcon(session) + "<span class=\"title grow\" title=\"" + escape(titleOf(session)) + "\">" + escape(titleOf(session)) + "</span>" + statusMeta(session) + time + "</div><div class=\"row line2\"><span class=\"" + secondClass + "\" title=\"" + escape(second) + "\">" + escape(second) + "</span>" + remoteButton(session) + "</div>" + renderAgents(session) + "</div>";
		}).join("");
		rows += renderPluginSection();
		if (sessions.length > shown.length) {
			rows += "<div class=\"row more\" data-row><span class=\"meta dim\">" + escape(t("island.moreSessions", { count: sessions.length - shown.length })) + "</span></div>";
		}
		if (sessions.length === 0) {
			rows = "<div class=\"session\" data-row><span class=\"meta dim\">" + escape(t("island.noSession")) + "</span></div>";
		}
		const summary = [t("island.accounts", { count: accounts.length || 1 }), t("island.sessions", { count: snapshot.liveSessions }), t("island.activeAgents", { count: snapshot.activeAgents })].join(" · ");
		const shortcut = [t("keys.ctrl"), t("keys.alt"), t("keys.space")].join("+");
		const pinTitle = t(ui.pinned ? "footer.unpin" : "footer.pin", { shortcut });
		const foot = "<div class=\"row foot\"><span class=\"meta dim\">" + escape(summary) + "</span><span class=\"grow\"></span><button class=\"icon-btn" + (ui.pinned ? " active" : "") + "\" data-action=\"pin\" title=\"" + escape(pinTitle) + "\" aria-pressed=\"" + ui.pinned + "\">" + ICONS.pin() + "</button><button class=\"icon-btn\" data-action=\"settings\" title=\"" + escape(t("footer.settings")) + "\">" + ICONS.gear() + "</button></div>";
		return "<div class=\"panel\">" + head + rows + foot + "</div>";
	}

	function permissionSentence(blocking) {
		if (!blocking.toolName) {
			return blocking.message || t("permission.generic");
		}
		return PERMISSIONS[blocking.toolName] ? t(PERMISSIONS[blocking.toolName]) : t("permission.tool", { tool: blocking.toolName });
	}

	function alertHead(icon, label, session, blocking) {
		const origin = blocking.agentId ? " · " + t("island.subagent") : "";
		return "<div class=\"row head\">" + icon + "<span class=\"label\" style=\"color: var(--amber);\">" + escape(label) + "</span><span class=\"meta dim\" title=\"" + escape(titleOf(session) + origin) + "\">· " + escape(titleOf(session) + origin) + "</span><span class=\"grow\"></span>" + since(blocking.at, "relative") + "</div>";
	}

	function followOnlyActions(blocking) {
		const reasons = { agent: "handback.agent", notInteractive: "handback.notInteractive", noWaitHook: "handback.noWaitHook", game: "handback.game", timeout: "handback.timeout", terminal: "handback.terminal" };
		const off = blocking.handback === "answersOff" || (!blocking.handback && settingsInfo && !settingsInfo.answers);
		const reason = off ? "<button class=\"link\" data-action=\"settings\">" + escape(t("button.enableAnswers")) + "</button>" : reasons[blocking.handback] ? "<span class=\"note\">" + escape(t(reasons[blocking.handback])) + "</span>" : "";
		return "<div class=\"row actions\">" + reason + "<span class=\"grow\"></span><button class=\"btn primary\" data-action=\"terminal\">" + escape(t("button.answerInTerminal")) + "</button></div>";
	}

	function terminalButton() {
		return "<button class=\"btn ghost\" data-action=\"terminal\">" + escape(t("button.terminal")) + "</button>";
	}

	function renderPermission(current) {
		const session = current.session;
		const blocking = session.blocking;
		let html = "<div class=\"alert\">" + alertHead(ICONS.shield(true), t("status.permission"), session, blocking);
		html += "<div class=\"question\">" + escape(permissionSentence(blocking)) + "</div>";
		if (blocking.toolName) {
			const input = blocking.toolInput || {};
			const full = input.command || input.file_path || input.url || input.query || input.pattern || blocking.detail || "";
			html += "<div class=\"code\"><span class=\"dim\">" + escape(blocking.toolName) + "</span>  " + escape(full) + "</div>";
		}
		if (!blocking.answerable) {
			return html + followOnlyActions(blocking) + "</div>";
		}
		if (blocking.always) {
			html += "<div class=\"note always\">" + escape(t("permission.always", { rule: alwaysLabel(blocking.always) })) + "</div>";
		}
		html += "<div class=\"row actions\">" + terminalButton() + "<span class=\"grow\"></span>";
		html += "<button class=\"btn\" data-action=\"deny\">" + escape(t("button.deny")) + "</button>";
		if (blocking.always) {
			html += "<button class=\"btn\" data-action=\"always\" title=\"" + escape(t("permission.always", { rule: alwaysLabel(blocking.always) })) + "\">" + escape(t("button.always")) + "</button>";
		}
		html += "<button class=\"btn primary\" data-action=\"allow\">" + escape(t("button.allow")) + "</button>";
		return html + "</div></div>";
	}

	function alwaysLabel(rule) {
		const match = /^([^(]+)\((.*)\)$/.exec(rule);
		if (!match) {
			return rule.startsWith("mcp__") ? rule.split("__").slice(1).join(" · ") : rule;
		}
		const [, tool, content] = match;
		if (tool === "Bash") {
			return t("permission.quoted", { command: content.replace(/ \*$/, " …") });
		}
		if (tool === "Edit") {
			const path = content.replace(/^\//, "");
			return path.endsWith("/**") ? t("permission.folder", { folder: path.slice(0, -3) }) : t("permission.file", { file: path });
		}
		if (tool === "WebFetch") {
			return content.replace(/^domain:/, "");
		}
		return rule;
	}

	function renderAsk(current) {
		const session = current.session;
		const blocking = session.blocking;
		const questions = (blocking.toolInput && blocking.toolInput.questions) || [];
		const question = questions[0] || { question: t("ask.fallback"), options: [] };
		if (!ui.selections[blocking.id]) {
			const recommended = (question.options || []).findIndex((option) => /\(recommended\)|\(recommandé\)/i.test(option.label || ""));
			ui.selections[blocking.id] = recommended >= 0 ? [recommended] : [];
		}
		const selected = ui.selections[blocking.id];
		const label = t("status.question") + (questions.length > 1 ? " · " + t("ask.counter", { index: 1, total: questions.length }) : "");
		let html = "<div class=\"alert\">" + alertHead(ICONS.chat(true), label, session, blocking);
		html += "<div class=\"question\">" + escape(question.question) + "</div><div class=\"options\">";
		(question.options || []).slice(0, 6).forEach((option, index) => {
			const recommended = /\(recommended\)|\(recommandé\)/i.test(option.label || "");
			const text = (option.label || "").replace(/\s*\((recommended|recommandé)\)\s*/i, "");
			html += "<div class=\"row option" + (selected.includes(index) ? " selected" : "") + (blocking.answerable ? " answerable" : " readonly") + "\" data-option=\"" + index + "\"><span class=\"num\">" + (index + 1) + "</span><span class=\"text\">" + escape(text) + "</span>" + (recommended ? "<span class=\"hint\">" + escape(t("ask.recommended")) + "</span>" : "") + "</div>";
		});
		if (!blocking.answerable || questions.length !== 1) {
			return html + "</div>" + followOnlyActions(blocking) + "</div>";
		}
		html += "</div><div class=\"row actions\">" + terminalButton() + "<span class=\"grow\"></span>";
		html += "<button class=\"btn primary\" data-action=\"answer\"" + (selected.length ? "" : " disabled") + ">" + escape(t("button.answer")) + "</button>";
		return html + "</div></div>";
	}

	function renderNotice(current) {
		const session = current.session;
		const blocking = session.blocking;
		const plan = blocking.kind === "plan";
		const label = t(plan ? "status.plan" : "status.input");
		const text = plan ? t("notice.plan") : blocking.message || t("notice.input");
		return "<div class=\"alert\">" + alertHead(plan ? ICONS.plan(true) : ICONS.shield(true), label, session, blocking) + "<div class=\"question\">" + escape(text) + "</div>" + followOnlyActions(blocking) + "</div>";
	}

	const WINDOWS = {
		fiveHour: "limit.window.fiveHour",
		sevenDay: "limit.window.sevenDay",
		unknown: "limit.window.unknown"
	};

	function percentText(value) {
		return tr.number(Math.max(0, Math.min(100, Math.floor(value))) / 100, { style: "percent", maximumFractionDigits: 0 });
	}

	function zoneOffset(timestamp, zone) {
		const parts = {};
		for (const part of new Intl.DateTimeFormat("en-US", { timeZone: zone, hourCycle: "h23", year: "numeric", month: "numeric", day: "numeric", hour: "numeric", minute: "numeric" }).formatToParts(new Date(timestamp))) {
			parts[part.type] = Number(part.value);
		}
		return Date.UTC(parts.year, parts.month - 1, parts.day, parts.hour, parts.minute) - Math.floor(timestamp / 60000) * 60000;
	}

	function zonedTimestamp(time, now) {
		if (!time) {
			return null;
		}
		try {
			const zone = time.zone || Intl.DateTimeFormat().resolvedOptions().timeZone;
			const today = {};
			for (const part of new Intl.DateTimeFormat("en-US", { timeZone: zone, year: "numeric", month: "numeric", day: "numeric" }).formatToParts(new Date(now))) {
				today[part.type] = Number(part.value);
			}
			const month = time.month || today.month;
			const day = time.day || today.day;
			let guess = Date.UTC(today.year, month - 1, day, time.hour, time.minute);
			let result = guess - zoneOffset(guess, zone);
			if (!time.month && result < now - 3600000) {
				guess += 86400000;
				result = guess - zoneOffset(guess, zone);
			} else if (time.month && result < now - 180 * 86400000) {
				guess = Date.UTC(today.year + 1, month - 1, day, time.hour, time.minute);
				result = guess - zoneOffset(guess, zone);
			}
			return result;
		} catch {
			return null;
		}
	}

	function limitTitle(alert) {
		const window = t(WINDOWS[alert.window] || WINDOWS.unknown);
		if (alert.kind === "quotaHigh") {
			return t("limit.approaching", { window, percent: percentText(alert.percent || 0) });
		}
		return t("limit.reached", { window });
	}

	function renderProblem(current) {
		const alert = current.alert;
		const usage = alert.kind === "quotaHigh" || (alert.kind === "rateLimit" && alert.window);
		const parts = [];
		if (alert.sessions.length > 1) {
			parts.push(escape(t("problem.paused", { count: alert.sessions.length })));
		} else if (alert.sessions.length === 1) {
			const session = sessionById(alert.sessions[0]);
			if (session) {
				parts.push(escape(titleOf(session)));
			}
		}
		const resets = alert.resetsAt || zonedTimestamp(alert.resets, nowMs());
		if (resets) {
			parts.push(escape(t(alert.kind === "quotaHigh" ? "limit.resets" : "problem.resumes", { time: tr.moment(resets, nowMs()) })));
			if (resets > nowMs()) {
				parts.push(escape(t("limit.in", { time: "{time}" })).replace("{time}", "<span data-reset=\"" + resets + "\">" + escape(tr.remaining(resets - nowMs())) + "</span>"));
			}
		}
		if (alert.kind === "hooksMissing") {
			parts.push(escape(t("problem.hooksHint")));
		} else if (alert.message && !usage && alert.kind !== "rateLimit") {
			parts.push(escape(alert.message));
		}
		const color = alert.kind === "quotaHigh" ? "var(--amber)" : "var(--red)";
		const title = usage ? limitTitle(alert) : problemTitle(alert.kind);
		return "<div class=\"alert\"" + (alert.kind === "quotaHigh" ? " data-action=\"dismissAlert\"" : "") + "><div class=\"row\" style=\"gap: 12px;\">" + (alert.kind === "quotaHigh" ? ICONS.gauge() : ICONS.warn()) + "<div class=\"grow\"><div class=\"title\" style=\"color: " + color + ";\">" + escape(title) + "</div><div class=\"meta\" style=\"margin-top: 3px;\" title=\"" + escape(parts.join(" · ").replace(/<[^>]*>/g, "")) + "\">" + parts.join(" · ") + "</div></div><button class=\"btn\" data-action=\"details\">" + escape(t("button.details")) + "</button></div></div>";
	}

	function answerChoices(blocking) {
		if (blocking.kind === "question") {
			const question = blocking.toolInput.questions[0];
			return (question.options || []).slice(0, 9).map((option, index) => [index + 1, option.label]);
		}
		const choices = [[1, t("button.allow")], [2, t("button.deny")]];
		if (blocking.always) {
			choices.push([3, t("button.always")]);
		}
		return choices;
	}

	function keyChip(key) {
		const modifiers = ((settingsInfo && settingsInfo.answerModifiers) || "Ctrl+Alt").split("+");
		const names = { Ctrl: "keys.ctrl", Alt: "keys.alt", Shift: "keys.shift" };
		return modifiers.map((modifier) => "<span class=\"kbd\">" + escape(t(names[modifier])) + "</span>").join("") + "<span class=\"kbd\">" + escape(key) + "</span>";
	}

	function renderGamePrompt(current) {
		const blocking = current.session.blocking;
		const input = blocking.toolInput || {};
		const subject = blocking.kind === "question" ? blocking.toolInput.questions[0].question : (blocking.toolName || "") + "  " + (input.command || input.file_path || input.url || blocking.detail || "");
		let html = "<div class=\"panel game-prompt\"><div class=\"row\" style=\"gap: 10px;\">" + (blocking.kind === "question" ? ICONS.question(true) : ICONS.shield(true)) + "<span class=\"title grow ellipsis\">" + escape(subject) + "</span></div><div class=\"keys\">";
		html += answerChoices(blocking).map(([key, label]) => "<button class=\"key-choice\" data-answer-key=\"" + key + "\">" + keyChip(String(key)) + "<span class=\"meta\">" + escape(label) + "</span></button>").join("");
		html += "<button class=\"key-choice\" data-answer-key=\"0\">" + keyChip(t("keys.escape")) + "<span class=\"meta\">" + escape(t("button.terminal")) + "</span></button>";
		return html + "</div></div>";
	}

	function answerKey(key) {
		const session = mode.session;
		const blocking = session && session.blocking;
		if (!blocking || !blocking.answerable) {
			return;
		}
		if (key === 0) {
			invoke("answer", { blockingId: blocking.id, decision: "terminal", answers: null });
		} else if (blocking.kind === "question") {
			const question = blocking.toolInput.questions[0];
			const options = question.options || [];
			if (key === 10) {
				const labels = (ui.selections[blocking.id] || []).map((index) => options[index].label);
				if (!labels.length) {
					return;
				}
				invoke("answer", { blockingId: blocking.id, decision: "answer", answers: { [question.question]: labels.join(", ") } });
			} else if (key <= options.length && question.multiSelect) {
				const current = ui.selections[blocking.id] || [];
				ui.selections[blocking.id] = current.includes(key - 1) ? current.filter((value) => value !== key - 1) : current.concat(key - 1);
				apply(mode);
				return;
			} else if (key <= options.length) {
				invoke("answer", { blockingId: blocking.id, decision: "answer", answers: { [question.question]: options[key - 1].label } });
			} else {
				return;
			}
		} else {
			const decision = { 1: "allow", 2: "deny", 3: blocking.always ? "always" : null }[key];
			if (!decision) {
				return;
			}
			invoke("answer", { blockingId: blocking.id, decision, answers: null });
		}
		ui.dismissed.push(blocking.id);
		refresh();
	}

	let answerKeysOn = false;
	let claudeInfo = (window.HaloDemo && window.HaloDemo.claude) || null;
	let updateStatus = (window.HaloDemo && window.HaloDemo.updateStatus) || null;
	const UPDATE_STATES = { idle: "preferences.updateState.idle", checking: "preferences.updateState.checking", upToDate: "preferences.updateState.upToDate", downloading: "preferences.updateState.downloading", ready: "preferences.updateState.ready", available: "preferences.updateState.available", error: "preferences.updateState.error" };

	function updateRows(info) {
		const status = updateStatus || { state: "idle", managed: false };
		const busy = status.state === "checking" || status.state === "downloading";
		const action = !status.managed ? "" : status.state === "ready" ? "<button class=\"btn\" data-action=\"updateInstall\">" + escape(t("preferences.updateRestart")) + "</button>" : status.state === "available" ? "<button class=\"btn\" data-action=\"updateInstall\">" + escape(t("preferences.updateInstall")) + "</button>" : "<button class=\"btn\" data-action=\"updateCheck\"" + (busy ? " disabled" : "") + ">" + escape(t("preferences.updateCheck")) + "</button>";
		const hint = status.restored ? t("preferences.restored", { from: status.restored.from, to: status.restored.to }) : status.managed ? t(UPDATE_STATES[status.state] || "preferences.updateState.idle", { version: status.version || "" }) : t("preferences.updateState.unmanaged");
		let html = property(t("preferences.updates"), segmented("updateMode", [["auto", t("preferences.updatesAuto")], ["manual", t("preferences.updatesManual")]], info.updateMode || "auto") + action, hint);
		return html + property(t("preferences.channel"), segmented("updateChannel", [["stable", t("preferences.channelStable")], ["beta", t("preferences.channelBeta")]], info.updateChannel || "stable"), t("preferences.channelHint"));
	}

	function syncAnswerKeys(next) {
		const wanted = Boolean(next.session && next.session.blocking && next.session.blocking.answerable && ["permission", "ask", "gamePrompt"].includes(next.name));
		if (wanted !== answerKeysOn) {
			answerKeysOn = wanted;
			invoke("answer_keys", { enabled: wanted });
		}
	}

	function renderGame(current) {
		return "<div class=\"row\" style=\"width: 38px; height: 38px; justify-content: center;\">" + (current.session ? ICONS.shield() : ICONS.warn()) + "</div>";
	}

	function toggle(setting, on) {
		return "<button class=\"switch" + (on ? " on" : "") + "\" data-setting=\"" + escape(setting) + "\" data-value=\"" + !on + "\" role=\"switch\" aria-checked=\"" + on + "\"><i></i></button>";
	}

	function segmented(setting, options, current) {
		return "<span class=\"segmented\">" + options.map(([value, label]) => "<button class=\"" + (value === current ? "on" : "") + "\" data-setting=\"" + escape(setting) + "\" data-value=\"" + escape(JSON.stringify(value)) + "\">" + escape(label) + "</button>").join("") + "</span>";
	}

	function property(label, control, hint, disabled) {
		return "<div class=\"row prop" + (disabled ? " disabled" : "") + "\" data-row><span class=\"prop-label\">" + escape(label) + "</span><span class=\"prop-value\">" + control + (hint ? "<span class=\"note\">" + escape(hint) + "</span>" : "") + "</span></div>";
	}

	function quietState(info) {
		const until = info.quietUntil || 0;
		if (until === -1) {
			return "always";
		}
		if (until <= nowMs()) {
			return "off";
		}
		return until - nowMs() <= 3600000 ? "hour" : "tomorrow";
	}

	function quietUntil(choice) {
		if (choice === "always") {
			return -1;
		}
		if (choice === "hour") {
			return nowMs() + 3600000;
		}
		if (choice === "tomorrow") {
			const morning = new Date(nowMs());
			morning.setDate(morning.getDate() + 1);
			morning.setHours(8, 0, 0, 0);
			return morning.getTime();
		}
		return 0;
	}

	function shortcutKeys(shortcut) {
		const names = { Ctrl: "keys.ctrl", Alt: "keys.alt", Shift: "keys.shift", Win: "keys.win", Space: "keys.space" };
		return shortcut.split("+").map((key) => "<span class=\"kbd\">" + escape(names[key] ? t(names[key]) : key) + "</span>").join(" ");
	}

	function renderSettings() {
		const info = settingsInfo || { locale: { setting: null, languages: [] }, plugins: [], version: "", compactMode: "auto", pinShortcut: "Ctrl+Alt+Space" };
		const languageOptions = [[null, t("locale.system")]].concat((info.locale.languages || []).map((language) => [language.code, language.name]));
		const quiet = quietState(info);
		let html = "<div class=\"panel settings\"><div class=\"row head\"><button class=\"icon-btn\" data-action=\"back\" title=\"" + escape(t("preferences.back")) + "\">" + ICONS.back() + "</button><span class=\"title\">" + escape(t("preferences.title")) + "</span></div><div class=\"divider\"></div><div class=\"settings-body\">";
		html += claudeRow();
		html += property(t("preferences.language"), segmented("language", languageOptions, info.locale.setting || null), t("preferences.languageHint"));
		html += property(t("preferences.startup"), toggle("startup", info.startup), t("preferences.startupHint"));
		html += updateRows(info);
		html += property(t("preferences.answers"), toggle("answers", info.answers), t(info.answers ? "preferences.answersOn" : "preferences.answersOff"));
		html += property(t("preferences.hold"), info.answers ? segmented("holdSeconds", [30, 90, 180].map((seconds) => [seconds, duration(seconds * 1000)]), info.holdSeconds || 90) : "<span class=\"meta dim\">" + escape(duration((info.holdSeconds || 90) * 1000)) + "</span>", t(info.answers ? "preferences.holdHint" : "preferences.holdDisabled"), !info.answers);
		html += property(t("preferences.quiet"), segmented("quiet", [["off", t("preferences.quietOff")], ["hour", t("preferences.quietHour")], ["tomorrow", t("preferences.quietTomorrow")], ["always", t("preferences.quietAlways")]], quiet), quiet === "off" || quiet === "always" ? t("preferences.quietHint") : t("preferences.quietUntil", { time: tr.moment(info.quietUntil, nowMs()) }));
		html += property(t("preferences.game"), toggle("gameFollowOnly", !info.gameFollowOnly), t(info.gameFollowOnly ? "preferences.gameOff" : "preferences.gameOn"));
		html += property(t("preferences.gameSound"), toggle("gameSound", info.gameSound), t("preferences.gameSoundHint"));
		html += property(t("preferences.sounds"), toggle("sounds", Boolean(info.sounds)), t("preferences.soundsHint"));
		const terminals = info.terminals || [];
		const terminal = terminals.find((entry) => entry.id === info.terminal) || terminals[0];
		const next = terminals.length > 1 ? terminals[(terminals.indexOf(terminal) + 1) % terminals.length] : null;
		html += property(t("preferences.terminal"), terminal ? "<button class=\"shortcut\" data-setting=\"terminal\" data-value=\"" + escape(JSON.stringify(next ? next.id : terminal.id)) + "\" title=\"" + escape(t("preferences.terminalNext")) + "\"><span class=\"meta\" style=\"color: var(--text);\">" + escape(terminal.name) + "</span></button>" : "<span class=\"meta dim\">" + escape(t("preferences.terminalNone")) + "</span>", t("preferences.terminalHint"));
		const components = voiceComponents || [];
		const base = components.filter((component) => ["runtime", "parakeet-v3", "piper-fr", "kokoro-en"].includes(component.id));
		const baseInstalled = base.length > 0 && base.every((component) => component.installed);
		const baseSize = base.filter((component) => !component.installed).reduce((total, component) => total + component.size, 0);
		const installing = components.some((component) => component.installing);
		const progress = voiceProgress && voiceProgress.state === "downloading" ? batchPercent(voiceProgress) : null;
		const status = installing ? "<span class=\"meta\" data-voice-status style=\"color: var(--text);\">" + escape(t(voiceProgress && voiceProgress.state === "extracting" ? "preferences.voiceExtracting" : "preferences.voiceDownloading", { percent: progress === null ? 0 : progress })) + "</span>" : baseInstalled ? "<span class=\"meta\" style=\"color: var(--green);\">" + escape(t("preferences.voiceInstalled")) + "</span>" : "<button class=\"btn\" data-voice-install=\"base\">" + escape(t("preferences.voiceInstall", { size: Math.round(baseSize / 1048576) })) + "</button>";
		html += property(t("preferences.voice"), status, t(voiceError ? "preferences.voiceError" : "preferences.voiceHint"));
		const whisper = components.find((component) => component.id === "whisper-turbo");
		html += property(t("preferences.voiceEngine"), segmented("voiceEngine", [["parakeet", t("preferences.voiceParakeet")], ["whisper", t("preferences.voiceWhisper")]], info.voiceEngine || "parakeet"), t(info.voiceEngine === "whisper" && whisper && !whisper.installed ? "preferences.voiceWhisperMissing" : "preferences.voiceEngineHint", { size: whisper ? Math.round(whisper.size / 1048576) : 0 }));
		html += property(t("preferences.voiceCorrection"), segmented("voiceCorrection", [["preview", t("preferences.voicePreview")], ["auto", t("preferences.voiceAuto")], ["off", t("preferences.voiceOff")]], info.voiceCorrection || "preview"), t("preferences.voiceCorrectionHint"));
		html += property(t("preferences.voiceVocabulary"), "<input class=\"field\" data-vocabulary type=\"text\" spellcheck=\"false\" placeholder=\"" + escape(t("preferences.voiceVocabularyPlaceholder")) + "\" value=\"" + escape((info.voiceVocabulary || []).join(", ")) + "\">", t("preferences.voiceVocabularyHint"));
		const remoteBroken = ui.remoteHealth === "registry" || ui.remoteHealth === "prompt";
		html += property(t("preferences.remote"), toggle("remoteAuto", Boolean(info.remoteAuto) && !remoteBroken), t(remoteBroken ? "preferences.remoteBroken" : info.remoteAuto ? "preferences.remoteOn" : "preferences.remoteOff"), remoteBroken);
		html += property(t("preferences.answerKeys"), segmented("answerModifiers", [["Ctrl+Alt", t("keys.ctrl") + " " + t("keys.alt")], ["Ctrl+Shift", t("keys.ctrl") + " " + t("keys.shift")], ["Alt+Shift", t("keys.alt") + " " + t("keys.shift")]], info.answerModifiers || "Ctrl+Alt"), t("preferences.answerKeysHint"));
		html += property(t("preferences.compact"), segmented("compactMode", [["detailed", t("preferences.compactDetailed")], ["auto", t("preferences.compactAuto")], ["hidden", t("preferences.compactHidden")]], info.compactMode || "auto"), t({ detailed: "preferences.compactHint.detailed", auto: "preferences.compactHint.auto", hidden: "preferences.compactHint.hidden" }[info.compactMode || "auto"]));
		const plugins = info.plugins.length ? info.plugins.map((plugin) => "<span class=\"row plugin\">" + toggle("plugin:" + plugin.id, plugin.enabled && !plugin.crashed) + "<span class=\"meta\" style=\"color: var(--text);\">" + escape(plugin.name) + "</span><span class=\"meta dim grow\">" + escape(plugin.crashed ? t("extensions.state.crashed") : plugin.version) + "</span></span>").join("") : "<span class=\"meta dim\">" + escape(t("preferences.noPlugins")) + "</span>";
		html += property(t("preferences.plugins"), "<span class=\"plugins\">" + plugins + "</span>", t("preferences.pluginsHint"));
		const capturing = ui.capturingShortcut;
		const combo = capturing ? "<span class=\"kbd capture\">" + escape(t("preferences.shortcutPress")) + "</span>" : shortcutKeys(info.pinShortcut || "Ctrl+Alt+Space");
		html += property(t("preferences.shortcuts"), "<span class=\"meta\">" + escape(t("preferences.pinShortcut")) + "</span><button class=\"shortcut\" data-action=\"shortcut\" title=\"" + escape(t("preferences.shortcutChange")) + "\">" + combo + "</button>", t(info.shortcutError ? "preferences.shortcutTaken" : capturing ? "preferences.shortcutCapture" : "preferences.shortcutHint"));
		html += property(t("preferences.about"), "<span class=\"meta\">" + escape(t("preferences.version", { version: info.version })) + "</span><span class=\"meta dim\">" + escape(t("preferences.license")) + "</span><button class=\"link\" data-action=\"repository\">" + escape(t("preferences.repository")) + "</button><button class=\"link\" data-action=\"welcome\">" + escape(t("preferences.welcome")) + "</button>" + (tr.platform === "windows" ? "" : "<button class=\"link\" data-action=\"uninstall\">" + escape(t(uninstallArmed ? "preferences.uninstallConfirm" : "preferences.uninstall")) + "</button>"));
		return html + "</div></div>";
	}

	const RENDERERS = { compact: renderCompact, multi: renderMulti, done: renderDone, expanded: renderExpanded, permission: renderPermission, ask: renderAsk, notice: renderNotice, problem: renderProblem, game: renderGame, pluginAlert: renderPluginAlert, pluginNotice: renderPluginNotice, settings: renderSettings, voice: renderVoice, voiceConfirm: renderVoiceConfirm, reading: renderReading, readOffer: renderReadOffer, mini: renderMini, gamePrompt: renderGamePrompt, claude: renderClaude, news: renderNews };

	function createLayer(current) {
		const element = document.createElement("div");
		element.className = "layer";
		const size = SIZES[current.name];
		element.style.width = size.w ? size.w + "px" : "max-content";
		const renderer = RENDERERS[current.name];
		const html = renderer ? renderer(current) : "";
		element.innerHTML = html;
		island.appendChild(element);
		animateTrees(element);
		lockPhases(element);
		return { html, element, name: current.name, opacity: new Spring(0, 0.3, 1), since: nowMs() / 1000, w: SIZES[current.name].w, h: SIZES[current.name].h || 1 };
	}

	function measure(layer) {
		const size = SIZES[layer.name];
		if (size.h !== 0) {
			return size.h;
		}
		const display = island.style.display;
		island.style.display = "block";
		const measured = Math.ceil(layer.element.offsetHeight);
		island.style.display = display;
		return measured;
	}

	function measureWidth(layer) {
		const display = island.style.display;
		island.style.display = "block";
		const measured = layer.element.scrollWidth;
		island.style.display = display;
		return measured;
	}

	function sizeFor(current, layer) {
		const size = SIZES[current.name];
		const h = layer ? measure(layer) : size.h;
		return { w: size.w || Math.max(h, layer ? measureWidth(layer) : h), h, r: size.r, bounce: Boolean(size.bounce) };
	}

	function retarget(target, growing) {
		const response = growing ? 0.46 : 0.36;
		const damping = growing ? (target.bounce ? 0.72 : 0.82) : 0.94;
		width.tune(response, damping);
		height.tune(response, damping);
		radius.tune(response, 1);
		width.target = target.w;
		height.target = target.h;
		radius.target = target.r;
	}

	let peekZone = false;

	function measureMotion(element) {
		const rows = new Map([...element.querySelectorAll("[data-session]")].map((row) => [row.dataset.session, row.offsetTop]));
		const values = new Map([...element.querySelectorAll("[data-roll], [data-fill]")].map((node) => [(node.dataset.roll ? "roll:" + node.dataset.roll : "fill:" + node.dataset.fill), Number(node.dataset.percent)]));
		return { rows, values };
	}

	function playMotion(element, before) {
		const motion = window.HaloMotion;
		for (const row of element.querySelectorAll("[data-session]")) {
			const top = before.rows.get(row.dataset.session);
			if (top === undefined) {
				motion.appear(row);
			} else if (top !== row.offsetTop) {
				motion.play(row, [{ transform: "translateY(" + (top - row.offsetTop) + "px)" }, { transform: "none" }], motion.MOTION.base);
			}
		}
		for (const node of element.querySelectorAll("[data-roll]")) {
			const from = before.values.get("roll:" + node.dataset.roll);
			const to = Number(node.dataset.percent);
			if (from !== undefined && from !== to) {
				motion.roll(node, from, to, (value) => tr.number(Math.round(value) / 100, { style: "percent", maximumFractionDigits: 0 }));
			}
		}
		for (const node of element.querySelectorAll("[data-fill]")) {
			const from = before.values.get("fill:" + node.dataset.fill);
			const to = Number(node.dataset.percent);
			if (from !== undefined && from !== to && to > 0) {
				motion.play(node, [{ transform: "scaleX(" + Math.max(0, from / to) + ")" }, { transform: "none" }], motion.MOTION.slow);
			}
		}
	}

	function apply(next) {
		syncAnswerKeys(next);
		scheduleQuotaAlert(next);
		if (Boolean(next.calm) !== peekZone) {
			peekZone = Boolean(next.calm);
			invoke("peek_zone", { active: peekZone });
		}
		if (!["permission", "ask", "notice", "settings"].includes(next.name)) {
			setKeyboard(false);
		}
		const key = modeKey(next);
		const sameName = next.name === mode.name;
		mode = next;
		const visible = next.name !== "hidden";
		presence.target = visible ? 1 : 0;
		bubbleShow.target = next.name === "multi" ? 1 : 0;
		if (next.name === "multi") {
			bubble.innerHTML = next.nextItem ? pluginIcon(next.nextItem.icon || "dot", next.nextItem.tone) : sessionIcon(next.next);
			lockPhases(bubble);
		}
		const active = layers.find((layer) => layer.opacity.target === 1);
		if (sameName && active && key === currentKey) {
			const html = RENDERERS[next.name] ? RENDERERS[next.name](next) : "";
			if (html === active.html) {
				return;
			}
			active.html = html;
			const before = measureMotion(active.element);
			const scroller = active.element.querySelector(".settings-body");
			const scrolled = scroller ? scroller.scrollTop : 0;
			active.element.innerHTML = html;
			const restored = active.element.querySelector(".settings-body");
			if (restored) {
				restored.scrollTop = scrolled;
			}
			playMotion(active.element, before);
			animateTrees(active.element);
			lockPhases(active.element);
			const target = sizeFor(next, active);
			active.w = target.w;
			active.h = target.h;
			if (target.h !== height.target || target.w !== width.target) {
				retarget(target, target.w * target.h > width.target * height.target);
			}
			reportShape();
			wake();
			return;
		}
		currentKey = key;
		const previous = { w: width.target, h: height.target };
		for (const layer of layers) {
			layer.opacity.tune(0.14, 1);
			layer.opacity.target = 0;
			layer.element.classList.add("leaving");
		}
		let target;
		if (visible && next.name !== "idle") {
			const layer = createLayer(next);
			layer.opacity.tune(0.3, 1);
			layer.opacity.target = 1;
			layers.push(layer);
			target = sizeFor(next, layer);
			layer.w = target.w;
			layer.h = target.h;
		} else {
			target = sizeFor(next, null);
		}
		retarget(target, target.w * target.h > previous.w * previous.h);
		if (caption) {
			caption.textContent = params.get("caption") || "";
		}
		reportShape();
		wake();
	}

	function reportShape() {
		if (!tauri) {
			return;
		}
		const visible = presence.target > 0 || presence.value > 0.01;
		const extra = bubbleShow.target > 0 || bubbleShow.value > 0.01 ? 2 * (8 + 38) : 0;
		const w = visible ? Math.ceil(Math.max(width.value, width.target)) + extra : 0;
		const h = visible ? Math.ceil(Math.max(height.value, height.target)) : 0;
		const r = Math.round(Math.min(radius.target, h / 2));
		const box = w + "x" + h + "x" + r;
		if (box === reportedBox) {
			return;
		}
		const appearing = reportedBox === "" || reportedBox.startsWith("0x");
		reportedBox = box;
		const send = () => tauri.core.invoke("shape", { width: w, height: h, radius: r, top: 10 }).catch(() => {});
		if (appearing && w > 0) {
			requestAnimationFrame(() => requestAnimationFrame(send));
		} else {
			send();
		}
	}

	function render() {
		const active = layers.find((layer) => layer.opacity.target === 1);
		if (active && SIZES[active.name].h === 0) {
			const tall = measure(active);
			if (Math.abs(tall - height.target) > 0.5) {
				height.target = tall;
			}
		}
		if (active && SIZES[active.name].w === 0) {
			const wanted = Math.max(height.target, measureWidth(active));
			if (Math.abs(wanted - width.target) > 0.5) {
				width.target = wanted;
			}
		}
		const w = width.value;
		const h = height.value;
		const shown = Math.max(0, Math.min(1, presence.value));
		island.style.display = shown < 0.002 && presence.target === 0 ? "none" : "block";
		lockPhases(island);
		lockPhases(bubble);
		island.style.width = w + "px";
		island.style.height = h + "px";
		island.style.marginLeft = (-w / 2) + "px";
		const corner = Math.max(0, Math.min(radius.value, h / 2, w / 2));
		island.style.borderRadius = corner + "px";
		island.style.clipPath = "inset(0 round " + corner + "px)";
		island.style.opacity = shown;
		island.style.transform = "scale(" + (0.85 + 0.15 * shown) + ")";
		const now = nowMs() / 1000;
		for (const layer of layers) {
			const entering = layer.opacity.target === 1;
			const delay = entering ? 0.06 : 0;
			const fit = Math.max(0, Math.min(1, (Math.min(w / layer.w, h / layer.h) - 0.8) / 0.2));
			const visible = entering && now - layer.since < delay ? 0 : Math.max(0, Math.min(1, layer.opacity.value, fit));
			layer.element.style.opacity = visible;
			layer.element.style.transform = "translateX(-50%) scale(" + (0.94 + 0.06 * visible) + ")";
			layer.element.style.visibility = visible < 0.01 ? "hidden" : "visible";
			let index = 0;
			for (const row of layer.element.querySelectorAll("[data-row]")) {
				const local = Math.max(0, Math.min(1, (now - layer.since - 0.08 - index * 0.04) / 0.22));
				const eased = 1 - Math.pow(1 - local, 3);
				row.style.opacity = entering ? eased : "";
				row.style.transform = entering && eased < 1 ? "translateY(" + (6 * (1 - eased)) + "px)" : "";
				index++;
			}
		}
		const show = Math.max(0, Math.min(1, bubbleShow.value)) * shown;
		const offset = w / 2 + 8 + 19;
		bubble.style.transform = "translateX(" + (offset * show - 19) + "px) scale(" + (0.4 + 0.6 * show) + ")";
		bubble.style.opacity = Math.max(0, Math.min(1, show * 1.4 - 0.2));
		bubble.style.display = show < 0.002 && bubbleShow.target === 0 ? "none" : "flex";
	}

	function rowsAnimating() {
		const now = nowMs() / 1000;
		return layers.some((layer) => layer.opacity.target === 1 && now - layer.since < 0.6);
	}

	function step(dt) {
		for (const spring of springs) {
			spring.step(dt);
		}
		for (const layer of layers) {
			layer.opacity.step(dt);
		}
		layers = layers.filter((layer) => {
			if (layer.opacity.target === 0 && layer.opacity.value < 0.01) {
				layer.element.remove();
				return false;
			}
			return true;
		});
	}

	function settled() {
		return springs.every((spring) => spring.settled(0.01)) && layers.every((layer) => layer.opacity.settled(0.002)) && !rowsAnimating();
	}

	function frame(time) {
		const dt = Math.min(0.05, (time - last) / 1000);
		last = time;
		step(dt);
		render();
		if (settled()) {
			for (const spring of springs) {
				spring.snap();
			}
			render();
			animating = false;
			reportShape();
			return;
		}
		requestAnimationFrame(frame);
	}

	function wake() {
		scheduleTicker();
		if (animating || virtualNow !== null) {
			return;
		}
		animating = true;
		last = performance.now();
		requestAnimationFrame(frame);
	}

	let minuteTicker = 0;

	function scheduleMinuteTicker() {
		clearTimeout(minuteTicker);
		const elements = [...island.querySelectorAll("[data-reset]")];
		if (virtualNow !== null || mode.name === "hidden" || !elements.length) {
			return;
		}
		const now = Date.now();
		const wait = Math.min(...elements.map((element) => Math.max(0, Number(element.dataset.reset) - now) % 60000)) + 50;
		minuteTicker = setTimeout(() => {
			for (const element of island.querySelectorAll("[data-reset]")) {
				const text = tr.remaining(Number(element.dataset.reset) - nowMs());
				if (element.textContent !== text) {
					element.textContent = text;
				}
			}
			scheduleMinuteTicker();
		}, wait);
	}

	function scheduleTicker() {
		scheduleMinuteTicker();
		clearTimeout(ticker);
		if (virtualNow !== null || mode.name === "hidden" || !island.querySelector("[data-since]")) {
			return;
		}
		ticker = setTimeout(() => {
			for (const element of island.querySelectorAll("[data-since]")) {
				element.textContent = formatSince(Number(element.dataset.since), element.dataset.format);
			}
			scheduleTicker();
		}, 1000 - (Date.now() % 1000) + 5);
	}

	let lastPayload = "";

	function update(payload) {
		const signature = JSON.stringify([payload.surface, Object.assign({}, payload.snapshot, { now: 0 })]);
		if (signature === lastPayload) {
			return;
		}
		lastPayload = signature;
		snapshot = payload.snapshot;
		ui.surface = payload.surface;
		if (payload.snapshot && payload.snapshot.now && virtualNow === null) {
			clockOffset = 0;
		}
		const open = new Set();
		for (const session of snapshot ? snapshot.sessions : []) {
			if (session.blocking) {
				open.add(session.blocking.id);
			}
		}
		ui.dismissed = ui.dismissed.filter((id) => open.has(id));
		apply(derive());
	}

	let lastChange = 0;
	let changeKey = "";
	let retractTimer = 0;

	function detailKey(next) {
		const entries = next.active || [{ session: next.session, item: next.item }];
		return JSON.stringify(entries.map((entry) => entry.session ? [entry.session.id, entry.session.urgency, entry.session.activeAgents, entry.session.title] : entry.item ? [entry.item.plugin, entry.item.id, entry.item.urgency] : null));
	}

	let retractDue = 0;

	function retract(next) {
		if (!["compact", "multi"].includes(next.name)) {
			return next;
		}
		const key = detailKey(next);
		if (key !== changeKey) {
			changeKey = key;
			lastChange = nowMs();
		}
		const entries = next.active || [{ session: next.session, item: next.item }];
		const calm = entries.every((entry) => entry.item || entry.session.urgency === "working");
		const compactMode = settingsInfo ? settingsInfo.compactMode : "auto";
		if (!calm || compactMode === "detailed") {
			return next;
		}
		const left = lastChange + 5000 - nowMs();
		clearTimeout(retractTimer);
		if (left > 0) {
			if (virtualNow === null) {
				retractTimer = setTimeout(refresh, left + 20);
			} else {
				retractDue = nowMs() + left + 20;
			}
			return next;
		}
		const agents = entries.reduce((sum, entry) => sum + (entry.session ? entry.session.activeAgents : 0), 0);
		if (compactMode === "hidden" && !ui.peek) {
			return { name: "hidden", calm: true };
		}
		return { name: "mini", session: next.session, item: next.item, count: entries.length > 1 ? entries.length : agents };
	}

	function loadQuotaDismissed() {
		try {
			const saved = JSON.parse(localStorage.getItem("halo.quota.dismissed") || "[]");
			return Array.isArray(saved) ? saved.filter((key) => typeof key === "string") : [];
		} catch {
			return [];
		}
	}

	function dismissAlert(alert) {
		const key = alertKey(alert);
		if (!ui.dismissedAlerts.includes(key)) {
			ui.dismissedAlerts.push(key);
		}
		if (alert.kind !== "quotaHigh") {
			return;
		}
		try {
			localStorage.setItem("halo.quota.dismissed", JSON.stringify(ui.dismissedAlerts.filter((saved) => saved.startsWith("quotaHigh:")).slice(-20)));
		} catch {
			return;
		}
	}

	function scheduleQuotaAlert(next) {
		if (next.name !== "problem" || next.alert.kind !== "quotaHigh" || quotaTimers.has(alertKey(next.alert))) {
			return;
		}
		quotaTimers.set(alertKey(next.alert), setTimeout(() => {
			dismissAlert(next.alert);
			refresh();
		}, QUOTA_ALERT_MS));
	}

	function quotaChip() {
		const alert = snapshot ? snapshot.alerts.find((candidate) => candidate.kind === "quotaHigh") : null;
		if (!alert) {
			return "";
		}
		return "<span class=\"sep\"></span><span class=\"meta keep\" style=\"color: var(--amber);\" title=\"" + escape(limitTitle(alert)) + "\">" + escape(percentText(alert.percent || 0)) + "</span>";
	}

	function claudeDismissed() {
		try {
			return localStorage.getItem("halo.claude.dismissed") === claudeInfo.state;
		} catch {
			return false;
		}
	}

	function derive() {
		if (readActive() && !voiceActive() && ui.surface !== "gameAlert") {
			return { name: ui.read.state === "offer" ? "readOffer" : "reading" };
		}
		if (voiceActive() && ui.surface !== "gameAlert") {
			return { name: ui.voice.state === "confirm" ? "voiceConfirm" : "voice" };
		}
		if (ui.settings && snapshot && ui.surface === "island") {
			return { name: "settings" };
		}
		if (claudeInfo && claudeInfo.state !== "ready" && !claudeDismissed() && snapshot && ui.surface !== "gameAlert" && !snapshot.sessions.some((session) => session.blocking)) {
			return { name: "claude" };
		}
		if (settingsInfo && (settingsInfo.quietUntil === -1 || settingsInfo.quietUntil > nowMs()) && snapshot) {
			const quiet = Object.assign({}, ui, {
				dismissedAlerts: ui.dismissedAlerts.concat(snapshot.alerts.map(alertKey)),
				dismissedItems: (ui.dismissedItems || []).concat((snapshot.plugins || []).filter((item) => item.template === "alert").map(window.HaloMode.itemKey))
			});
			return retract(deriveMode(snapshot, quiet));
		}
		if (ui.surface === "island" && !ui.pinned && newsItems().length && retract(deriveMode(snapshot, Object.assign({}, ui, { hover: false }))).name === "idle") {
			return { name: "news" };
		}
		return retract(deriveMode(snapshot, ui));
	}

	function refresh() {
		apply(derive());
	}

	function invoke(command, args) {
		if (tauri) {
			return tauri.core.invoke(command, args || {}).catch(() => {});
		}
		return Promise.resolve();
	}

	island.addEventListener("mouseenter", () => {
		clearTimeout(hoverTimer);
		hoverTimer = setTimeout(() => {
			ui.hover = true;
			refresh();
		}, 250);
	});

	island.addEventListener("mouseleave", () => {
		clearTimeout(hoverTimer);
		hoverTimer = setTimeout(() => {
			ui.hover = false;
			refresh();
		}, 400);
		if (ui.peek) {
			clearTimeout(peekTimer);
			peekTimer = setTimeout(endPeek, 1500);
		}
	});

	let peekTimer = 0;

	function endPeek() {
		if (ui.hover) {
			peekTimer = setTimeout(endPeek, 1500);
			return;
		}
		ui.peek = false;
		refresh();
	}

	function startPeek() {
		ui.peek = true;
		clearTimeout(peekTimer);
		peekTimer = setTimeout(endPeek, 4000);
		refresh();
	}

	let keyboard = false;

	function setKeyboard(enabled) {
		if (keyboard === enabled) {
			return;
		}
		keyboard = enabled;
		invoke("keyboard", { enabled });
	}

	document.addEventListener("keydown", (event) => {
		if (keyboard && mode.name === "settings" && ui.capturingShortcut) {
			event.preventDefault();
			const name = event.code === "Space" ? "Space" : /^Key[A-Z]$/.test(event.code) ? event.code.slice(3) : /^Digit[0-9]$/.test(event.code) ? event.code.slice(5) : /^F([1-9]|1[0-9]|2[0-4])$/.test(event.code) ? event.code : null;
			if (event.key === "Escape" || name) {
				ui.capturingShortcut = false;
				const modifiers = [event.ctrlKey && "Ctrl", event.altKey && "Alt", event.shiftKey && "Shift", event.metaKey && "Win"].filter(Boolean);
				if (name && modifiers.length && !(modifiers.length === 1 && modifiers[0] === "Shift")) {
					invoke("set_setting", { key: "pinShortcut", value: modifiers.concat(name).join("+") }).then((info) => {
						if (info) {
							settingsInfo = info;
						}
						currentKey = "";
						refresh();
					});
				} else {
					currentKey = "";
					refresh();
				}
			}
			return;
		}
		if (keyboard && mode.name === "settings" && event.key === "Escape") {
			handleAction("back");
			return;
		}
		if (!keyboard || !mode.session || !mode.session.blocking) {
			return;
		}
		const blocking = mode.session.blocking;
		if (event.key === "Escape") {
			handleAction("terminal");
			return;
		}
		if (mode.name !== "ask" || !blocking.answerable) {
			return;
		}
		const question = blocking.toolInput.questions[0];
		const index = Number(event.key) - 1;
		if (index >= 0 && index < Math.min(9, (question.options || []).length)) {
			const current = ui.selections[blocking.id] || [];
			ui.selections[blocking.id] = question.multiSelect ? (current.includes(index) ? current.filter((value) => value !== index) : current.concat(index)) : [index];
			apply(mode);
		} else if (event.key === "Enter" && (ui.selections[blocking.id] || []).length) {
			handleAction("answer");
		}
	});

	island.addEventListener("click", (event) => {
		if (["permission", "ask", "notice", "settings"].includes(mode.name)) {
			setKeyboard(true);
		}
		const option = event.target.closest("[data-option].answerable");
		if (option && mode.session && mode.session.blocking) {
			const id = mode.session.blocking.id;
			const index = Number(option.dataset.option);
			const question = mode.session.blocking.toolInput.questions[0];
			const current = ui.selections[id] || [];
			ui.selections[id] = question.multiSelect ? (current.includes(index) ? current.filter((value) => value !== index) : current.concat(index)) : [index];
			apply(mode);
			return;
		}
		const keyChoice = event.target.closest("[data-answer-key]");
		if (keyChoice) {
			answerKey(Number(keyChoice.dataset.answerKey));
			return;
		}
		const setting = event.target.closest("[data-setting]");
		if (setting) {
			changeSetting(setting);
			return;
		}
		const pluginAction = event.target.closest("[data-plugin-action]");
		if (pluginAction) {
			invoke("plugin_action", { plugin: pluginAction.dataset.plugin, item: pluginAction.dataset.item, action: pluginAction.dataset.pluginAction });
			return;
		}
		const action = event.target.closest("[data-action]");
		if (action) {
			handleAction(action.dataset.action);
			return;
		}
		if (event.target.closest("[data-read-stop]")) {
			invoke("voice_read_stop");
			return;
		}
		const readChoice = event.target.closest("[data-read-choice]");
		if (readChoice) {
			const scope = readChoice.closest(".alert");
			window.HaloMotion.confirm(readChoice, scope ? [...scope.querySelectorAll("[data-read-choice]")].filter((element) => element !== readChoice) : []);
			invoke("voice_read_choice", { choice: readChoice.dataset.readChoice });
			return;
		}
		if (event.target.closest("[data-voice-install]")) {
			voiceError = false;
			voiceBatch = (voiceComponents || []).filter((component) => ["runtime", "parakeet-v3", "piper-fr", "kokoro-en"].includes(component.id) && !component.installed).map((component) => ({ id: component.id, size: component.size }));
			invoke("voice_install", { ids: voiceBatch.map((entry) => entry.id) }).then(loadVoiceStatus);
			return;
		}
		const voiceSend = event.target.closest("[data-voice-send]");
		if (voiceSend) {
			const scope = voiceSend.closest(".voice-confirm");
			const others = scope ? [...scope.querySelectorAll("[data-voice-send]")].filter((element) => element !== voiceSend) : [];
			invoke("voice_send", { choice: voiceSend.dataset.voiceSend });
			window.HaloMotion.confirm(voiceSend, others);
			return;
		}
		const remote = event.target.closest("[data-remote]");
		if (remote) {
			toggleRemote(remote.dataset.remote, remote);
			return;
		}
		const row = event.target.closest("[data-session]");
		if (row) {
			focusSession(row.dataset.session, row);
			return;
		}
		if (event.target.closest("[data-toggle]")) {
			ui.pinned = !ui.pinned;
			refresh();
		}
	});

	function shake(element) {
		window.HaloMotion.shake(element);
	}

	function focusSession(sessionId, element) {
		invoke("focus_session", { sessionId }).then((focused) => {
			if (focused === false) {
				shake(element);
			}
		});
	}

	function loadSettings() {
		loadVoiceStatus();
		invoke("settings_info").then((info) => {
			if (info) {
				settingsInfo = info;
				window.HaloMotion.setSounds(info.sounds);
				if (mode.name === "settings") {
					apply(mode);
				}
			}
		});
	}

	island.addEventListener("change", (event) => {
		const field = event.target.closest("[data-vocabulary]");
		if (field) {
			invoke("set_setting", { key: "voiceVocabulary", value: field.value }).then((info) => {
				if (info) {
					settingsInfo = info;
				}
			});
		}
	});

	function changeSetting(element) {
		const key = element.dataset.setting === "quiet" ? "quietUntil" : element.dataset.setting;
		const parsed = JSON.parse(element.dataset.value);
		const value = element.dataset.setting === "quiet" ? quietUntil(parsed) : element.dataset.setting === "gameFollowOnly" ? !parsed : parsed;
		if (key === "voiceEngine" && value === "whisper" && voiceComponents && voiceComponents.some((component) => component.id === "whisper-turbo" && !component.installed)) {
			invoke("voice_install", { ids: ["whisper-turbo"] }).then(loadVoiceStatus);
		}
		const call = key === "language" ? invoke("set_language", { language: value }).then((info) => info && applyLocale(info).then(() => invoke("settings_info"))) : invoke("set_setting", { key, value });
		call.then((info) => {
			if (info) {
				settingsInfo = info;
				currentKey = "";
				refresh();
			} else {
				shake(element);
			}
		});
	}

	function handleAction(action) {
		const session = mode.session;
		if (action === "pin") {
			ui.pinned = !ui.pinned;
			refresh();
			return;
		}
		if (action === "claudeHelp") {
			invoke("claude_help");
			return;
		}
		if (action === "claudeDismiss") {
			try {
				localStorage.setItem("halo.claude.dismissed", claudeInfo.state);
			} catch {
				claudeInfo = Object.assign({}, claudeInfo, { state: "ready" });
			}
			refresh();
			return;
		}
		if (action === "repository") {
			invoke("open_repository");
			return;
		}
		if (action === "welcome") {
			invoke("welcome_open");
			return;
		}
		if (action === "uninstall") {
			if (uninstallArmed) {
				invoke("uninstall");
				return;
			}
			uninstallArmed = true;
			refresh();
			setTimeout(() => {
				uninstallArmed = false;
				refresh();
			}, 4000);
			return;
		}
		if (action === "newsDone" || action === "newsOpen") {
			invoke("update_news_done", { open: action === "newsOpen" });
			updateStatus = Object.assign({}, updateStatus, { news: null });
			refresh();
			return;
		}
		if (action === "updateCheck" || action === "updateInstall") {
			invoke(action === "updateCheck" ? "update_check" : "update_install");
			return;
		}
		if (action === "shortcut") {
			ui.capturingShortcut = !ui.capturingShortcut;
			setKeyboard(ui.capturingShortcut);
			currentKey = "";
			refresh();
			return;
		}
		if (action === "settings") {
			ui.settings = true;
			loadSettings();
			refresh();
			return;
		}
		if (action === "back") {
			ui.settings = false;
			refresh();
			return;
		}
		if (action === "dismiss" && mode.item) {
			ui.dismissedItems.push(window.HaloMode.itemKey(mode.item));
			refresh();
			return;
		}
		if (action === "dismissAlert" && mode.alert) {
			dismissAlert(mode.alert);
			refresh();
			return;
		}
		if (action === "details") {
			if (mode.alert) {
				dismissAlert(mode.alert);
			}
			ui.pinned = true;
			refresh();
			return;
		}
		if (!session) {
			return;
		}
		const blocking = session.blocking;
		if (action === "terminal") {
			focusSession(session.id, island);
			if (blocking) {
				invoke("answer", { blockingId: blocking.id, decision: "terminal", answers: null });
				ui.dismissed.push(blocking.id);
				refresh();
			}
			return;
		}
		if (!blocking) {
			return;
		}
		const layer = layers.find((entry) => entry.opacity.target === 1);
		const scope = layer ? layer.element : island;
		const chosen = action === "answer" ? scope.querySelector("[data-action=answer]") : scope.querySelector("[data-action=" + action + "]");
		const others = [...scope.querySelectorAll(".actions .btn, .option")].filter((element) => element !== chosen && !(action === "answer" && element.classList.contains("selected")));
		if (action === "answer") {
			const question = blocking.toolInput.questions[0];
			const labels = (ui.selections[blocking.id] || []).map((index) => question.options[index].label);
			invoke("answer", { blockingId: blocking.id, decision: "answer", answers: { [question.question]: labels.join(", ") } });
		} else {
			invoke("answer", { blockingId: blocking.id, decision: action, answers: null });
		}
		window.HaloMotion.confirm(chosen, others).then(() => {
			ui.dismissed.push(blocking.id);
			refresh();
		});
	}

	window.HaloIsland = {
		update,
		remoteEvent,
		voiceEvent,
		installEvent,
		setVoiceStatus(components) {
			voiceComponents = components;
			refresh();
		},
		readEvent,
		askRemote(sessionId) {
			ui.remoteConfirm = sessionId;
			refresh();
		},
		setRemoteHealth(health) {
			ui.remoteHealth = health;
			refresh();
		},
		togglePin() {
			ui.pinned = !ui.pinned;
			refresh();
		},
		advance(dt) {
			virtualNow += dt * 1000;
			if (retractDue && virtualNow >= retractDue) {
				retractDue = 0;
				refresh();
			}
			step(dt);
			render();
		},
		settle() {
			for (let i = 0; i < 240; i++) {
				window.HaloIsland.advance(1 / 60);
			}
		},
		setVirtualClock(value) {
			virtualNow = value;
		},
		openSettings(value) {
			ui.settings = Boolean(value);
			refresh();
		},
		refresh() {
			refresh();
		},
		setHover(value) {
			ui.hover = value;
			refresh();
		},
		state() {
			return { mode: mode.name, width: width.value, height: height.value, radius: Math.max(0, Math.min(radius.value, height.value / 2, width.value / 2)), presence: Math.max(0, Math.min(1, presence.value)), bubble: Math.max(0, Math.min(1, bubbleShow.value)) };
		}
	};

	async function applyLocale(info) {
		languages = info.languages || [];
		languageSetting = info.setting || null;
		tr = await loadTranslator([resolveLanguage(info.language, languages.map((language) => language.code).concat("en"))]);
		const pluginLocales = await invoke("plugin_locales");
		for (const [plugin, catalogs] of Object.entries(pluginLocales || {})) {
			tr.register(plugin, catalogs);
		}
		document.documentElement.lang = tr.language;
		currentKey = "";
		refresh();
	}

	document.fonts.ready.then(async () => {
		width.snap();
		height.snap();
		radius.snap();
		render();
		if (tauri) {
			const info = await invoke("locale_info");
			if (info) {
				await applyLocale(info);
			}
			tauri.event.listen("halo://language", (event) => applyLocale(event.payload));
			tauri.event.listen("halo://sounds", (event) => window.HaloMotion.setSounds(event.payload));
			tauri.event.listen("halo://settings", (event) => {
				settingsInfo = event.payload;
				window.HaloMotion.setSounds(settingsInfo.sounds);
				refresh();
			});
			loadSettings();
			invoke("update_status").then((status) => {
				updateStatus = status;
				refresh();
			});
			tauri.event.listen("halo://update", (event) => {
				updateStatus = event.payload;
				refresh();
			});
			tauri.event.listen("halo://plugins", async () => applyLocale(await invoke("locale_info")));
		} else {
			loadVoiceStatus();
			tr = await loadTranslator([params.get("lang"), navigator.language]);
			settingsInfo = (window.HaloDemo && window.HaloDemo.settings) || null;
			for (const [plugin, catalogs] of Object.entries((window.HaloDemo && window.HaloDemo.pluginLocales) || {})) {
				tr.register(plugin, catalogs);
			}
			document.documentElement.lang = tr.language;
		}
		window.HaloIsland.t = t;
		if (tauri && params.has("live-demo")) {
			tauri.event.listen("halo://demo", (event) => window.HaloDemo.show(window.HaloIsland, event.payload));
			tauri.event.listen("halo://fullscreen", (event) => window.HaloDemo.setFullscreen(window.HaloIsland, event.payload));
			tauri.event.listen("halo://pin", () => window.HaloIsland.togglePin());
			invoke("ready");
		} else if (tauri) {
			tauri.event.listen("halo://snapshot", (event) => update(event.payload));
			tauri.event.listen("halo://answer-key", (event) => answerKey(Number(event.payload)));
			tauri.event.listen("halo://claude", (event) => {
				claudeInfo = event.payload;
				refresh();
			});
			tauri.event.listen("halo://open-settings", () => window.HaloIsland.openSettings(true));
			tauri.event.listen("halo://remote", (event) => remoteEvent(event.payload));
			tauri.event.listen("halo://voice", (event) => voiceEvent(event.payload));
			tauri.event.listen("halo://read", (event) => readEvent(event.payload));
			tauri.event.listen("halo://voice-install", (event) => installEvent(event.payload));
			tauri.event.listen("halo://remote-health", (event) => {
				ui.remoteHealth = event.payload;
				refresh();
			});
			invoke("remote_health").then((health) => {
				if (health) {
					ui.remoteHealth = health;
					refresh();
				}
			});
			invoke("claude_status").then((info) => {
				if (info) {
					claudeInfo = info;
					refresh();
				}
			});
			tauri.event.listen("halo://peek", startPeek);
			tauri.event.listen("halo://pin", () => window.HaloIsland.togglePin());
			invoke("ready");
		} else if (window.HaloDemo) {
			window.HaloDemo.start(window.HaloIsland, params);
		}
		window.__ready = true;
	});
})();