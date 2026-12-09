(function () {
	const { Translator, loadTranslator } = window.HaloI18n;
	const tauri = window.__TAURI__ || null;
	const params = new URLSearchParams(location.search);
	const bar = document.getElementById("bar");
	const PREFIXES = { ">": "commands", "@": "projects", "#": "history", "?": "help" };
	const INSTALL_COMMAND = "irm https://claude.ai/install.ps1 | iex";
	const UPDATE_COMMAND = "claude update";
	const HISTORY_LIMIT = 50;
	const IMAGES = { bytes: 5 * 1024 * 1024, count: 20, pixels: 8000, shown: 4 };
	const EFFORTS = { low: "bar.effort.low", medium: "bar.effort.medium", high: "bar.effort.high", xhigh: "bar.effort.xhigh", max: "bar.effort.max" };

	let tr = new Translator("en", {});
	let data = { sessions: [], history: [], projects: [], claude: { state: "ready" }, shortcut: "", now: Date.now() };
	let state = fresh();
	let conversation = null;
	let images = [];
	let choice = { model: null, effort: null };
	let catalog = [];
	let pluginResults = { query: null, list: [] };
	const timers = { search: null, complete: null };

	function fresh() {
		return { query: "", prefix: null, selected: 0, panel: false, panelSelected: 0, recall: -1, view: "list", picker: false, pickerModel: 0, pickerEffort: 0, promotion: null, form: null, source: null, pview: null };
	}

	const t = (key, values) => tr.t(key, values);
	const escape = (text) => String(text === null || text === undefined ? "" : text).replace(/[&<>"']/g, (character) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", "\"": "&quot;", "'": "&#39;" })[character]);
	const fold = (text) => String(text || "").normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase();

	const svg = (body) => "<svg class=\"icon\" viewBox=\"0 0 16 16\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.5\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\">" + body + "</svg>";
	const ICONS = {
		logo: () => svg("<rect x=\"1.75\" y=\"2.75\" width=\"12.5\" height=\"10.5\" rx=\"3\"/><rect x=\"5\" y=\"5\" width=\"6\" height=\"2\" rx=\"1\" fill=\"currentColor\" stroke=\"none\"/>"),
		search: () => svg("<circle cx=\"7\" cy=\"7\" r=\"4.25\"/><path d=\"M10.25 10.25 L13.5 13.5\"/>"),
		chat: () => svg("<path d=\"M3 3.5 H13 V10.5 H8.6 L5.6 13 V10.5 H3 Z\"/>"),
		stop: () => svg("<circle cx=\"8\" cy=\"8\" r=\"6.25\"/><rect x=\"5.75\" y=\"5.75\" width=\"4.5\" height=\"4.5\" rx=\"0.75\" fill=\"currentColor\" stroke=\"none\"/>"),
		gauge: () => svg("<path d=\"M2.6 11.5 A5.75 5.75 0 1 1 13.4 11.5\"/><path d=\"M8 9.2 L11 6.2\"/>"),
		terminal: () => svg("<rect x=\"1.75\" y=\"2.75\" width=\"12.5\" height=\"10.5\" rx=\"2\"/><path d=\"M4.75 6.5 L6.75 8 L4.75 9.5 M8.25 10 H11\"/>"),
		folder: () => svg("<path d=\"M2 4.5 C2 3.95 2.45 3.5 3 3.5 H6.2 L7.7 5 H13 C13.55 5 14 5.45 14 6 V12 C14 12.55 13.55 13 13 13 H3 C2.45 13 2 12.55 2 12 Z\"/>"),
		clock: () => svg("<circle cx=\"8\" cy=\"8\" r=\"6\"/><path d=\"M8 4.75 V8 L10.25 9.5\"/>"),
		command: () => svg("<rect x=\"2\" y=\"2\" width=\"12\" height=\"12\" rx=\"3\"/><path d=\"M6.5 5.5 L9 8 L6.5 10.5\"/>"),
		gear: () => svg("<circle cx=\"8\" cy=\"8\" r=\"2.1\"/><path d=\"M8 1.75 V3.25 M8 12.75 V14.25 M14.25 8 H12.75 M3.25 8 H1.75 M12.42 3.58 L11.36 4.64 M4.64 11.36 L3.58 12.42 M12.42 12.42 L11.36 11.36 M4.64 4.64 L3.58 3.58\"/><circle cx=\"8\" cy=\"8\" r=\"4.6\"/>"),
		pause: () => svg("<circle cx=\"8\" cy=\"8\" r=\"6.25\"/><path d=\"M6.5 6 V10 M9.5 6 V10\"/>"),
		bell: () => svg("<path d=\"M4 11 V7.5 C4 5.3 5.8 3.5 8 3.5 C10.2 3.5 12 5.3 12 7.5 V11 L13 12 H3 Z M6.75 13.5 H9.25\"/>"),
		pin: () => svg("<path d=\"M9.5 2.5 L13.5 6.5 L11 7.5 L8.5 10 L8.5 12.5 L3.5 7.5 L6 7.5 L8.5 5 Z M5.75 10.25 L2.5 13.5\"/>"),
		help: () => svg("<circle cx=\"8\" cy=\"8\" r=\"6.25\"/><path d=\"M6.3 6.4 C6.3 5.4 7.1 4.8 8 4.8 C8.9 4.8 9.7 5.4 9.7 6.3 C9.7 7.4 8 7.5 8 8.8\"/><circle cx=\"8\" cy=\"11\" r=\"0.4\" fill=\"currentColor\"/>"),
		hash: () => svg("<path d=\"M6 2.5 L5 13.5 M11 2.5 L10 13.5 M2.75 6 H13.5 M2.5 10 H13.25\"/>"),
		at: () => svg("<circle cx=\"8\" cy=\"8\" r=\"2.5\"/><path d=\"M10.5 8 V9 C10.5 10.1 11.15 10.75 12 10.75 C13.1 10.75 14 9.75 14 8 C14 4.69 11.31 2 8 2 C4.69 2 2 4.69 2 8 C2 11.31 4.69 14 8 14 C9.1 14 10.1 13.7 10.95 13.2\"/>"),
		close: () => svg("<path d=\"M5 5 L11 11 M11 5 L5 11\"/>"),
		copy: () => svg("<rect x=\"5\" y=\"5\" width=\"8.5\" height=\"8.5\" rx=\"1.75\"/><path d=\"M11 5 V3.75 C11 3.06 10.44 2.5 9.75 2.5 H3.75 C3.06 2.5 2.5 3.06 2.5 3.75 V9.75 C2.5 10.44 3.06 11 3.75 11 H5\"/>"),
		remote: () => svg("<rect x=\"4.75\" y=\"1.75\" width=\"6.5\" height=\"12.5\" rx=\"1.6\"/><path d=\"M7.1 11.9 H8.9\"/>"),
		mic: () => svg("<rect x=\"5.75\" y=\"1.75\" width=\"4.5\" height=\"8\" rx=\"2.25\" fill=\"currentColor\"/><path d=\"M3.5 7.5 C3.5 10 5.5 12 8 12 C10.5 12 12.5 10 12.5 7.5 M8 12 V14.25\"/>"),
		key: () => svg("<circle cx=\"5.5\" cy=\"10.5\" r=\"3\"/><path d=\"M7.6 8.4 L13.25 2.75 M11 5 L12.75 6.75 M9.5 6.5 L10.75 7.75\"/>"),
		download: () => svg("<path d=\"M8 2.5 V10 M4.75 7 L8 10.25 L11.25 7 M3 13.25 H13\"/>"),
		check: () => svg("<circle cx=\"8\" cy=\"8\" r=\"6.25\"/><path d=\"M5.3 8.2 L7.2 10 L10.8 6.2\"/>"),
		warn: () => svg("<path d=\"M8 2 L14.5 13.5 H1.5 Z\"/><path d=\"M8 6.4 V9.4\"/><circle cx=\"8\" cy=\"11.5\" r=\"0.6\"/>"),
		plan: () => svg("<rect x=\"3\" y=\"2.75\" width=\"10\" height=\"11\" rx=\"2\"/><path d=\"M5.75 6.5 H10.25 M5.75 9.5 H9\"/>"),
		dot: () => svg("<circle cx=\"8\" cy=\"8\" r=\"3\" fill=\"currentColor\" stroke=\"none\"/>"),
		table: () => svg("<rect x=\"2\" y=\"2.75\" width=\"12\" height=\"10.5\" rx=\"2\"/><path d=\"M2 6.25 H14 M2 9.75 H14 M6.5 6.25 V13.25\"/>"),
		list: () => svg("<path d=\"M6 4.5 H13.5 M6 8 H13.5 M6 11.5 H13.5\"/><circle cx=\"3\" cy=\"4.5\" r=\"0.6\"/><circle cx=\"3\" cy=\"8\" r=\"0.6\"/><circle cx=\"3\" cy=\"11.5\" r=\"0.6\"/>"),
		form: () => svg("<rect x=\"2\" y=\"3\" width=\"12\" height=\"4\" rx=\"1.25\"/><rect x=\"2\" y=\"9\" width=\"12\" height=\"4\" rx=\"1.25\"/>"),
		detail: () => svg("<path d=\"M4 2 H9.5 L12.5 5 V14 H4 Z M9.25 2.25 V5.25 H12.25 M6.25 8.25 H10.25 M6.25 11 H9.25\"/>"),
		spinner: () => "<svg class=\"icon spin\" viewBox=\"0 0 16 16\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.6\" stroke-linecap=\"round\" style=\"color: var(--text)\" aria-hidden=\"true\"><path d=\"M8 4.8 L8 1.8\" stroke-opacity=\"1\"/><path d=\"M5.74 5.74 L3.62 3.62\" stroke-opacity=\"0.89\"/><path d=\"M4.8 8 L1.8 8\" stroke-opacity=\"0.78\"/><path d=\"M5.74 10.26 L3.62 12.38\" stroke-opacity=\"0.67\"/><path d=\"M8 11.2 L8 14.2\" stroke-opacity=\"0.56\"/><path d=\"M10.26 10.26 L12.38 12.38\" stroke-opacity=\"0.45\"/><path d=\"M11.2 8 L14.2 8\" stroke-opacity=\"0.34\"/><path d=\"M10.26 5.74 L12.38 3.62\" stroke-opacity=\"0.23\"/></svg>",
		question: () => "<svg class=\"icon\" viewBox=\"0 0 16 16\" style=\"color: var(--accent)\" aria-hidden=\"true\"><circle cx=\"8\" cy=\"8\" r=\"6.25\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.5\"/><path d=\"M6.3 6.4 C6.3 5.4 7.1 4.8 8 4.8 C8.9 4.8 9.7 5.4 9.7 6.3 C9.7 7.4 8 7.5 8 8.8\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.5\" stroke-linecap=\"round\"/><circle cx=\"8\" cy=\"11\" r=\"0.95\" fill=\"currentColor\"/></svg>",
		shield: () => "<svg class=\"icon\" viewBox=\"0 0 16 16\" style=\"color: var(--amber)\" aria-hidden=\"true\"><path d=\"M8 1.6 L13.4 3.6 V7.6 C13.4 10.9 11.1 13.3 8 14.4 C4.9 13.3 2.6 10.9 2.6 7.6 V3.6 Z\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.5\" stroke-linejoin=\"round\"/><path d=\"M8 5.4 V8.6\" stroke=\"currentColor\" stroke-width=\"1.5\" stroke-linecap=\"round\"/><circle cx=\"8\" cy=\"10.9\" r=\"0.9\" fill=\"currentColor\"/></svg>"
	};

	const keys = (list) => "<span class=\"keys\">" + list.map((key) => "<span class=\"kbd\">" + escape(key) + "</span>").join("") + "</span>";

	function highlight(text, query) {
		const plain = String(text || "");
		const needle = fold(query).trim();
		if (!needle) {
			return escape(plain);
		}
		const index = fold(plain).indexOf(needle);
		if (index < 0) {
			return escape(plain);
		}
		return escape(plain.slice(0, index)) + "<mark>" + escape(plain.slice(index, index + needle.length)) + "</mark>" + escape(plain.slice(index + needle.length));
	}

	function since(timestamp) {
		return timestamp ? tr.ago(Math.max(0, data.now - timestamp)) : "";
	}

	function folderName(path) {
		return String(path || "").replace(/[\\/]+$/, "").split(/[\\/]/).pop();
	}

	function commands() {
		return [
			{ id: "settings", icon: ICONS.gear(), title: t("bar.command.settings"), sub: t("bar.command.settingsHint") },
			{ id: "pinIsland", icon: ICONS.pin(), title: t("bar.command.pin"), sub: t("bar.command.pinHint") },
			{ id: "pauseHour", icon: ICONS.pause(), title: t("bar.command.pause"), sub: t("bar.command.pauseHint") },
			{ id: "resumeNotifications", icon: ICONS.bell(), title: t("bar.command.resume"), sub: t("bar.command.resumeHint") }
		].map((command) => Object.assign(command, { kind: "command", primary: { label: t("bar.action.run"), run: () => runAction(command.id) }, more: [] }));
	}

	function sessionItems() {
		return data.sessions.map((session) => ({
			kind: "session",
			icon: session.waiting ? ICONS.shield() : session.urgency === "working" ? ICONS.spinner() : ICONS.terminal(),
			title: session.title,
			sub: [session.project, session.activeAgents > 0 ? t("bar.session.agents", { count: session.activeAgents }) : null].filter(Boolean).join(" · "),
			meta: session.waiting ? t("bar.session.waiting") : since(session.since),
			tone: session.waiting ? "amber" : null,
			primary: { label: t("bar.action.terminal"), run: () => runAction("focusSession", session.id) },
			more: [
				session.cwd && { icon: ICONS.folder(), label: t("bar.action.openFolder"), run: () => runAction("openFolder", null, session.cwd) },
				{ icon: ICONS.copy(), label: t("bar.action.copyId"), run: () => copy(session.id) }
			].filter(Boolean)
		}));
	}

	function historyItems() {
		const live = new Set(data.sessions.map((session) => session.id));
		return data.history.filter((entry) => !live.has(entry.sessionId)).map((entry) => ({
			kind: "history",
			icon: ICONS.clock(),
			title: entry.title,
			sub: folderName(entry.cwd),
			meta: since(entry.modified),
			primary: { label: t("bar.action.resume"), run: () => runAction("resume", entry.sessionId, entry.cwd), disabled: !entry.cwd || data.claude.state === "missing" },
			more: [
				entry.cwd && { icon: ICONS.folder(), label: t("bar.action.openFolder"), run: () => runAction("openFolder", null, entry.cwd) },
				{ icon: ICONS.copy(), label: t("bar.action.copyId"), run: () => copy(entry.sessionId) }
			].filter(Boolean)
		}));
	}

	function projectItems() {
		return data.projects.map((path) => ({
			kind: "project",
			icon: ICONS.folder(),
			title: folderName(path),
			sub: path,
			primary: { label: t("bar.action.openFolder"), run: () => runAction("openFolder", null, path) },
			more: [{ icon: ICONS.copy(), label: t("bar.action.copyPath"), run: () => copy(path) }]
		}));
	}

	function claudeItems(query) {
		const ready = data.claude && data.claude.state === "ready";
		const items = [];
		if (query.trim() || images.length) {
			items.push({ kind: "ask", icon: ICONS.chat(), title: t("bar.ask.title"), sub: query.trim() || t("bar.images.count", { count: images.length }), primary: { label: t("bar.ask.action"), run: () => startQuestion(query.trim()), disabled: !ready }, more: [] });
		}
		if (conversation) {
			items.push({ kind: "answer", icon: conversation.status === "streaming" ? ICONS.spinner() : ICONS.chat(), title: conversation.turns[0].text || t("bar.images.count", { count: (conversation.turns[0].images || []).length }), sub: t("bar.ask.current"), primary: { label: t("bar.ask.open"), run: () => showAnswer() }, more: [] });
		}
		return items;
	}

	function helpItems() {
		return [
			{ key: [">"], title: t("bar.help.commands"), prefix: ">" },
			{ key: ["@"], title: t("bar.help.projects"), prefix: "@" },
			{ key: ["#"], title: t("bar.help.history"), prefix: "#" },
			{ key: [t("bar.key.ctrl"), "K"], title: t("bar.help.actions") },
			{ key: ["↑", "↓"], title: t("bar.help.move") },
			{ key: [t("bar.key.esc")], title: t("bar.help.back") }
		].map((entry) => ({ kind: "help", keycol: entry.key, title: entry.title, primary: { label: t("bar.action.use"), run: () => entry.prefix && setPrefix(entry.prefix), disabled: !entry.prefix }, more: [] }));
	}

	function matches(item, query) {
		const needle = fold(query).trim();
		if (!needle) {
			return true;
		}
		const haystack = fold(item.title + " " + (item.sub || ""));
		return needle.split(/\s+/).every((word) => haystack.includes(word));
	}

	function rank(item, query) {
		const needle = fold(query).trim();
		return fold(item.title).startsWith(needle) ? 0 : 1;
	}

	function groups() {
		const query = state.query;
		const filter = (items, limit) => items.filter((item) => matches(item, query)).sort((left, right) => rank(left, query) - rank(right, query)).slice(0, limit);
		switch (PREFIXES[state.prefix]) {
			case "commands": return [{ label: t("bar.group.commands"), items: filter(commands().concat(pluginCommandItems(), pluginViewItems()), 80) }];
			case "projects": return [{ label: t("bar.group.projects"), items: filter(projectItems(), 50) }];
			case "history": return [{ label: t("bar.group.sessions"), items: filter(sessionItems(), 50) }, { label: t("bar.group.history"), items: filter(historyItems(), 80) }];
			case "help": return [{ label: t("bar.group.help"), items: helpItems().concat(sourceHelpItems()) }];
		}
		if (state.source) {
			return resultGroups(50);
		}
		if (!query.trim()) {
			return [
				{ label: t("bar.group.claude"), items: claudeItems(query) },
				{ label: t("bar.group.sessions"), items: sessionItems() },
				{ label: t("bar.group.recent"), items: historyItems().slice(0, 5) },
				{ label: t("bar.group.commands"), items: commands().slice(0, 3) }
			];
		}
		return [
			{ label: t("bar.group.claude"), items: claudeItems(query) },
			{ label: t("bar.group.sessions"), items: filter(sessionItems(), 5) },
			...resultGroups(3),
			{ label: t("bar.group.history"), items: filter(historyItems(), 6) },
			{ label: t("bar.group.projects"), items: filter(projectItems(), 4) },
			{ label: t("bar.group.commands"), items: filter(commands().concat(pluginCommandItems(), pluginViewItems()), 4) }
		];
	}

	function visibleItems(list) {
		return list.flatMap((group) => group.items);
	}

	function rowHtml(item, index, query) {
		const selected = index === state.selected;
		let html = "<div class=\"row" + (selected ? " selected" : "") + "\" role=\"option\" aria-selected=\"" + selected + "\" data-index=\"" + index + "\">";
		html += item.keycol ? "<span class=\"keycol\">" + keys(item.keycol) + "</span>" : "<span class=\"ricon\">" + item.icon + "</span>";
		html += "<span class=\"rtitle\" title=\"" + escape(item.title) + "\">" + highlight(item.title, query) + "</span>";
		if (item.sub) {
			html += "<span class=\"rsub\" title=\"" + escape(item.sub) + "\">" + highlight(item.sub, query) + "</span>";
		}
		html += "<span class=\"rspace\"></span>";
		if (item.meta) {
			html += "<span class=\"racc\"><span class=\"" + (item.tone ? "status" : "meta") + "\"" + (item.tone ? " style=\"color: var(--" + item.tone + ")\"" : "") + " title=\"" + escape(item.meta) + "\">" + escape(item.meta) + "</span></span>";
		}
		return html + "</div>";
	}

	function claudeNotice() {
		const claude = data.claude || {};
		const notices = {
			missing: { text: "bar.claude.missing", action: "bar.claude.copyInstall", run: () => copy(INSTALL_COMMAND) },
			signedOut: { text: "bar.claude.signedOut", action: "bar.claude.signIn", run: () => runAction("signIn") },
			outdated: { text: "bar.claude.outdated", action: "bar.claude.copyUpdate", run: () => copy(UPDATE_COMMAND) }
		};
		return notices[claude.state] || null;
	}

	function emptyHtml(query) {
		const glyph = state.prefix === "@" ? ICONS.folder() : state.prefix === "#" ? ICONS.clock() : ICONS.search();
		return "<div class=\"empty\"><div class=\"glyph\">" + glyph + "</div><h2>" + escape(query.trim() ? t("bar.empty.title", { query: query.trim() }) : t("bar.empty.nothing")) + "</h2><p>" + escape(t("bar.empty.hint")) + "</p></div>";
	}

	function modelLabel() {
		const models = data.models || [];
		const model = models.find((entry) => entry.value === choice.model);
		const name = model ? model.displayName : t("bar.model.default");
		return choice.effort ? t("bar.model.withEffort", { model: name, effort: t(EFFORTS[choice.effort]) }) : name;
	}

	function modelChip() {
		const warn = data.limit !== null && data.limit !== undefined && data.limit >= 80;
		return "<button class=\"chip model" + (warn ? " warn" : "") + "\" data-picker title=\"" + escape(t("bar.model.change")) + "\">" + (warn ? ICONS.gauge() : "") + "<span>" + escape(modelLabel()) + "</span>" + keys([t("bar.key.ctrl"), "M"]) + "</button>";
	}

	function pickerHtml() {
		const models = data.models || [];
		const model = models[state.pickerModel];
		const efforts = model ? model.efforts : [];
		let html = "<div class=\"overlay picker\" role=\"dialog\">";
		if (data.limit !== null && data.limit !== undefined && data.limit >= 80) {
			html += "<div class=\"head warn\">" + escape(t("bar.model.limit", { percent: Math.round(data.limit), time: data.limitResets ? tr.time(data.limitResets) : "—" })) + "</div>";
		}
		html += "<div class=\"list\">" + [{ value: null, displayName: t("bar.model.default"), description: t("bar.model.defaultHint") }].concat(models.filter((entry) => entry.value !== "default")).map((entry, index) => "<div class=\"row" + (index === state.pickerModel ? " selected" : "") + "\" data-model-index=\"" + index + "\"><span class=\"rtitle\">" + escape(entry.displayName) + "</span><span class=\"rsub\" title=\"" + escape(entry.description || "") + "\">" + escape(entry.description || "") + "</span></div>").join("") + "</div>";
		if (efforts.length && state.pickerModel > 0) {
			html += "<div class=\"efforts\">" + [null].concat(efforts).map((level, index) => "<button class=\"" + (index === state.pickerEffort ? "on" : "") + "\" data-effort-index=\"" + index + "\">" + escape(level ? t(EFFORTS[level]) : t("bar.model.effortDefault")) + "</button>").join("") + "</div>";
		}
		return html + "<div class=\"hint\">" + keys(["↑", "↓"]) + "<span>" + escape(t("bar.model.pickModel")) + "</span>" + keys(["←", "→"]) + "<span>" + escape(t("bar.model.pickEffort")) + "</span></div></div>";
	}

	function pickerModels() {
		return [{ value: null, efforts: [] }].concat((data.models || []).filter((entry) => entry.value !== "default"));
	}

	function markdown(text) {
		const blocks = String(text || "").split(/```/);
		return blocks.map((block, index) => {
			if (index % 2 === 1) {
				return "<pre class=\"code\">" + escape(block.replace(/^[a-zA-Z0-9_-]*\n/, "").replace(/\n$/, "")) + "</pre>";
			}
			return block.split(/\n{2,}/).filter((part) => part.trim()).map((part) => {
				const lines = part.split("\n");
				if (lines.every((line) => /^\s*([-*]|\d+\.)\s+/.test(line))) {
					const ordered = /^\s*\d+\./.test(lines[0]);
					return "<" + (ordered ? "ol" : "ul") + ">" + lines.map((line) => "<li>" + inline(line.replace(/^\s*([-*]|\d+\.)\s+/, "")) + "</li>").join("") + "</" + (ordered ? "ol" : "ul") + ">";
				}
				if (/^#{1,6}\s/.test(part)) {
					return "<p><b>" + inline(part.replace(/^#{1,6}\s+/, "")) + "</b></p>";
				}
				return "<p>" + lines.map(inline).join("<br>") + "</p>";
			}).join("");
		}).join("");
	}

	function inline(text) {
		return escape(text).replace(/`([^`]+)`/g, "<code>$1</code>").replace(/\*\*([^*]+)\*\*/g, "<b>$1</b>").replace(/\[([^\]]+)\]\([^)]+\)/g, "$1");
	}

	let dictation = null;
	let dictated = [];
	const SEND = /[\s,]*\b(envoie|envoyer|send it|send)[.!]?\s*$/i;

	function dictateChip() {
		if (!dictation && correction && correction.state === "pending") {
			return "<span class=\"dictate busy\" title=\"" + escape(t("bar.voice.correcting")) + "\">" + ICONS.mic() + "<span class=\"label\">" + escape(t("bar.voice.correcting")) + "</span></span>";
		}
		if (!dictation) {
			return "";
		}
		const bars = new Array(10).fill(0).concat(dictation.levels || []).slice(-10).map((level) => "<i style=\"transform: scaleY(" + Math.max(0.15, level).toFixed(3) + ");\"></i>").join("");
		return "<span class=\"dictate" + (dictation.state === "transcribing" ? " busy\"" : "\" data-dictate-stop") + " title=\"" + escape(t(dictation.state === "transcribing" ? "bar.voice.transcribing" : "bar.voice.listening")) + "\">" + ICONS.mic() + "<span class=\"wave\">" + bars + "</span></span>";
	}

	function placeDictation(text) {
		const input = document.getElementById("query");
		if (!input || !dictation) {
			return;
		}
		let value = input.value;
		if (value.slice(dictation.start, dictation.start + dictation.placed.length) !== dictation.placed) {
			const found = dictation.placed ? value.indexOf(dictation.placed) : -1;
			if (found >= 0) {
				dictation.start = found;
			} else {
				dictation.consumed = dictation.words;
				dictation.start = input.selectionStart === null ? value.length : input.selectionStart;
				dictation.placed = "";
			}
		}
		const words = text.split(/\s+/).filter(Boolean);
		const before = value.slice(0, dictation.start);
		if (words.length && /[\p{L}\d,;:]\s*$/u.test(before) && /^\p{Lu}\p{Ll}/u.test(words[0])) {
			words[0] = words[0].charAt(0).toLowerCase() + words[0].slice(1);
		}
		dictation.words = words.length;
		const fresh = words.slice(dictation.consumed).join(" ");
		const after = value.slice(dictation.start + dictation.placed.length);
		const spaced = fresh && before && !/\s$/.test(before) ? " " + fresh : fresh;
		const caret = input.selectionStart === null ? value.length : input.selectionStart;
		const delta = spaced.length - dictation.placed.length;
		value = before + spaced + after;
		dictation.placed = spaced;
		input.value = value;
		const moved = caret >= dictation.start ? caret + delta : caret;
		input.setSelectionRange(moved, moved);
		if (state.view !== "answer") {
			state.query = value;
		}
	}

	function voiceUpdate(update) {
		if (update.target !== "bar") {
			return;
		}
		if (update.state === "unavailable") {
			dictation = null;
			toast(t({ model: "bar.voice.noModel", microphone: "bar.voice.noMicrophone" }[update.reason] || "bar.voice.noEngine"), "error");
			render();
			return;
		}
		const input = document.getElementById("query");
		if (!dictation) {
			if (update.state === "done") {
				return;
			}
			dictation = { start: input && input.selectionStart !== null ? input.selectionStart : input ? input.value.length : 0, placed: "", words: 0, consumed: 0, levels: [], state: update.state };
			render();
		}
		dictation.levels = update.levels || [];
		const changed = dictation.state !== update.state;
		dictation.state = update.state;
		if (update.state === "done") {
			const send = SEND.test(update.text || "");
			placeDictation((update.text || "").replace(SEND, ""));
			const region = dictation.placed ? { start: dictation.start, text: dictation.placed } : null;
			if (region) {
				dictated.push(region);
			}
			dictation = null;
			const value = document.getElementById("query") ? document.getElementById("query").value : "";
			correction = region ? { state: "pending", region, send, raw: region.text.trim(), text: null, rephrased: false } : null;
			render();
			const restored = document.getElementById("query");
			if (restored && restored.value !== value) {
				restored.value = value;
			}
			if (!region) {
				if (send) {
					submitInput();
				}
				return;
			}
			const asked = correction;
			invoke("voice_correct", { text: region.text.trim() }).then((result) => receiveCorrection(asked, result));
			return;
		}
		const moved = (update.text || "") !== dictation.text;
		dictation.text = update.text || "";
		placeDictation(update.text || "");
		if (changed || (moved && state.view !== "answer")) {
			const value = document.getElementById("query") ? document.getElementById("query").value : "";
			render();
			const restored = document.getElementById("query");
			if (restored) {
				restored.value = value;
			}
			return;
		}
		const bars = bar.querySelectorAll(".dictate .wave i");
		new Array(bars.length).fill(0).concat(dictation.levels).slice(-bars.length).forEach((level, index) => {
			bars[index].style.transform = "scaleY(" + Math.max(0.15, level).toFixed(3) + ")";
		});
	}

	let correction = null;

	function submitInput() {
		document.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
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


	function correctionHtml() {
		if (!correction || correction.state !== "ready") {
			return "";
		}
		const diff = diffWords(correction.raw, correction.text).map((part) => "<span class=\"" + part.kind + "\">" + escape(part.word) + "</span>").join(" ");
		return "<div class=\"correction\" role=\"dialog\"><div class=\"head\"><span>" + escape(t("bar.voice.proposed")) + "</span>" + (correction.rephrased ? "<span class=\"flag\">" + escape(t("bar.voice.rephrased")) + "</span>" : "") + "</div><div class=\"diff\" title=\"" + escape(correction.text) + "\">" + diff + "</div><div class=\"hint\">" + keys(["↵"]) + "<span>" + escape(t("bar.voice.apply")) + "</span>" + keys([t("bar.key.ctrl"), "↵"]) + "<span>" + escape(t("bar.voice.keep")) + "</span></div></div>";
	}

	function receiveCorrection(asked, result) {
		if (correction !== asked) {
			return;
		}
		if (!result || result.skipped || !result.text || result.text.trim() === asked.raw) {
			if (result && result.skipped && result.skipped !== "empty" && result.skipped !== "off") {
				toast(t({ limit: "bar.voice.skippedLimit", claude: "bar.voice.skippedClaude" }[result.skipped] || "bar.voice.skippedFailed"), "error");
			}
			finishCorrection(false);
			return;
		}
		correction = Object.assign({}, asked, { state: "ready", text: result.text.trim(), rephrased: Boolean(result.rephrased) });
		if (data.voiceCorrection === "auto" && !correction.rephrased) {
			finishCorrection(true);
			return;
		}
		render();
	}

	function finishCorrection(apply) {
		const done = correction;
		correction = null;
		const input = document.getElementById("query");
		if (apply && done && input) {
			const region = done.region;
			if (input.value.slice(region.start, region.start + region.text.length) === region.text) {
				const lead = region.text.match(/^\s*/)[0];
				const replacement = lead + done.text;
				input.value = input.value.slice(0, region.start) + replacement + input.value.slice(region.start + region.text.length);
				input.setSelectionRange(region.start + replacement.length, region.start + replacement.length);
				region.text = replacement;
				if (state.view !== "answer") {
					state.query = input.value;
				}
			}
		}
		const value = input ? input.value : "";
		render();
		const restored = document.getElementById("query");
		if (restored) {
			restored.value = value;
		}
		if (done && done.send) {
			submitInput();
		}
	}

	function correctionKey(event) {
		if (!correction || correction.state !== "ready") {
			return false;
		}
		if (event.key === "Enter") {
			event.preventDefault();
			finishCorrection(!event.ctrlKey);
			return true;
		}
		if (event.key === "Escape") {
			event.preventDefault();
			finishCorrection(false);
			return true;
		}
		return false;
	}

	function undoDictation(event) {
		const input = document.getElementById("query");
		const last = dictated[dictated.length - 1];
		if (!input || !last || input.value.slice(last.start, last.start + last.text.length) !== last.text) {
			dictated = [];
			return false;
		}
		event.preventDefault();
		dictated.pop();
		input.value = input.value.slice(0, last.start) + input.value.slice(last.start + last.text.length);
		input.setSelectionRange(last.start, last.start);
		input.dispatchEvent(new Event("input", { bubbles: true }));
		return true;
	}

	function sniff(bytes) {
		const starts = (signature, offset) => [...signature].every((character, index) => bytes[(offset || 0) + index] === (typeof character === "number" ? character : character.charCodeAt(0)));
		if (starts([0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A])) {
			return "image/png";
		}
		if (starts([0xFF, 0xD8, 0xFF])) {
			return "image/jpeg";
		}
		if (starts("GIF87a") || starts("GIF89a")) {
			return "image/gif";
		}
		if (starts("RIFF") && starts("WEBP", 8)) {
			return "image/webp";
		}
		return null;
	}

	function encode(bytes) {
		let binary = "";
		for (let index = 0; index < bytes.length; index += 32768) {
			binary += String.fromCharCode.apply(null, bytes.subarray(index, index + 32768));
		}
		return btoa(binary);
	}

	function decode(data) {
		const binary = atob(data);
		const bytes = new Uint8Array(binary.length);
		for (let index = 0; index < binary.length; index++) {
			bytes[index] = binary.charCodeAt(index);
		}
		return bytes;
	}

	async function readImage(entry) {
		if (!(entry instanceof Blob)) {
			return entry.error ? entry : Object.assign({ bytes: decode(entry.data) }, entry);
		}
		if (entry.size > IMAGES.bytes) {
			return { name: entry.name, error: "size" };
		}
		const bytes = new Uint8Array(await entry.arrayBuffer().catch(() => new ArrayBuffer(0)));
		const mediaType = sniff(bytes);
		return mediaType ? { name: entry.name, mediaType, data: encode(bytes), bytes } : { name: entry.name, error: "format" };
	}

	async function prepareImage(entry) {
		const image = await readImage(entry);
		if (image.error) {
			return image;
		}
		const url = URL.createObjectURL(new Blob([image.bytes], { type: image.mediaType }));
		const element = new Image();
		element.src = url;
		const size = await element.decode().then(() => [element.naturalWidth, element.naturalHeight], () => null);
		if (!size || Math.max(size[0], size[1]) > IMAGES.pixels) {
			URL.revokeObjectURL(url);
			return { name: image.name, error: size ? "pixels" : "format" };
		}
		return { name: image.name || "", mediaType: image.mediaType, data: image.data, url };
	}

	async function attachImages(entries) {
		const refused = [];
		for (const entry of entries) {
			if (images.length >= IMAGES.count) {
				refused.push("tooMany");
				break;
			}
			const image = await prepareImage(entry);
			if (image.error) {
				refused.push(image.error);
			} else {
				images.push(image);
			}
		}
		render();
		if (refused.length) {
			shake();
			toast(t({ format: "bar.images.format", size: "bar.images.size", pixels: "bar.images.pixels", tooMany: "bar.images.tooMany" }[refused[0]]), "error");
		}
	}

	function removeImage(index) {
		const [removed] = images.splice(index, 1);
		if (removed) {
			URL.revokeObjectURL(removed.url);
		}
		render();
	}

	function takeImages() {
		const taken = images;
		images = [];
		return taken;
	}

	function acceptsImages() {
		return !state.form && !state.prefix && !state.source && !(state.view === "plugin" && state.pview) && !(state.view === "answer" && conversation && conversation.status === "promoted");
	}

	function imagesHtml() {
		if (!images.length) {
			return "";
		}
		const first = Math.max(0, images.length - IMAGES.shown);
		const label = escape(t("bar.images.remove"));
		let html = "<span class=\"thumbs\">";
		if (first) {
			html += "<span class=\"thumb-more\" title=\"" + escape(images.slice(0, first).map((image) => image.name).filter(Boolean).join("\n")) + "\">+" + first + "</span>";
		}
		html += images.slice(first).map((image, offset) => "<span class=\"thumb\"><img src=\"" + escape(image.url) + "\" alt=\"" + escape(image.name) + "\"><button class=\"thumb-remove\" data-image-remove=\"" + (first + offset) + "\" title=\"" + label + "\" aria-label=\"" + label + "\">" + ICONS.close() + "</button><span class=\"thumb-preview\"><img src=\"" + escape(image.url) + "\" alt=\"\"></span></span>").join("");
		return html + "</span>";
	}

	function sentImages(list) {
		return list.map((image) => ({ mediaType: image.mediaType, data: image.data }));
	}

	function renderAnswer() {
		const statuses = { streaming: ["bar.answer.streaming", "accent"], done: ["bar.answer.done", "green"], error: ["bar.answer.error", "red"], stopped: ["bar.answer.stopped", "text-tertiary"], promoted: ["bar.promote.done", "green"] };
		const [label, tone] = conversation.task && conversation.status === "streaming" ? [(conversation.permissions || []).length ? "bar.task.waiting" : "bar.task.working", (conversation.permissions || []).length ? "amber" : "accent"] : statuses[conversation.status];
		let html = "<div class=\"input\"><span class=\"lead\">" + ICONS.chat() + "</span>" + imagesHtml() + "<input id=\"query\" type=\"text\" spellcheck=\"false\" autocomplete=\"off\" aria-label=\"" + escape(t("bar.answer.followUp")) + "\" placeholder=\"" + escape(t(conversation.status === "streaming" ? "bar.answer.wait" : "bar.answer.followUp")) + "\"><span class=\"trail\">" + dictateChip() + modelChip() + "</span></div><div class=\"divider\"></div>";
		html += correctionHtml();
		html += "<div class=\"content answer\" id=\"answer\" aria-live=\"polite\"><div class=\"state\"><span class=\"status\" style=\"color: var(--" + tone + ");\">" + escape(t(label)) + "</span>" + (conversation.model ? "<span>" + escape(conversation.model) + "</span>" : "") + "</div>";
		for (const turn of conversation.turns) {
			if (turn.role === "user") {
				html += "<div class=\"msg-user\">" + ((turn.images || []).length ? "<div class=\"msg-images\">" + turn.images.map((url) => "<img src=\"" + escape(url) + "\" alt=\"\">").join("") + "</div>" : "") + escape(turn.text) + "</div>";
			} else {
				html += "<div class=\"msg-ai\">" + turn.tools.map((tool) => "<div class=\"step\">" + ICONS.search() + "<span class=\"text\">" + escape(tool.name + (tool.detail ? " · " + tool.detail : "")) + "</span></div>").join("") + "<div class=\"prose\">" + markdown(turn.text) + (conversation.status === "streaming" && turn === conversation.turns[conversation.turns.length - 1] ? "<span class=\"cursor\"></span>" : "") + "</div>" + (turn.error ? "<div class=\"notice\"><span class=\"text\">" + escape(turn.error) + "</span></div>" : "") + "</div>";
			}
		}
		if (conversation.task) {
			html += (conversation.permissions || []).map(permissionHtml).join("");
		}
		if (conversation.offer && !conversation.task) {
			html += "<div class=\"notice offer\"><span class=\"text\"><b>" + escape(t("bar.promote.offer")) + "</b> " + escape(conversation.offer) + "</span><button class=\"btn primary\" data-promote>" + escape(t("bar.promote.action")) + keys([t("bar.key.ctrl"), "P"]) + "</button></div>";
		}
		html += "</div>";
		if (state.picker) {
			html += pickerHtml();
		}
		if (state.promotion) {
			html += promotionHtml();
		}
		const context = conversation.task ? t("bar.task.context", { folder: folderName(conversation.task.folder), mode: t((MODES.find(([mode]) => mode === conversation.task.mode) || MODES[0])[1]) }) : t("bar.answer.readOnly");
		html += "<div class=\"footer\"><span class=\"ctx\">" + (conversation.task ? ICONS.folder() : ICONS.logo()) + "<span class=\"text\" title=\"" + escape(conversation.task ? conversation.task.folder : context) + "\">" + escape(context) + "</span></span>";
		if (conversation.task && conversation.status !== "promoted") {
			html += "<button class=\"act secondary icon-only\" data-task-copy title=\"" + escape(t("bar.promote.copy")) + "\" aria-label=\"" + escape(t("bar.promote.copy")) + "\">" + ICONS.copy() + "</button><button class=\"act secondary\" data-task-terminal>" + escape(t("bar.task.terminal")) + keys([t("bar.key.ctrl"), "T"]) + "</button><span class=\"vsep\"></span>";
		} else if (conversation.status !== "promoted") {
			html += "<button class=\"act secondary\" data-promote>" + escape(t("bar.promote.action")) + keys([t("bar.key.ctrl"), "P"]) + "</button><span class=\"vsep\"></span>";
		}
		html += conversation.status === "streaming" ? "<button class=\"act\" data-stop>" + escape(t("bar.answer.stop")) + keys([t("bar.key.ctrl"), "."]) + "</button>" : "<button class=\"act\" data-follow>" + escape(t("bar.answer.send")) + keys(["↵"]) + "</button>";
		html += "<span class=\"vsep\"></span><button class=\"act secondary\" data-back>" + escape(t("bar.answer.back")) + keys([t("bar.key.esc")]) + "</button></div>";
		const previous = document.getElementById("query");
		const typed = previous ? previous.value : "";
		const scroller = document.getElementById("answer");
		const stuck = !scroller || scroller.scrollTop + scroller.clientHeight >= scroller.scrollHeight - 24;
		bar.innerHTML = html;
		const input = document.getElementById("query");
		input.value = typed;
		input.focus();
		const content = document.getElementById("answer");
		if (stuck) {
			content.scrollTop = content.scrollHeight;
		}
		afterRender();
	}

	function showAnswer() {
		state.view = "answer";
		state.panel = false;
		render();
	}

	function startQuestion(text) {
		rememberInput();
		const attached = takeImages();
		conversation = { id: null, status: "streaming", model: null, turns: [{ role: "user", text, images: attached.map((image) => image.url) }, { role: "assistant", text: "", tools: [] }] };
		showAnswer();
		invoke("ask_start", { text, images: sentImages(attached), model: choice.model, effort: choice.effort }).then((id) => {
			if (id) {
				conversation.id = id;
			} else {
				conversation.status = "error";
				conversation.turns[1].error = t("bar.answer.failed");
				render();
			}
		});
	}

	function followUp(text) {
		if (!conversation || conversation.status === "streaming" || (!text.trim() && !images.length)) {
			return;
		}
		const attached = takeImages();
		conversation.status = "streaming";
		conversation.turns.push({ role: "user", text: text.trim(), images: attached.map((image) => image.url) }, { role: "assistant", text: "", tools: [] });
		document.getElementById("query").value = "";
		render();
		invoke("ask_send", { id: conversation.id, text: text.trim(), images: sentImages(attached) }).then((sent) => {
			if (!sent) {
				conversation.status = "error";
				conversation.turns[conversation.turns.length - 1].error = t("bar.answer.failed");
				render();
			}
		});
	}

	const MODES = [["default", "bar.mode.manual"], ["acceptEdits", "bar.mode.acceptEdits"], ["plan", "bar.mode.plan"], ["auto", "bar.mode.auto"]];

	function receiveOffer(payload) {
		if (conversation && payload.question === conversation.id) {
			conversation.offer = payload.reason || t("bar.promote.offerDefault");
			render();
		}
	}

	function openPromotion() {
		if (!conversation || !conversation.id) {
			return;
		}
		const terminals = data.terminals || [];
		state.promotion = { folder: 0, mode: 0, terminal: Math.max(0, terminals.findIndex((entry) => entry.id === data.terminal)), remote: false, remoteAsk: false };
		state.picker = false;
		render();
	}

	function promotionHtml() {
		const folders = data.projects || [];
		let html = "<div class=\"overlay promotion\" role=\"dialog\"><div class=\"head\">" + escape(t("bar.promote.title")) + "</div><div class=\"list\">";
		html += folders.length ? folders.slice(0, 6).map((path, index) => "<div class=\"row" + (index === state.promotion.folder ? " selected" : "") + "\" data-folder-index=\"" + index + "\"><span class=\"ricon\">" + ICONS.folder() + "</span><span class=\"rtitle\">" + escape(folderName(path)) + "</span><span class=\"rsub\" title=\"" + escape(path) + "\">" + escape(path) + "</span></div>").join("") : "<div class=\"empty-line\">" + escape(t("bar.promote.noFolder")) + "</div>";
		const terminal = (data.terminals || [])[state.promotion.terminal];
		html += "</div><div class=\"terminal-row\"><button class=\"chip\" data-terminal title=\"" + escape(t("bar.promote.terminal")) + "\">" + ICONS.terminal() + "<span>" + escape(terminal ? terminal.name : t("bar.promote.noTerminal")) + "</span>" + keys([t("bar.key.tab")]) + "</button><button class=\"chip" + (state.promotion.remote ? " on" : "") + "\" data-remote-toggle aria-pressed=\"" + state.promotion.remote + "\" title=\"" + escape(t(state.promotion.remote ? "bar.promote.remoteOn" : "bar.promote.remoteOff")) + "\">" + ICONS.remote() + "<span>" + escape(t("bar.promote.remote")) + "</span>" + keys([t("bar.key.ctrl"), "R"]) + "</button><span class=\"grow\"></span><button class=\"chip icon-only\" data-copy-command title=\"" + escape(t("bar.promote.copy")) + "\" aria-label=\"" + escape(t("bar.promote.copy")) + "\">" + ICONS.copy() + "</button></div><div class=\"efforts\">" + MODES.map(([mode, label], index) => "<button class=\"" + (index === state.promotion.mode ? "on" : "") + "\" data-mode-index=\"" + index + "\">" + escape(t(label)) + "</button>").join("") + "</div>";
		if (state.promotion.remoteAsk) {
			html += "<div class=\"remote-confirm\">" + escape(t("bar.promote.remoteConfirm")) + "</div>";
		}
		return html + "<div class=\"hint\">" + keys(["↑", "↓"]) + "<span>" + escape(t("bar.promote.folder")) + "</span>" + keys(["↵"]) + "<span>" + escape(t("bar.promote.here")) + "</span>" + keys([t("bar.key.ctrl"), "↵"]) + "<span>" + escape(t("bar.promote.open")) + "</span></div></div>";
	}

	function promote() {
		const folder = (data.projects || [])[state.promotion.folder];
		if (!folder) {
			shake();
			return;
		}
		const terminal = (data.terminals || [])[state.promotion.terminal];
		invoke("ask_promote", { id: conversation.id, folder, mode: MODES[state.promotion.mode][0], terminal: terminal ? terminal.id : "", remote: state.promotion.remote }).then((done) => {
			if (done) {
				conversation.status = "promoted";
				conversation.offer = null;
				state.promotion = null;
				render();
			} else {
				shake();
			}
		});
	}

	function runTask() {
		const folder = (data.projects || [])[state.promotion.folder];
		if (!folder) {
			shake();
			return;
		}
		if (/^\\\\wsl(\$|\.localhost)\\/i.test(folder)) {
			toast(t("bar.task.wsl"), "success");
			promote();
			return;
		}
		const input = document.getElementById("query");
		const text = input ? input.value.trim() : "";
		const mode = MODES[state.promotion.mode][0];
		const attached = images;
		invoke("ask_task", { id: conversation.id, folder, mode, text, images: sentImages(attached) }).then((task) => {
			if (!task) {
				shake();
				return;
			}
			images = images.filter((image) => !attached.includes(image));
			conversation = { id: task, status: "streaming", model: conversation.model, task: { folder, mode }, permissions: [], turns: conversation.turns.concat([{ role: "user", text: text || t("bar.task.goAhead"), images: attached.map((image) => image.url) }, { role: "assistant", text: "", tools: [] }]) };
			state.promotion = null;
			if (input) {
				input.value = "";
			}
			render();
		});
	}

	function denyPending() {
		for (const blocking of conversation.permissions || []) {
			invoke("answer", { blockingId: blocking.id, decision: "deny", answers: null });
		}
		conversation.permissions = [];
	}

	function taskTerminal() {
		denyPending();
		const terminal = (data.terminals || []).find((entry) => entry.id === data.terminal) || (data.terminals || [])[0];
		invoke("ask_task_terminal", { id: conversation.id, terminal: terminal ? terminal.id : "" }).then((opened) => {
			if (opened) {
				conversation.status = "promoted";
				render();
			} else {
				shake();
			}
		});
	}

	function copyTaskCommand() {
		const terminal = (data.terminals || []).find((entry) => entry.id === data.terminal) || (data.terminals || [])[0];
		invoke("ask_task_command", { id: conversation.id, terminal: terminal ? terminal.id : "" }).then((command) => command ? copy(command) : shake());
	}

	function receivePermissions(list) {
		if (!conversation || !conversation.task) {
			return;
		}
		const mine = (list || []).filter((entry) => entry.task === conversation.id).map((entry) => entry.blocking);
		const before = (conversation.permissions || []).map((blocking) => blocking.id).join(",");
		conversation.permissions = mine;
		if (mine.map((blocking) => blocking.id).join(",") !== before && state.view === "answer") {
			render();
		}
	}

	function answerPermission(button) {
		const card = button.closest("[data-permission]");
		const blockingId = Number(card.dataset.permission);
		const decision = button.dataset.decide;
		const others = [...card.querySelectorAll("[data-decide]")].filter((element) => element !== button);
		invoke("answer", { blockingId, decision, answers: null });
		window.HaloMotion.confirm(button, others).then(() => {
			conversation.permissions = (conversation.permissions || []).filter((blocking) => blocking.id !== blockingId);
			render();
		});
	}

	function permissionHtml(blocking) {
		const title = blocking.message || t("bar.task.permission");
		const always = blocking.always ? "<button class=\"btn\" data-decide=\"always\" title=\"" + escape(t("bar.task.alwaysHint", { rule: blocking.always })) + "\">" + escape(t("bar.task.always")) + "</button>" : "";
		return "<div class=\"permission\" data-permission=\"" + blocking.id + "\"><div class=\"head\">" + ICONS.key() + "<span class=\"label\">" + escape(t("bar.task.permission")) + "</span><span class=\"tool\">" + escape(blocking.toolName || "") + "</span></div>" + (blocking.detail ? "<div class=\"detail\" title=\"" + escape(blocking.detail) + "\">" + escape(blocking.detail) + "</div>" : "<div class=\"detail\">" + escape(title) + "</div>") + "<div class=\"buttons\"><button class=\"btn\" data-decide=\"deny\">" + escape(t("bar.task.deny")) + "</button>" + always + "<button class=\"btn\" data-decide=\"allow\">" + escape(t("bar.task.allow")) + "</button></div></div>";
	}

	function copyPromotion() {
		const folder = (data.projects || [])[state.promotion.folder];
		const terminal = (data.terminals || [])[state.promotion.terminal];
		if (!folder) {
			shake();
			return;
		}
		invoke("ask_promote_command", { id: conversation.id, folder, mode: MODES[state.promotion.mode][0], terminal: terminal ? terminal.id : "", remote: state.promotion.remote }).then((command) => command ? copy(command) : shake());
	}

	function cycleTerminal() {
		const count = (data.terminals || []).length;
		if (count) {
			state.promotion.terminal = (state.promotion.terminal + 1) % count;
			render();
		}
	}

	function toggleRemote() {
		const promotion = state.promotion;
		if (!promotion.remote && !data.remoteConfirmed && !promotion.remoteAsk) {
			promotion.remoteAsk = true;
			render();
			return;
		}
		if (promotion.remoteAsk) {
			promotion.remoteAsk = false;
			data.remoteConfirmed = true;
			invoke("set_setting", { key: "remoteConfirmed", value: true });
		}
		promotion.remote = !promotion.remote;
		render();
	}

	function promotionKey(event) {
		const folders = Math.min(6, (data.projects || []).length);
		if (event.ctrlKey && event.key.toLowerCase() === "r") {
			event.preventDefault();
			toggleRemote();
			return true;
		}
		if (event.key === "Tab") {
			event.preventDefault();
			cycleTerminal();
			return true;
		}
		if ((event.key === "ArrowDown" || event.key === "ArrowUp") && folders) {
			state.promotion.folder = (state.promotion.folder + (event.key === "ArrowDown" ? 1 : -1) + folders) % folders;
		} else if (event.key === "ArrowRight" || event.key === "ArrowLeft") {
			state.promotion.mode = (state.promotion.mode + (event.key === "ArrowRight" ? 1 : -1) + MODES.length) % MODES.length;
		} else if (event.key === "Enter") {
			event.preventDefault();
			if (event.ctrlKey) {
				promote();
			} else {
				runTask();
			}
			return true;
		} else if (event.key === "Escape") {
			state.promotion = null;
		} else {
			return false;
		}
		event.preventDefault();
		render();
		return true;
	}

	function stopQuestion() {
		if (conversation && conversation.task) {
			denyPending();
		}
		if (conversation && conversation.status === "streaming" && conversation.id) {
			invoke("ask_stop", { id: conversation.id });
			conversation.status = "stopped";
			render();
		}
	}

	function receive(payload) {
		if (!conversation || payload.id !== conversation.id) {
			return;
		}
		const event = payload.event;
		const turn = conversation.turns[conversation.turns.length - 1];
		if (event.kind === "init") {
			const known = (data.models || []).find((entry) => entry.value !== "default" && (entry.value === choice.model || entry.resolved === event.model));
			conversation.model = [known ? known.displayName : event.model, choice.effort ? t(EFFORTS[choice.effort]) : null].filter(Boolean).join(" · ");
		} else if (event.kind === "text") {
			turn.text += event.text || "";
		} else if (event.kind === "tools") {
			turn.tools = turn.tools.concat(event.tools);
		} else if (event.kind === "result") {
			conversation.status = event.error ? "error" : "done";
			if (event.error) {
				turn.error = event.text || t("bar.answer.failed");
			} else if (!turn.text && event.text) {
				turn.text = event.text;
			}
		} else if (event.kind === "closed" && conversation.status === "streaming") {
			conversation.status = "error";
			turn.error = t("bar.answer.failed");
		}
		if (state.view === "answer") {
			render();
		}
	}

	function ptext(plugin, text) {
		if (text === null || text === undefined) {
			return "";
		}
		if (typeof text === "string") {
			return text;
		}
		return text.key ? t(plugin + ":" + text.key, text.params || {}) : "";
	}

	function pluginCommandItems() {
		return catalog.flatMap((plugin) => plugin.commands.map((command) => ({
			kind: "plugin",
			icon: ICONS.command(),
			title: ptext(plugin.id, command.title),
			sub: [plugin.name, ptext(plugin.id, command.subtitle)].filter(Boolean).join(" · "),
			primary: { label: t("bar.action.run"), run: () => openPluginCommand(plugin, command) },
			more: []
		})));
	}

	function sourceFor(keyword) {
		for (const plugin of catalog) {
			const source = plugin.sources.find((entry) => entry.keyword === keyword);
			if (source) {
				return { plugin: plugin.id, source: source.id, keyword, title: ptext(plugin.id, source.title) };
			}
		}
		return null;
	}

	function sourceHelpItems() {
		return catalog.flatMap((plugin) => plugin.sources.map((source) => ({ kind: "help", keycol: [source.keyword], title: ptext(plugin.id, source.title) + " · " + plugin.name, primary: { label: t("bar.action.use"), run: () => setSource(sourceFor(source.keyword)) }, more: [] })));
	}

	function currentSearch() {
		return (state.source ? state.source.keyword + " " : "") + state.query.trim();
	}

	function resultGroups(limit) {
		if (pluginResults.query !== currentSearch()) {
			return [];
		}
		return pluginResults.list.map((entry) => {
			const plugin = catalog.find((candidate) => candidate.id === entry.plugin) || { name: entry.plugin, sources: [] };
			const source = plugin.sources.find((candidate) => candidate.id === entry.source);
			return {
				label: plugin.name + " · " + (source ? ptext(entry.plugin, source.title) : entry.source),
				items: entry.results.slice(0, limit).map((result) => ({
					kind: "result",
					icon: (ICONS[result.icon] || ICONS.search)(),
					title: ptext(entry.plugin, result.title),
					sub: ptext(entry.plugin, result.snippet),
					meta: ptext(entry.plugin, result.meta),
					primary: { label: t("bar.plugin.open"), run: () => openResult(entry, result) },
					more: []
				}))
			};
		});
	}

	function searchPlugins() {
		clearTimeout(timers.search);
		const wanted = currentSearch();
		const source = state.source;
		if (state.prefix || !catalog.some((plugin) => plugin.sources.length) || (!source && !state.query.trim())) {
			pluginResults = { query: null, list: [] };
			return;
		}
		timers.search = setTimeout(() => {
			invoke("plugin_query", { query: state.query.trim(), plugin: source ? source.plugin : null, source: source ? source.source : null }).then((list) => {
				if (wanted === currentSearch()) {
					pluginResults = { query: wanted, list: list || [] };
					render();
				}
			});
		}, 80);
	}

	function setSource(source) {
		state.source = source;
		state.prefix = null;
		state.query = "";
		state.selected = 0;
		searchPlugins();
		render();
	}

	function openResult(entry, result) {
		invoke("plugin_open", { plugin: entry.plugin, source: entry.source, result: result.id }).then((done) => done ? close(true) : failPlugin());
	}

	function failPlugin() {
		shake();
		toast(t("bar.plugin.failed"), "error");
	}

	function openPluginCommand(plugin, command) {
		const form = { plugin: plugin.id, pluginName: plugin.name, command: command.id, title: ptext(plugin.id, command.title), risk: command.risk, params: [], values: {}, field: 0, suggestions: [], suggestion: -1, stage: "loading", preview: null, token: null, typed: "" };
		state.form = form;
		state.panel = false;
		state.picker = false;
		render();
		invoke("plugin_command", { plugin: plugin.id, command: command.id }).then((detail) => {
			if (state.form !== form) {
				return;
			}
			if (!detail) {
				state.form = null;
				render();
				failPlugin();
				return;
			}
			form.params = detail.params || [];
			for (const param of form.params) {
				form.values[param.name] = param.type === "toggle" ? false : param.type === "choice" ? param.choices[0].value : "";
			}
			if (form.params.length) {
				form.stage = "form";
				render();
				requestCompletion();
			} else {
				preparePlugin();
			}
		});
	}

	function formValues(form) {
		const values = {};
		for (const param of form.params) {
			const value = form.values[param.name];
			if (value !== "" && value !== undefined && value !== null) {
				values[param.name] = typeof value === "string" ? value.trim() : value;
			}
		}
		return values;
	}

	function requestCompletion() {
		clearTimeout(timers.complete);
		const form = state.form;
		const param = form && form.stage === "form" ? form.params[form.field] : null;
		if (!param || !param.complete) {
			if (form && form.suggestions.length) {
				form.suggestions = [];
				form.suggestion = -1;
				renderSuggestions();
			}
			return;
		}
		const value = String(form.values[param.name] || "");
		timers.complete = setTimeout(() => {
			invoke("plugin_complete", { plugin: form.plugin, command: form.command, param: param.name, value, params: formValues(form) }).then((list) => {
				if (state.form === form && form.params[form.field] === param && String(form.values[param.name] || "") === value) {
					form.suggestions = list || [];
					form.suggestion = -1;
					renderSuggestions();
				}
			});
		}, 80);
	}

	function suggestionsHtml(form) {
		if (!form.suggestions.length) {
			return "";
		}
		return "<div class=\"list suggestions\" role=\"listbox\">" + form.suggestions.map((suggestion, index) => "<div class=\"row" + (index === form.suggestion ? " selected" : "") + "\" role=\"option\" data-suggestion-index=\"" + index + "\"><span class=\"ricon\">" + (ICONS[suggestion.icon] || ICONS.search)() + "</span><span class=\"rtitle\" title=\"" + escape(ptext(form.plugin, suggestion.title)) + "\">" + escape(ptext(form.plugin, suggestion.title)) + "</span>" + (suggestion.subtitle ? "<span class=\"rsub\" title=\"" + escape(ptext(form.plugin, suggestion.subtitle)) + "\">" + escape(ptext(form.plugin, suggestion.subtitle)) + "</span>" : "") + "</div>").join("") + "</div>";
	}

	function renderSuggestions() {
		const holder = bar.querySelector(".plugin-form .suggest");
		if (holder && state.form) {
			holder.innerHTML = suggestionsHtml(state.form);
		}
	}

	function fieldHtml(form, param, index) {
		const active = index === form.field;
		const value = form.values[param.name];
		let control;
		if (param.type === "choice") {
			control = "<div class=\"efforts\">" + param.choices.map((choice) => "<button class=\"" + (choice.value === value ? "on" : "") + "\" data-choice=\"" + index + "\" data-value=\"" + escape(choice.value) + "\">" + escape(ptext(form.plugin, choice.title)) + "</button>").join("") + "</div>";
		} else if (param.type === "toggle") {
			control = "<button class=\"chip" + (value ? " on" : "") + "\" data-toggle=\"" + index + "\" aria-pressed=\"" + Boolean(value) + "\"><span>" + escape(t(value ? "bar.plugin.on" : "bar.plugin.off")) + "</span></button>";
		} else {
			control = "<input class=\"field-input\" data-field-index=\"" + index + "\" type=\"text\" spellcheck=\"false\" autocomplete=\"off\"" + (param.type === "number" ? " inputmode=\"decimal\"" : "") + " value=\"" + escape(value) + "\" placeholder=\"" + escape(ptext(form.plugin, param.placeholder)) + "\">";
		}
		return "<div class=\"field" + (active ? " active" : "") + "\" data-field=\"" + index + "\"><span class=\"flabel\">" + escape(ptext(form.plugin, param.title)) + (param.required ? "" : "<span class=\"optional\">" + escape(t("bar.plugin.optional")) + "</span>") + "</span>" + control + "</div>" + (active ? "<div class=\"suggest\">" + suggestionsHtml(form) + "</div>" : "");
	}

	function pluginHtml() {
		const form = state.form;
		let html = "<div class=\"overlay plugin-form " + form.stage + "\" role=\"dialog\"><div class=\"head\"><span class=\"title\">" + escape(form.title) + "</span><span class=\"from\">" + escape(form.pluginName) + "</span></div>";
		if (form.stage === "loading") {
			return html + "<div class=\"plugin-loading\">" + ICONS.spinner() + "<span>" + escape(t("bar.plugin.loading")) + "</span></div></div>";
		}
		if (form.stage === "preview") {
			const preview = form.preview || {};
			const blocked = form.risk === "high" && form.typed.trim() !== preview.confirm;
			html += "<div class=\"plugin-preview\"><p class=\"summary\">" + escape(ptext(form.plugin, preview.summary)) + "</p>";
			if (preview.effect) {
				html += "<div class=\"effect\" title=\"" + escape(preview.effect) + "\">" + escape(preview.effect) + "</div>";
			}
			if (form.risk === "high") {
				html += "<label class=\"phrase\"><span class=\"warn\">" + escape(t("bar.plugin.typePhrase", { phrase: preview.confirm })) + "</span><input id=\"plugin-phrase\" type=\"text\" spellcheck=\"false\" autocomplete=\"off\" value=\"" + escape(form.typed) + "\" aria-label=\"" + escape(t("bar.plugin.phraseLabel")) + "\"></label>";
			} else {
				html += "<p class=\"note\">" + escape(t("bar.plugin.checkThenEnter")) + "</p>";
			}
			return html + "</div><div class=\"buttons\"><button class=\"btn\" data-plugin-cancel>" + escape(t("bar.plugin.cancel")) + keys([t("bar.key.esc")]) + "</button><button class=\"btn primary\" data-plugin-confirm" + (blocked ? " disabled" : "") + ">" + escape(t("bar.plugin.confirm")) + keys(["↵"]) + "</button></div></div>";
		}
		html += "<div class=\"fields\">" + form.params.map((param, index) => fieldHtml(form, param, index)).join("") + "</div>";
		return html + "<div class=\"hint\">" + keys([t("bar.key.tab")]) + "<span>" + escape(t("bar.plugin.nextField")) + "</span>" + keys(["↵"]) + "<span>" + escape(t("bar.plugin.continue")) + "</span>" + keys([t("bar.key.esc")]) + "<span>" + escape(t("bar.plugin.back")) + "</span></div></div>";
	}

	function preparePlugin() {
		const form = state.form;
		const missing = form.params.findIndex((param) => param.required && (form.values[param.name] === "" || form.values[param.name] === undefined));
		if (missing >= 0) {
			form.field = missing;
			render();
			shake();
			return;
		}
		const back = form.stage;
		form.stage = "loading";
		render();
		invoke("plugin_prepare", { plugin: form.plugin, command: form.command, params: formValues(form) }).then((prepared) => {
			if (state.form !== form) {
				return;
			}
			if (!prepared) {
				if (form.params.length) {
					form.stage = back === "loading" ? "form" : back;
				} else {
					state.form = null;
				}
				render();
				failPlugin();
				return;
			}
			form.token = prepared.token;
			form.preview = prepared.preview;
			if (prepared.risk === "read") {
				runPlugin();
				return;
			}
			form.stage = "preview";
			render();
		});
	}

	function runPlugin() {
		const form = state.form;
		if (form.risk === "high" && form.typed.trim() !== form.preview.confirm) {
			shake();
			return;
		}
		const confirm = bar.querySelector("[data-plugin-confirm]");
		const finish = (done) => {
			if (state.form !== form) {
				return;
			}
			state.form = null;
			render();
			if (done) {
				toast(t("bar.plugin.sent"), "success");
			} else {
				failPlugin();
			}
		};
		invoke("plugin_run", { token: form.token, confirmation: form.risk === "high" ? form.typed.trim() : null }).then((done) => {
			if (done && confirm) {
				window.HaloMotion.confirm(confirm, [...bar.querySelectorAll("[data-plugin-cancel]")]).then(() => finish(true));
			} else {
				finish(done);
			}
		});
	}

	function moveField(delta) {
		const form = state.form;
		form.field = (form.field + delta + form.params.length) % form.params.length;
		form.suggestions = [];
		form.suggestion = -1;
		render();
		requestCompletion();
	}

	function pickSuggestion(index) {
		const form = state.form;
		const suggestion = form.suggestions[index];
		if (!suggestion) {
			return;
		}
		form.values[form.params[form.field].name] = suggestion.value;
		form.suggestions = [];
		form.suggestion = -1;
		if (form.field < form.params.length - 1) {
			moveField(1);
		} else {
			render();
		}
	}

	function pluginKey(event) {
		const form = state.form;
		if (event.key === "Escape") {
			event.preventDefault();
			if (form.stage === "preview" && form.params.length) {
				form.stage = "form";
				form.typed = "";
			} else {
				state.form = null;
			}
			render();
			return true;
		}
		if (form.stage === "loading") {
			event.preventDefault();
			return true;
		}
		if (form.stage === "preview") {
			if (event.key === "Enter") {
				event.preventDefault();
				runPlugin();
				return true;
			}
			if (form.risk !== "high") {
				event.preventDefault();
			}
			return true;
		}
		const param = form.params[form.field];
		if (event.key === "Tab") {
			event.preventDefault();
			moveField(event.shiftKey ? -1 : 1);
		} else if ((event.key === "ArrowDown" || event.key === "ArrowUp") && form.suggestions.length) {
			event.preventDefault();
			const count = form.suggestions.length;
			form.suggestion = event.key === "ArrowDown" ? (form.suggestion + 1) % count : form.suggestion <= 0 ? count - 1 : form.suggestion - 1;
			renderSuggestions();
		} else if ((event.key === "ArrowRight" || event.key === "ArrowLeft") && param.type === "choice") {
			event.preventDefault();
			const index = param.choices.findIndex((choice) => choice.value === form.values[param.name]);
			form.values[param.name] = param.choices[(index + (event.key === "ArrowRight" ? 1 : -1) + param.choices.length) % param.choices.length].value;
			render();
		} else if (event.key === " " && param.type === "toggle") {
			event.preventDefault();
			form.values[param.name] = !form.values[param.name];
			render();
		} else if (event.key === "Enter") {
			event.preventDefault();
			if (form.suggestion >= 0) {
				pickSuggestion(form.suggestion);
			} else if (form.field < form.params.length - 1 && !event.ctrlKey) {
				moveField(1);
			} else {
				preparePlugin();
			}
		} else {
			return false;
		}
		return true;
	}

	const VIEW_ICONS = { list: "list", detail: "detail", form: "form", table: "table", log: "terminal" };
	const FILTERED = ["list", "table", "log"];

	function pluginViewItems() {
		return catalog.flatMap((plugin) => (plugin.views || []).map((view) => ({
			kind: "view",
			icon: ICONS[VIEW_ICONS[view.template]](),
			title: ptext(plugin.id, view.title),
			sub: [plugin.name, ptext(plugin.id, view.subtitle)].filter(Boolean).join(" · "),
			primary: { label: t("bar.view.open"), run: () => openPluginView(plugin, view) },
			more: []
		})));
	}

	function openPluginView(plugin, view) {
		const pview = { plugin: plugin.id, pluginName: plugin.name, id: view.id, title: ptext(plugin.id, view.title), template: view.template, content: null, selected: 0, field: 0, values: {}, closed: false, pending: null };
		state.pview = pview;
		state.view = "plugin";
		state.query = "";
		state.panel = false;
		state.picker = false;
		render();
		invoke("plugin_view_open", { plugin: plugin.id, view: view.id }).then((opened) => {
			if (state.pview !== pview) {
				return;
			}
			if (!opened) {
				leavePluginView(false);
				failPlugin();
				return;
			}
			pview.template = opened.template;
			pview.content = opened.content;
			for (const field of pview.content.fields || []) {
				pview.values[field.name] = field.value;
			}
			render();
		});
	}

	function leavePluginView(notify) {
		const pview = state.pview;
		if (pview && notify !== false && pview.content && !pview.closed) {
			invoke("plugin_view_close", { plugin: pview.plugin, view: pview.id });
		}
		state.pview = null;
		state.view = "list";
		state.query = "";
		state.panel = false;
		state.selected = 0;
		render();
	}

	function receiveView(payload) {
		const pview = state.pview;
		if (!pview || pview.plugin !== payload.plugin || pview.id !== payload.view) {
			return;
		}
		if (payload.closed) {
			pview.closed = true;
		} else {
			const before = selectedEntry(pview);
			pview.content = payload.content;
			const entries = viewEntries(pview);
			const kept = before ? entries.findIndex((entry) => entry.id === before.id) : -1;
			pview.selected = kept >= 0 ? kept : Math.min(pview.selected, Math.max(0, entries.length - 1));
		}
		if (state.view === "plugin" && !state.form) {
			render();
		}
	}

	function cellText(pview, cell) {
		return cell ? ptext(pview.plugin, cell.text) : "";
	}

	function viewEntries(pview) {
		const content = pview.content;
		if (!content) {
			return [];
		}
		const query = state.query;
		if (pview.template === "table") {
			return content.rows.filter((row) => matches({ title: content.columns.map((column) => cellText(pview, row.cells[column.id])).join(" ") }, query));
		}
		if (pview.template === "list") {
			return content.items.filter((item) => matches({ title: ptext(pview.plugin, item.title), sub: [ptext(pview.plugin, item.subtitle), ptext(pview.plugin, item.meta)].join(" ") }, query));
		}
		return [];
	}

	function rowLabel(pview, entry) {
		if (pview.template === "table") {
			const column = pview.content.columns[0];
			return column ? cellText(pview, entry.cells[column.id]) : "";
		}
		return ptext(pview.plugin, entry.title);
	}

	function selectedEntry(pview) {
		return viewEntries(pview)[pview.selected] || null;
	}

	function viewActions(pview) {
		const entry = selectedEntry(pview);
		return ((pview.content && pview.content.actions) || []).map((action) => ({ action, disabled: action.row && !entry }));
	}

	function primaryAction(pview) {
		return viewActions(pview).find((entry) => !entry.disabled) || null;
	}

	function toneStyle(tone) {
		const colors = { accent: "accent", success: "green", warning: "amber", danger: "red" };
		return colors[tone] ? " style=\"color: var(--" + colors[tone] + ")\"" : "";
	}

	function toneIcon(icon) {
		return icon && ICONS[icon] ? ICONS[icon]() : "";
	}

	function badgeHtml(pview, badge) {
		if (!badge) {
			return "";
		}
		const text = ptext(pview.plugin, badge.text);
		return "<div class=\"vstatus\"" + toneStyle(badge.tone) + ">" + toneIcon(badge.icon) + "<span class=\"text\" title=\"" + escape(text) + "\">" + escape(text) + "</span></div>";
	}

	function detailHtml(pview, detail) {
		if (!detail) {
			return "";
		}
		const title = ptext(pview.plugin, detail.title);
		const subtitle = ptext(pview.plugin, detail.subtitle);
		let html = "<div class=\"vdetail\">" + badgeHtml(pview, detail.status) + "<h2 class=\"vtitle\" title=\"" + escape(title) + "\">" + escape(title) + "</h2>";
		if (subtitle) {
			html += "<p class=\"vsub\" title=\"" + escape(subtitle) + "\">" + escape(subtitle) + "</p>";
		}
		if (detail.fields.length) {
			html += "<dl class=\"kv\">" + detail.fields.map((field) => {
				const value = ptext(pview.plugin, field.value);
				const label = ptext(pview.plugin, field.label);
				return "<dt class=\"prop-label\" title=\"" + escape(label) + "\">" + escape(label) + "</dt><dd class=\"prop-value\"" + toneStyle(field.tone) + " title=\"" + escape(value) + "\">" + escape(value) + "</dd>";
			}).join("") + "</dl>";
		}
		if (detail.body) {
			html += "<p class=\"vbody\">" + escape(ptext(pview.plugin, detail.body)) + "</p>";
		}
		return html + "</div>";
	}

	function tableHtml(pview, entries) {
		const columns = pview.content.columns;
		const grid = " style=\"grid-template-columns: " + columns.map((column) => column.width + "fr").join(" ") + "\"";
		let html = "<div class=\"vtable\" role=\"grid\"><div class=\"tr th\"" + grid + " role=\"row\">" + columns.map((column) => {
			const title = ptext(pview.plugin, column.title);
			return "<span class=\"td" + (column.align === "end" ? " end" : "") + "\" role=\"columnheader\" title=\"" + escape(title) + "\">" + escape(title) + "</span>";
		}).join("") + "</div>";
		html += entries.map((row, index) => "<div class=\"tr" + (index === pview.selected ? " selected" : "") + "\"" + grid + " role=\"row\" aria-selected=\"" + (index === pview.selected) + "\" data-vrow=\"" + index + "\">" + columns.map((column) => {
			const cell = row.cells[column.id];
			const text = cellText(pview, cell);
			return "<span class=\"td" + (column.align === "end" ? " end" : "") + "\" role=\"gridcell\"" + (cell ? toneStyle(cell.tone) : "") + ">" + (cell ? toneIcon(cell.icon) : "") + "<span class=\"text\" title=\"" + escape(text || "—") + "\">" + escape(text || "—") + "</span></span>";
		}).join("") + "</div>").join("");
		return html + "</div>";
	}

	function listHtml(pview, entries) {
		let html = "<div class=\"list vlist\">";
		let group = null;
		entries.forEach((item, index) => {
			const label = ptext(pview.plugin, item.group);
			if (label && label !== group) {
				html += "<div class=\"section\" title=\"" + escape(label) + "\">" + escape(label) + "</div>";
			}
			group = label || group;
			const title = ptext(pview.plugin, item.title);
			const subtitle = ptext(pview.plugin, item.subtitle);
			const meta = ptext(pview.plugin, item.meta);
			html += "<div class=\"row" + (index === pview.selected ? " selected" : "") + "\" role=\"option\" aria-selected=\"" + (index === pview.selected) + "\" data-vrow=\"" + index + "\"><span class=\"ricon\"" + toneStyle(item.tone) + ">" + (toneIcon(item.icon) || ICONS.dot()) + "</span><span class=\"rtitle\" title=\"" + escape(title) + "\">" + highlight(title, state.query) + "</span>";
			if (subtitle) {
				html += "<span class=\"rsub\" title=\"" + escape(subtitle) + "\">" + highlight(subtitle, state.query) + "</span>";
			}
			html += "<span class=\"rspace\"></span>" + (meta ? "<span class=\"racc\"><span class=\"meta\" title=\"" + escape(meta) + "\">" + escape(meta) + "</span></span>" : "") + "</div>";
		});
		return html + "</div>";
	}

	function logHtml(pview) {
		const lines = pview.content.lines.filter((line) => matches({ title: line.text }, state.query));
		return "<div class=\"vlog\" role=\"log\">" + lines.map((line) => {
			const time = line.at ? new Intl.DateTimeFormat(tr.language, { hour: "2-digit", minute: "2-digit", second: "2-digit" }).format(new Date(line.at)) : "";
			return "<div class=\"ll\">" + (time ? "<span class=\"lt\">" + escape(time) + "</span>" : "") + (line.icon ? "<span class=\"li\"" + toneStyle(line.tone) + ">" + toneIcon(line.icon) + "</span>" : "") + "<span class=\"lm\" title=\"" + escape(line.text) + "\">" + escape(line.text) + "</span></div>";
		}).join("") + "</div>";
	}

	function viewFieldHtml(pview, field, index) {
		const value = pview.values[field.name];
		const active = index === pview.field;
		let control;
		if (field.type === "choice") {
			control = "<div class=\"segments\">" + field.choices.map((choice) => {
				const title = ptext(pview.plugin, choice.title);
				return "<button class=\"" + (choice.value === value ? "on" : "") + "\" data-vchoice=\"" + index + "\" data-value=\"" + escape(choice.value) + "\" title=\"" + escape(title) + "\">" + escape(title) + "</button>";
			}).join("") + "</div>";
		} else if (field.type === "toggle") {
			control = "<button class=\"chip" + (value ? " on" : "") + "\" data-vtoggle=\"" + index + "\" aria-pressed=\"" + Boolean(value) + "\"><span>" + escape(t(value ? "bar.plugin.on" : "bar.plugin.off")) + "</span></button>";
		} else {
			control = "<input class=\"field-input\" data-vfield=\"" + index + "\" type=\"text\" spellcheck=\"false\" autocomplete=\"off\"" + (field.type === "number" ? " inputmode=\"decimal\"" : "") + " value=\"" + escape(value) + "\" placeholder=\"" + escape(ptext(pview.plugin, field.placeholder)) + "\" aria-label=\"" + escape(ptext(pview.plugin, field.title)) + "\">";
		}
		const label = ptext(pview.plugin, field.title);
		return "<div class=\"vfield" + (active ? " active" : "") + "\" data-vfield-row=\"" + index + "\"><span class=\"prop-label\" title=\"" + escape(label) + "\">" + escape(label) + (field.required ? "" : "<span class=\"optional\">" + escape(t("bar.plugin.optional")) + "</span>") + "</span><span class=\"prop-value\">" + control + "</span></div>";
	}

	function pluginViewBody(pview) {
		if (pview.closed) {
			return "<div class=\"empty\"><div class=\"glyph\">" + ICONS.stop() + "</div><h2>" + escape(t("bar.view.closed")) + "</h2><p>" + escape(t("bar.view.closedHint")) + "</p></div>";
		}
		if (!pview.content) {
			return "<div class=\"plugin-loading\">" + ICONS.spinner() + "<span>" + escape(t("bar.plugin.loading")) + "</span></div>";
		}
		const content = pview.content;
		const entries = viewEntries(pview);
		pview.selected = Math.max(0, Math.min(pview.selected, entries.length - 1));
		let html = pview.template === "detail" ? "" : badgeHtml(pview, content.status);
		const empty = () => "<div class=\"empty\"><div class=\"glyph\">" + ICONS.search() + "</div><h2>" + escape(state.query.trim() ? t("bar.empty.title", { query: state.query.trim() }) : ptext(pview.plugin, content.empty) || t("bar.view.empty")) + "</h2></div>";
		switch (pview.template) {
			case "table":
				return html + (entries.length ? tableHtml(pview, entries) : empty());
			case "list": {
				if (!entries.length) {
					return html + empty();
				}
				const selected = entries[pview.selected];
				if (content.items.some((item) => item.detail)) {
					return html + "<div class=\"vsplit\"><div class=\"vleft\">" + listHtml(pview, entries) + "</div><div class=\"vright\">" + (selected && selected.detail ? detailHtml(pview, selected.detail) : "") + "</div></div>";
				}
				return html + listHtml(pview, entries);
			}
			case "detail":
				return content.detail ? detailHtml(pview, Object.assign({}, content.detail, { status: content.detail.status || content.status })) : empty();
			case "form":
				return html + "<div class=\"vform\">" + content.fields.map((field, index) => viewFieldHtml(pview, field, index)).join("") + "</div>";
			case "log":
				return html + (content.lines.length ? logHtml(pview) : empty());
		}
		return html;
	}

	function renderPluginView() {
		const pview = state.pview;
		const filtered = FILTERED.includes(pview.template);
		let html = "<div class=\"input\"><span class=\"lead\">" + ICONS.search() + "</span><span class=\"chip\" title=\"" + escape(pview.pluginName + " · " + pview.title) + "\">" + ICONS[VIEW_ICONS[pview.template]]() + "<span>" + escape(pview.pluginName + " · " + pview.title) + "</span></span><input id=\"query\" type=\"text\" spellcheck=\"false\" autocomplete=\"off\"" + (filtered && !pview.closed ? "" : " readonly tabindex=\"-1\"") + " aria-label=\"" + escape(t("bar.view.filter")) + "\" placeholder=\"" + escape(filtered && !pview.closed ? t("bar.view.filter") : "") + "\"><span class=\"trail\">" + (pview.content && pview.content.busy && !pview.content.status ? ICONS.spinner() : "") + "</span></div><div class=\"divider\"></div>";
		html += "<div class=\"content pview " + pview.template + "\" id=\"pview\">" + pluginViewBody(pview) + "</div>";
		const actions = pview.content && !pview.closed ? viewActions(pview) : [];
		if (state.panel && actions.length) {
			html += "<div class=\"overlay\" role=\"menu\"><div class=\"head\">" + escape(pview.title) + "</div><div class=\"list\">" + actions.map((entry, index) => "<div class=\"row" + (index === state.panelSelected ? " selected" : "") + (entry.disabled ? " disabled" : "") + "\" role=\"menuitem\" data-vaction=\"" + index + "\"" + (entry.disabled ? " aria-disabled=\"true\"" : "") + "><span class=\"ricon\">" + (entry.action.risk === "read" ? ICONS.command() : ICONS.shield()) + "</span><span class=\"rtitle\">" + escape(ptext(pview.plugin, entry.action.title)) + "</span><span class=\"rspace\"></span></div>").join("") + "</div></div>";
		}
		if (state.form) {
			html += pluginHtml();
		}
		const updated = pview.content && pview.content.updatedAt ? t("bar.view.updated", { ago: since(pview.content.updatedAt) }) : "";
		const context = [pview.pluginName, updated].filter(Boolean).join(" · ");
		html += "<div class=\"footer\"><span class=\"ctx\">" + ICONS.logo() + "<span class=\"text\" title=\"" + escape(context) + "\">" + escape(context) + "</span></span>";
		const primary = actions.find((entry) => !entry.disabled);
		if (primary) {
			html += "<button class=\"act\" data-vprimary" + (pview.pending ? " disabled" : "") + ">" + escape(ptext(pview.plugin, primary.action.title)) + keys(pview.template === "form" ? [t("bar.key.ctrl"), "↵"] : ["↵"]) + "</button>";
		}
		if (actions.length > 1) {
			html += "<span class=\"vsep\"></span><button class=\"act secondary\" data-panel>" + escape(t("bar.action.actions")) + keys([t("bar.key.ctrl"), "K"]) + "</button>";
		}
		html += "<span class=\"vsep\"></span><button class=\"act secondary\" data-vback>" + escape(t("bar.answer.back")) + keys([t("bar.key.esc")]) + "</button></div>";
		const scroller = document.getElementById("pview");
		const stuck = !scroller || scroller.scrollTop + scroller.clientHeight >= scroller.scrollHeight - 24;
		bar.innerHTML = html;
		const input = document.getElementById("query");
		input.value = filtered ? state.query : "";
		const field = !state.form && pview.template === "form" && bar.querySelector(".vfield.active .field-input");
		const phrase = state.form && (bar.querySelector("#plugin-phrase"));
		(phrase || field || input).focus();
		if (field) {
			field.setSelectionRange(field.value.length, field.value.length);
		}
		const content = document.getElementById("pview");
		if (pview.template === "log" && stuck) {
			content.scrollTop = content.scrollHeight;
		}
		const selectedRow = content.querySelector("[data-vrow].selected");
		if (selectedRow) {
			selectedRow.scrollIntoView({ block: "nearest" });
		}
		afterRender();
	}

	function runViewAction(action) {
		const pview = state.pview;
		if (!pview || !pview.content || pview.pending) {
			return;
		}
		const entry = selectedEntry(pview);
		if (action.row && !entry) {
			shake();
			return;
		}
		const fields = pview.template === "form" ? pview.content.fields : [];
		const missing = fields.findIndex((field) => field.required && (pview.values[field.name] === "" || pview.values[field.name] === undefined || pview.values[field.name] === null));
		if (missing >= 0) {
			pview.field = missing;
			render();
			shake();
			return;
		}
		const values = {};
		for (const field of fields) {
			const value = pview.values[field.name];
			if (value !== "" && value !== undefined && value !== null) {
				values[field.name] = typeof value === "string" ? value.trim() : value;
			}
		}
		state.panel = false;
		pview.pending = action.id;
		render();
		const done = (ok) => {
			if (state.pview === pview) {
				pview.pending = null;
				render();
			}
			if (!ok) {
				failPlugin();
			}
		};
		invoke("plugin_view_prepare", { plugin: pview.plugin, view: pview.id, action: action.id, row: action.row ? entry.id : null, values }).then((prepared) => {
			if (!prepared) {
				done(false);
				return;
			}
			if (prepared.risk === "read") {
				invoke("plugin_run", { token: prepared.token, confirmation: null }).then((ran) => done(Boolean(ran)));
				return;
			}
			pview.pending = null;
			const subject = action.row ? rowLabel(pview, entry) : "";
			state.form = { plugin: pview.plugin, pluginName: pview.pluginName, command: null, title: [ptext(pview.plugin, action.title), subject].filter(Boolean).join(" · "), risk: prepared.risk, params: [], values: {}, field: 0, suggestions: [], suggestion: -1, stage: "preview", preview: prepared.preview, token: prepared.token, typed: "" };
			render();
		});
	}

	function moveViewField(delta) {
		const pview = state.pview;
		const count = pview.content.fields.length;
		pview.field = (pview.field + delta + count) % count;
		render();
	}

	function pluginViewKey(event) {
		const pview = state.pview;
		const actions = pview.content && !pview.closed ? viewActions(pview) : [];
		if (event.key === "k" && event.ctrlKey) {
			event.preventDefault();
			if (actions.length) {
				state.panel = !state.panel;
				state.panelSelected = 0;
				render();
			}
			return;
		}
		if (state.panel) {
			event.preventDefault();
			if (event.key === "ArrowDown" || event.key === "ArrowUp") {
				state.panelSelected = (state.panelSelected + (event.key === "ArrowDown" ? 1 : -1) + actions.length) % actions.length;
				render();
			} else if (event.key === "Enter") {
				const entry = actions[state.panelSelected];
				if (entry && !entry.disabled) {
					runViewAction(entry.action);
				} else {
					shake();
				}
			} else if (event.key === "Escape") {
				state.panel = false;
				render();
			}
			return;
		}
		if (event.key === "Escape") {
			event.preventDefault();
			if (state.query) {
				state.query = "";
				pview.selected = 0;
				render();
			} else {
				leavePluginView();
			}
			return;
		}
		const primary = primaryAction(pview);
		if (pview.template === "form" && pview.content && !pview.closed) {
			const field = pview.content.fields[pview.field];
			if (event.key === "Tab") {
				event.preventDefault();
				moveViewField(event.shiftKey ? -1 : 1);
			} else if (event.key === "Enter") {
				event.preventDefault();
				if (event.ctrlKey || pview.field === pview.content.fields.length - 1) {
					if (primary) {
						runViewAction(primary.action);
					}
				} else {
					moveViewField(1);
				}
			} else if ((event.key === "ArrowRight" || event.key === "ArrowLeft") && field && field.type === "choice") {
				event.preventDefault();
				const index = field.choices.findIndex((choice) => choice.value === pview.values[field.name]);
				pview.values[field.name] = field.choices[(index + (event.key === "ArrowRight" ? 1 : -1) + field.choices.length) % field.choices.length].value;
				render();
			} else if (event.key === " " && field && field.type === "toggle") {
				event.preventDefault();
				pview.values[field.name] = !pview.values[field.name];
				render();
			}
			return;
		}
		const count = viewEntries(pview).length;
		if ((event.key === "ArrowDown" || event.key === "ArrowUp") && count) {
			event.preventDefault();
			pview.selected = (pview.selected + (event.key === "ArrowDown" ? 1 : -1) + count) % count;
			render();
		} else if (event.key === "Enter") {
			event.preventDefault();
			if (primary) {
				runViewAction(primary.action);
			}
		}
	}

	function pluginViewClick(event) {
		const pview = state.pview;
		if (event.target.closest("[data-vback]")) {
			leavePluginView();
			return true;
		}
		if (event.target.closest("[data-panel]")) {
			state.panel = !state.panel;
			state.panelSelected = 0;
			render();
			return true;
		}
		if (event.target.closest("[data-vprimary]")) {
			const primary = primaryAction(pview);
			if (primary) {
				runViewAction(primary.action);
			}
			return true;
		}
		const actionRow = event.target.closest("[data-vaction]");
		if (actionRow) {
			const entry = viewActions(pview)[Number(actionRow.dataset.vaction)];
			if (entry && !entry.disabled) {
				runViewAction(entry.action);
			} else {
				shake();
			}
			return true;
		}
		const row = event.target.closest("[data-vrow]");
		if (row) {
			pview.selected = Number(row.dataset.vrow);
			render();
			return true;
		}
		const choice = event.target.closest("[data-vchoice]");
		if (choice) {
			pview.field = Number(choice.dataset.vchoice);
			pview.values[pview.content.fields[pview.field].name] = choice.dataset.value;
			render();
			return true;
		}
		const toggle = event.target.closest("[data-vtoggle]");
		if (toggle) {
			pview.field = Number(toggle.dataset.vtoggle);
			const name = pview.content.fields[pview.field].name;
			pview.values[name] = !pview.values[name];
			render();
			return true;
		}
		const fieldRow = event.target.closest("[data-vfield-row]");
		if (fieldRow) {
			if (Number(fieldRow.dataset.vfieldRow) !== pview.field) {
				pview.field = Number(fieldRow.dataset.vfieldRow);
				render();
			}
			return true;
		}
		return false;
	}

	function render() {
		if (state.view === "plugin" && state.pview) {
			renderPluginView();
			return;
		}
		if (state.view === "answer" && conversation) {
			renderAnswer();
			return;
		}
		const list = groups();
		const items = visibleItems(list);
		state.selected = Math.max(0, Math.min(state.selected, items.length - 1));
		const current = items[state.selected];
		const prefixChip = state.prefix ? "<span class=\"chip\">" + ({ ">": ICONS.command(), "@": ICONS.at(), "#": ICONS.hash(), "?": ICONS.help() })[state.prefix] + "<span>" + escape(t({ ">": "bar.prefix.commands", "@": "bar.prefix.projects", "#": "bar.prefix.history", "?": "bar.prefix.help" }[state.prefix])) + "</span></span>" : state.source ? "<span class=\"chip\">" + ICONS.search() + "<span>" + escape(state.source.title) + "</span></span>" : "";
		let html = "<div class=\"input\"><span class=\"lead\">" + ICONS.search() + "</span>" + prefixChip + imagesHtml() + "<input id=\"query\" type=\"text\" spellcheck=\"false\" autocomplete=\"off\" role=\"combobox\" aria-expanded=\"true\" aria-controls=\"results\" aria-label=\"" + escape(t("bar.input.label")) + "\" placeholder=\"" + escape(t(state.prefix || state.source ? "bar.input.filter" : images.length ? "bar.images.placeholder" : "bar.input.placeholder")) + "\"><span class=\"trail\">" + dictateChip() + (state.prefix ? "" : modelChip()) + "</span></div><div class=\"divider\"></div>";
		html += correctionHtml();
		html += "<div class=\"content\" id=\"results\" role=\"listbox\">";
		const notice = !state.prefix && claudeNotice();
		if (notice) {
			html += "<div class=\"notice\"><span class=\"text\">" + escape(t(notice.text)) + "</span><button class=\"btn\" data-notice>" + escape(t(notice.action)) + "</button></div>";
		}
		if (items.length) {
			html += "<div class=\"list\">";
			let index = 0;
			for (const group of list.filter((entry) => entry.items.length)) {
				html += "<div class=\"section\">" + escape(group.label) + "<span class=\"count\">" + group.items.length + "</span></div>";
				for (const item of group.items) {
					html += rowHtml(item, index++, state.query);
				}
			}
			html += "</div>";
		} else if (!state.source || pluginResults.query === currentSearch()) {
			html += emptyHtml(state.query);
		}
		html += "</div>";
		if (state.picker) {
			html += pickerHtml();
		}
		if (state.form) {
			html += pluginHtml();
		}
		if (state.panel && current && current.more.length) {
			html += "<div class=\"overlay\" role=\"menu\"><div class=\"head\">" + escape(current.title) + "</div><div class=\"list\">" + [{ icon: current.icon || ICONS.command(), label: current.primary.label }].concat(current.more).map((action, index) => "<div class=\"row" + (index === state.panelSelected ? " selected" : "") + "\" role=\"menuitem\" data-action-index=\"" + index + "\"><span class=\"ricon\">" + action.icon + "</span><span class=\"rtitle\">" + escape(action.label) + "</span><span class=\"rspace\"></span>" + (index === 0 ? keys(["↵"]) : "") + "</div>").join("") + "</div></div>";
		}
		const claude = data.claude || {};
		const context = claude.version ? t("bar.footer.version", { version: claude.version.replace(/\s*\(Claude Code\)/, "") }) : t("bar.footer.noClaude");
		html += "<div class=\"footer\"><span class=\"ctx\">" + ICONS.logo() + "<span class=\"text\">" + escape(context) + "</span></span>";
		if (current) {
			html += "<button class=\"act\" data-primary" + (current.primary.disabled ? " disabled" : "") + ">" + escape(current.primary.label) + keys(["↵"]) + "</button>";
			if (current.more.length) {
				html += "<span class=\"vsep\"></span><button class=\"act secondary\" data-panel>" + escape(t("bar.action.actions")) + keys([t("bar.key.ctrl"), "K"]) + "</button>";
			}
		}
		html += "</div>";
		const previous = document.getElementById("query");
		const selection = previous ? [previous.selectionStart, previous.selectionEnd] : null;
		bar.innerHTML = html;
		const input = document.getElementById("query");
		input.value = state.query;
		if (selection) {
			input.setSelectionRange(selection[0], selection[1]);
		}
		const field = state.form && (bar.querySelector("#plugin-phrase") || bar.querySelector(".plugin-form .field.active .field-input"));
		(field || input).focus();
		if (field && field.classList.contains("field-input")) {
			field.setSelectionRange(field.value.length, field.value.length);
		}
		const selectedRow = bar.querySelector(".content .row.selected");
		if (selectedRow) {
			selectedRow.scrollIntoView({ block: "nearest" });
			input.setAttribute("aria-activedescendant", "");
		}
		afterRender();
	}

	function currentItem() {
		return visibleItems(groups())[state.selected];
	}

	function setPrefix(prefix) {
		state.prefix = prefix;
		state.query = "";
		state.selected = 0;
		render();
	}

	function rememberInput() {
		const text = (state.prefix || "") + state.query.trim();
		if (!state.query.trim()) {
			return;
		}
		try {
			const past = JSON.parse(localStorage.getItem("halo.launcher.inputs") || "[]").filter((entry) => entry !== text);
			localStorage.setItem("halo.launcher.inputs", JSON.stringify([text].concat(past).slice(0, HISTORY_LIMIT)));
		} catch {
			return;
		}
	}

	function pastInputs() {
		try {
			return JSON.parse(localStorage.getItem("halo.launcher.inputs") || "[]");
		} catch {
			return [];
		}
	}

	function activate(item, action) {
		const chosen = action || (item && item.primary);
		if (!chosen || chosen.disabled) {
			return;
		}
		rememberInput();
		chosen.run();
	}

	function invoke(command, args) {
		if (!tauri) {
			return Promise.resolve(window.HaloLauncherDemo && window.HaloLauncherDemo.call ? window.HaloLauncherDemo.call(command, args || {}) : null);
		}
		return tauri.core.invoke(command, args || {}).catch(() => null);
	}

	function runAction(action, target, folder) {
		invoke("launcher_run", { action, target: target || null, folder: folder || null }).then((done) => {
			if (done === false) {
				shake();
				toast(t("bar.feedback.failed"), "error");
			}
		});
	}

	function copy(text) {
		if (!navigator.clipboard) {
			shake();
			return;
		}
		navigator.clipboard.writeText(text).then(() => toast(t("bar.feedback.copied"), "success"), () => toast(t("bar.feedback.copyFailed"), "error"));
	}

	const { MOTION } = window.HaloMotion;
	const animate = (element, frames, duration, easing) => window.HaloMotion.play(element, frames, duration, easing);
	let shown = { overlay: null, view: null, toast: null, items: null, glide: null };

	function shake() {
		window.HaloMotion.shake(bar);
	}

	function toast(text, tone) {
		const existing = bar.querySelector(".toast");
		if (existing) {
			existing.remove();
		}
		const element = document.createElement("div");
		element.className = "toast" + (tone ? " " + tone : "");
		element.setAttribute("role", "status");
		element.textContent = text;
		bar.appendChild(element);
		animate(element, [{ opacity: 0, transform: "translate(-50%, 6px)" }, { opacity: 1, transform: "translate(-50%, 0)" }], MOTION.base);
		clearTimeout(shown.toast);
		shown.toast = setTimeout(() => {
			const fade = animate(element, [{ opacity: 1 }, { opacity: 0 }], MOTION.quick, MOTION.exit);
			if (fade) {
				fade.onfinish = () => element.remove();
			} else {
				element.remove();
			}
		}, 1600);
	}

	function afterRender() {
		const overlay = bar.querySelector(".overlay");
		const key = overlay ? overlay.className : null;
		if (overlay && key !== shown.overlay) {
			window.HaloMotion.appear(overlay);
		}
		shown.overlay = key;
		const list = bar.querySelector(".content .list");
		const rows = list ? [...list.querySelectorAll(":scope > .row")] : [];
		const items = rows.map((row) => row.textContent).join("|");
		if (items !== shown.items) {
			window.HaloMotion.stagger(rows.slice(0, 12));
			shown.glide = null;
		}
		shown.items = items;
		shown.glide = window.HaloMotion.glide(list, list && list.querySelector(":scope > .row.selected"), shown.glide);
		const view = state.view === "answer" && conversation ? "answer" : state.view === "plugin" && state.pview ? "plugin:" + state.pview.id : "list";
		if (view !== shown.view && shown.view !== null) {
			animate(bar.querySelector(".content"), [{ opacity: 0, transform: "translateY(4px)" }, { opacity: 1, transform: "none" }], MOTION.base);
		}
		shown.view = view;
	}

	function close(restore) {
		if (state.pview && state.pview.content && !state.pview.closed) {
			invoke("plugin_view_close", { plugin: state.pview.plugin, view: state.pview.id });
			state.pview.closed = true;
		}
		const leaving = animate(bar, [{ opacity: 1, transform: "none" }, { opacity: 0, transform: "translateY(-6px) scale(0.98)" }], MOTION.quick, MOTION.exit);
		const done = () => invoke("launcher_close", { restore: restore !== false });
		if (leaving) {
			leaving.onfinish = done;
		} else {
			done();
		}
	}

	function move(delta) {
		const count = visibleItems(groups()).length;
		if (!count) {
			return;
		}
		state.selected = (state.selected + delta + count) % count;
		render();
	}

	bar.addEventListener("input", (event) => {
		if (event.target.id === "plugin-phrase" && state.form) {
			state.form.typed = event.target.value;
			const confirm = bar.querySelector("[data-plugin-confirm]");
			if (confirm) {
				confirm.disabled = state.form.typed.trim() !== state.form.preview.confirm;
			}
			return;
		}
		if (event.target.dataset.vfield !== undefined && state.pview) {
			const pview = state.pview;
			pview.field = Number(event.target.dataset.vfield);
			pview.values[pview.content.fields[pview.field].name] = event.target.value;
			return;
		}
		if (event.target.id === "query" && state.view === "plugin" && state.pview) {
			state.query = event.target.value;
			state.pview.selected = 0;
			render();
			return;
		}
		if (event.target.dataset.fieldIndex !== undefined && state.form) {
			state.form.field = Number(event.target.dataset.fieldIndex);
			state.form.values[state.form.params[state.form.field].name] = event.target.value;
			requestCompletion();
			return;
		}
		if (event.target.id !== "query") {
			return;
		}
		let value = event.target.value;
		if (!state.prefix && value.length === 1 && PREFIXES[value]) {
			state.prefix = value;
			value = "";
		}
		const keyword = !state.prefix && !state.source && /^([a-z0-9]{1,16}) ([\s\S]*)$/.exec(value);
		const source = keyword && sourceFor(keyword[1]);
		if (source) {
			state.source = source;
			value = keyword[2];
		}
		state.query = value;
		state.selected = 0;
		state.panel = false;
		state.recall = -1;
		searchPlugins();
		render();
	});

	function pickerKey(event) {
		const models = pickerModels();
		const efforts = [null].concat(models[state.pickerModel].efforts);
		if (event.key === "ArrowDown" || event.key === "ArrowUp") {
			state.pickerModel = (state.pickerModel + (event.key === "ArrowDown" ? 1 : -1) + models.length) % models.length;
			state.pickerEffort = 0;
		} else if (event.key === "ArrowRight" || event.key === "ArrowLeft") {
			state.pickerEffort = (state.pickerEffort + (event.key === "ArrowRight" ? 1 : -1) + efforts.length) % efforts.length;
		} else if (event.key === "Enter") {
			choice = { model: models[state.pickerModel].value, effort: efforts[state.pickerEffort] };
			state.picker = false;
		} else if (event.key === "Escape") {
			state.picker = false;
		} else {
			return false;
		}
		event.preventDefault();
		render();
		return true;
	}

	function openPicker() {
		const models = pickerModels();
		state.pickerModel = Math.max(0, models.findIndex((entry) => entry.value === choice.model));
		state.pickerEffort = Math.max(0, [null].concat(models[state.pickerModel].efforts).indexOf(choice.effort));
		state.picker = !state.picker;
		state.panel = false;
		render();
	}

	document.addEventListener("keydown", (event) => {
		if (correctionKey(event)) {
			return;
		}
		if (event.key === "z" && event.ctrlKey && !event.shiftKey && dictated.length && undoDictation(event)) {
			return;
		}
		if (state.form) {
			if (!pluginKey(event) && event.target.id === "query" && event.key.length === 1) {
				event.preventDefault();
			}
			return;
		}
		if (state.view === "plugin" && state.pview) {
			pluginViewKey(event);
			return;
		}
		if (event.key === "Backspace" && images.length && event.target.id === "query" && event.target.selectionStart === 0 && event.target.selectionEnd === 0) {
			event.preventDefault();
			removeImage(images.length - 1);
			return;
		}
		if (event.key === "m" && event.ctrlKey) {
			event.preventDefault();
			openPicker();
			return;
		}
		if (state.picker && pickerKey(event)) {
			return;
		}
		if (state.promotion && promotionKey(event)) {
			return;
		}
		if (event.key === "t" && event.ctrlKey && state.view === "answer" && conversation && conversation.task) {
			event.preventDefault();
			taskTerminal();
			return;
		}
		if (event.key === "p" && event.ctrlKey && state.view === "answer" && !(conversation && conversation.task)) {
			event.preventDefault();
			openPromotion();
			return;
		}
		if (event.key === "." && event.ctrlKey) {
			event.preventDefault();
			stopQuestion();
			return;
		}
		if (state.view === "answer" && conversation) {
			if (event.key === "Enter") {
				event.preventDefault();
				followUp(document.getElementById("query").value);
			} else if (event.key === "Escape") {
				event.preventDefault();
				state.view = "list";
				render();
			}
			return;
		}
		const item = currentItem();
		if (event.key === "k" && event.ctrlKey) {
			event.preventDefault();
			if (item && item.more.length) {
				state.panel = !state.panel;
				state.panelSelected = 0;
				render();
			}
			return;
		}
		if (state.panel && item) {
			const actions = [item.primary].concat(item.more);
			if (event.key === "ArrowDown" || event.key === "ArrowUp") {
				event.preventDefault();
				state.panelSelected = (state.panelSelected + (event.key === "ArrowDown" ? 1 : -1) + actions.length) % actions.length;
				render();
			} else if (event.key === "Enter") {
				event.preventDefault();
				activate(item, actions[state.panelSelected]);
			} else if (event.key === "Escape") {
				event.preventDefault();
				state.panel = false;
				render();
			}
			return;
		}
		if (event.key === "ArrowDown") {
			event.preventDefault();
			move(1);
		} else if (event.key === "ArrowUp") {
			event.preventDefault();
			const past = pastInputs();
			if ((!state.query && !state.prefix && state.recall === -1 && state.selected === 0) || state.recall >= 0) {
				if (!past.length) {
					return;
				}
				state.recall = Math.min(state.recall + 1, past.length - 1);
				const entry = past[state.recall];
				state.prefix = PREFIXES[entry[0]] ? entry[0] : null;
				state.query = state.prefix ? entry.slice(1) : entry;
				state.selected = 0;
				render();
			} else {
				move(-1);
			}
		} else if (event.key === "Enter") {
			event.preventDefault();
			activate(item);
		} else if (event.key === "Escape") {
			event.preventDefault();
			if (state.query) {
				state.query = "";
				state.recall = -1;
				searchPlugins();
				render();
			} else if (state.source) {
				setSource(null);
			} else if (state.prefix) {
				setPrefix(null);
			} else {
				close(true);
			}
		} else if (event.key === "Backspace" && !state.query && state.prefix) {
			event.preventDefault();
			setPrefix(null);
		} else if (event.key === "Backspace" && !state.query && state.source) {
			event.preventDefault();
			setSource(null);
		}
	});

	bar.addEventListener("mousemove", (event) => {
		const row = event.target.closest(".content .row[data-index]");
		if (row && Number(row.dataset.index) !== state.selected) {
			state.selected = Number(row.dataset.index);
			const previous = bar.querySelector(".content .row.selected");
			if (previous) {
				previous.classList.remove("selected");
				previous.setAttribute("aria-selected", "false");
			}
			row.classList.add("selected");
			row.setAttribute("aria-selected", "true");
			if (row.parentElement && row.parentElement.classList.contains("list")) {
				shown.glide = window.HaloMotion.glide(row.parentElement, row, shown.glide);
			}
		}
	});

	bar.addEventListener("click", (event) => {
		if (state.form && pluginClick(event)) {
			return;
		}
		if (state.view === "plugin" && state.pview && pluginViewClick(event)) {
			return;
		}
		if (event.target.closest("[data-dictate-stop]")) {
			invoke("voice_stop");
			return;
		}
		const removal = event.target.closest("[data-image-remove]");
		if (removal) {
			removeImage(Number(removal.dataset.imageRemove));
			return;
		}
		if (event.target.closest("[data-picker]")) {
			openPicker();
			return;
		}
		const modelRow = event.target.closest("[data-model-index]");
		if (modelRow) {
			state.pickerModel = Number(modelRow.dataset.modelIndex);
			state.pickerEffort = 0;
			render();
			return;
		}
		const effortButton = event.target.closest("[data-effort-index]");
		if (effortButton) {
			const models = pickerModels();
			choice = { model: models[state.pickerModel].value, effort: [null].concat(models[state.pickerModel].efforts)[Number(effortButton.dataset.effortIndex)] };
			state.picker = false;
			render();
			return;
		}
		if (event.target.closest("[data-promote]")) {
			openPromotion();
			return;
		}
		if (event.target.closest("[data-terminal]")) {
			cycleTerminal();
			return;
		}
		const decide = event.target.closest("[data-decide]");
		if (decide) {
			answerPermission(decide);
			return;
		}
		if (event.target.closest("[data-task-terminal]")) {
			taskTerminal();
			return;
		}
		if (event.target.closest("[data-task-copy]")) {
			copyTaskCommand();
			return;
		}
		if (event.target.closest("[data-remote-toggle]")) {
			toggleRemote();
			return;
		}
		if (event.target.closest("[data-copy-command]")) {
			copyPromotion();
			return;
		}
		const folderRow = event.target.closest("[data-folder-index]");
		if (folderRow) {
			state.promotion.folder = Number(folderRow.dataset.folderIndex);
			runTask();
			return;
		}
		const modeButton = event.target.closest("[data-mode-index]");
		if (modeButton) {
			state.promotion.mode = Number(modeButton.dataset.modeIndex);
			render();
			return;
		}
		if (event.target.closest("[data-stop]")) {
			stopQuestion();
			return;
		}
		if (event.target.closest("[data-follow]")) {
			followUp(document.getElementById("query").value);
			return;
		}
		if (event.target.closest("[data-back]")) {
			state.view = "list";
			render();
			return;
		}
		const item = currentItem();
		const actionRow = event.target.closest("[data-action-index]");
		if (actionRow && item) {
			activate(item, [item.primary].concat(item.more)[Number(actionRow.dataset.actionIndex)]);
			return;
		}
		if (event.target.closest("[data-notice]")) {
			const notice = claudeNotice();
			if (notice) {
				notice.run();
			}
			return;
		}
		if (event.target.closest("[data-panel]")) {
			state.panel = !state.panel;
			state.panelSelected = 0;
			render();
			return;
		}
		if (event.target.closest("[data-primary]")) {
			activate(item);
			return;
		}
		const row = event.target.closest(".content .row[data-index]");
		if (row) {
			state.selected = Number(row.dataset.index);
			activate(currentItem());
		}
	});

	document.addEventListener("paste", (event) => {
		if (!acceptsImages()) {
			return;
		}
		const clipboard = event.clipboardData;
		const files = clipboard ? [...clipboard.files] : [];
		if (files.length) {
			event.preventDefault();
			attachImages(files);
			return;
		}
		if (clipboard && [...clipboard.types].some((type) => type.startsWith("text/"))) {
			return;
		}
		invoke("launcher_clipboard_images").then((list) => {
			if (list && list.length) {
				attachImages(list);
			}
		});
	});

	const carriesFiles = (event) => Boolean(event.dataTransfer) && [...event.dataTransfer.types].includes("Files");

	document.addEventListener("dragover", (event) => {
		if (carriesFiles(event)) {
			event.preventDefault();
			event.dataTransfer.dropEffect = acceptsImages() ? "copy" : "none";
			bar.classList.toggle("dropping", acceptsImages());
		}
	});

	document.addEventListener("dragleave", (event) => {
		if (!event.relatedTarget) {
			bar.classList.remove("dropping");
		}
	});

	document.addEventListener("drop", (event) => {
		event.preventDefault();
		bar.classList.remove("dropping");
		if (acceptsImages() && event.dataTransfer && event.dataTransfer.files.length) {
			attachImages([...event.dataTransfer.files]);
		}
	});

	function pluginClick(event) {
		const form = state.form;
		if (event.target.closest("[data-plugin-cancel]")) {
			pluginKey(new KeyboardEvent("keydown", { key: "Escape" }));
			return true;
		}
		if (event.target.closest("[data-plugin-confirm]")) {
			runPlugin();
			return true;
		}
		const suggestion = event.target.closest("[data-suggestion-index]");
		if (suggestion) {
			pickSuggestion(Number(suggestion.dataset.suggestionIndex));
			return true;
		}
		const choice = event.target.closest("[data-choice]");
		if (choice) {
			form.field = Number(choice.dataset.choice);
			form.values[form.params[form.field].name] = choice.dataset.value;
			render();
			return true;
		}
		const toggle = event.target.closest("[data-toggle]");
		if (toggle) {
			form.field = Number(toggle.dataset.toggle);
			form.values[form.params[form.field].name] = !form.values[form.params[form.field].name];
			render();
			return true;
		}
		const field = event.target.closest("[data-field]");
		if (field) {
			if (Number(field.dataset.field) !== form.field) {
				form.field = Number(field.dataset.field);
				form.suggestions = [];
				form.suggestion = -1;
				render();
				requestCompletion();
			}
			return true;
		}
		return Boolean(event.target.closest(".plugin-form"));
	}

	async function loadPlugins() {
		const [list, locales] = await Promise.all([invoke("plugin_catalog"), invoke("plugin_locales")]);
		catalog = list || [];
		for (const [plugin, catalogs] of Object.entries(locales || {})) {
			tr.register(plugin, catalogs);
		}
	}

	async function open() {
		if (state.pview && state.pview.content && !state.pview.closed) {
			invoke("plugin_view_close", { plugin: state.pview.plugin, view: state.pview.id });
		}
		state = fresh();
		for (const image of takeImages()) {
			URL.revokeObjectURL(image.url);
		}
		pluginResults = { query: null, list: [] };
		shown = { overlay: null, view: null, toast: null, items: null, glide: null };
		render();
		animate(bar, [{ opacity: 0, transform: "translateY(-8px) scale(0.97)" }, { opacity: 1, transform: "none" }], MOTION.slow);
		const [fetched] = await Promise.all([invoke("launcher_data"), loadPlugins()]);
		if (fetched) {
			data = fetched;
			window.HaloMotion.setSounds(data.sounds);
			render();
		}
	}

	window.HaloLauncher = {
		state: () => ({ query: state.query, prefix: state.prefix, selected: state.selected, panel: state.panel, items: visibleItems(groups()).length }),
		offer(reason) {
			receiveOffer({ question: 1, reason });
		},
		task(folder, mode, permissions) {
			if (conversation) {
				state.promotion = null;
				conversation.task = { folder, mode };
				conversation.status = "streaming";
				conversation.turns.push({ role: "user", text: t("bar.task.goAhead") }, { role: "assistant", text: "", tools: [{ name: "Read", detail: "migrations/0042_users.sql" }] });
				conversation.permissions = permissions || [];
				render();
			}
		},
		voice(update) {
			voiceUpdate(Object.assign({ target: "bar", levels: [], text: "", reason: null }, update));
		},
		correction(raw, text, rephrased) {
			correction = { state: "ready", region: { start: 0, text: raw }, send: false, raw, text, rephrased };
			render();
		},
		toggleRemote() {
			if (state.promotion) {
				toggleRemote();
			}
		},
		promote() {
			openPromotion();
		},
		async load(value) {
			data = value;
			state = fresh();
			await loadPlugins();
			render();
		},
		simulate(question, events, picked) {
			choice = picked || choice;
			conversation = { id: 1, status: "streaming", model: null, turns: [{ role: "user", text: question, images: takeImages().map((image) => image.url) }, { role: "assistant", text: "", tools: [] }] };
			state.view = "answer";
			for (const event of events) {
				receive({ id: 1, event });
			}
			render();
		},
		picker() {
			openPicker();
		},
		attach(entries) {
			return attachImages(entries);
		},
		pluginView(pluginId, viewId) {
			const plugin = catalog.find((entry) => entry.id === pluginId);
			const view = plugin && (plugin.views || []).find((entry) => entry.id === viewId);
			if (view) {
				openPluginView(plugin, view);
			}
		},
		receiveView(payload) {
			receiveView(payload);
		},
		pluginCommand(pluginId, commandId) {
			const plugin = catalog.find((entry) => entry.id === pluginId);
			const command = plugin && plugin.commands.find((entry) => entry.id === commandId);
			if (command) {
				openPluginCommand(plugin, command);
			}
		},
		reveal() {
			shown = { overlay: null, view: null, toast: null, items: null, glide: null };
			animate(bar, [{ opacity: 0, transform: "translateY(-8px) scale(0.97)" }, { opacity: 1, transform: "none" }], MOTION.slow);
		}
	};

	document.fonts.ready.then(async () => {
		if (tauri) {
			const info = await invoke("locale_info");
			tr = await loadTranslator([info ? info.language : navigator.language]);
			document.documentElement.lang = tr.language;
			tauri.event.listen("halo://language", async (event) => {
				tr = await loadTranslator([event.payload.language]);
				document.documentElement.lang = tr.language;
				await loadPlugins();
				render();
			});
			const appearance = await invoke("settings_info");
			window.HaloAppearance.apply(appearance);
			tauri.event.listen("halo://settings", (event) => window.HaloAppearance.apply(event.payload));
			tauri.event.listen("launcher://open", open);
			tauri.event.listen("launcher://stream", (event) => receive(event.payload));
			tauri.event.listen("launcher://promote-offer", (event) => receiveOffer(event.payload));
			tauri.event.listen("launcher://task-permissions", (event) => receivePermissions(event.payload));
			tauri.event.listen("launcher://view", (event) => receiveView(event.payload));
			tauri.event.listen("halo://voice", (event) => voiceUpdate(event.payload));
			tauri.event.listen("launcher://read", () => {
				const turn = conversation && [...conversation.turns].reverse().find((entry) => entry.role === "assistant" && entry.text);
				if (turn) {
					invoke("voice_read", { text: turn.text });
					toast(t("bar.voice.reading"), "success");
				} else {
					toast(t("bar.voice.nothingToRead"), "error");
				}
			});
			render();
		} else {
			tr = await loadTranslator([params.get("lang"), navigator.language]);
			document.documentElement.lang = tr.language;
			if (window.HaloLauncherDemo) {
				await window.HaloLauncherDemo.start(window.HaloLauncher, params);
			}
		}
		window.__ready = true;
	});
})();