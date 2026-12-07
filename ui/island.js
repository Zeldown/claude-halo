(function () {
	const TAU = Math.PI * 2;
	const { SIZES, deriveMode, alertKey, modeKey } = window.HaloMode;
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

	const ui = { surface: "hidden", hover: false, pinned: false, dismissed: [], dismissedAlerts: [], selections: {} };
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

	function nowMs() {
		return virtualNow !== null ? virtualNow : Date.now() + clockOffset;
	}

	function escape(text) {
		return String(text === null || text === undefined ? "" : text).replace(/[&<>"']/g, (character) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", "\"": "&quot;", "'": "&#39;" })[character]);
	}

	const ICONS = {
		spinner: (small) => "<svg class=\"icon" + (small ? " small" : "") + " spin\" viewBox=\"0 0 16 16\"><circle cx=\"8\" cy=\"8\" r=\"6\" fill=\"none\" stroke=\"rgba(255,255,255,0.16)\" stroke-width=\"1.75\"/><path d=\"M8 2 A6 6 0 0 1 14 8\" fill=\"none\" stroke=\"#EDEEF0\" stroke-width=\"1.75\" stroke-linecap=\"round\"/></svg>",
		check: (small) => "<svg class=\"icon" + (small ? " small" : "") + "\" viewBox=\"0 0 16 16\"><circle cx=\"8\" cy=\"8\" r=\"7\" fill=\"#4CB782\"/><path d=\"M5 8.2 L7.1 10.2 L11 6\" fill=\"none\" stroke=\"#000\" stroke-width=\"1.6\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/></svg>",
		question: (small) => "<svg class=\"icon" + (small ? " small" : "") + "\" viewBox=\"0 0 16 16\"><circle cx=\"8\" cy=\"8\" r=\"6.25\" fill=\"none\" stroke=\"#7C86F2\" stroke-width=\"1.5\"/><path d=\"M6.3 6.4 C6.3 5.4 7.1 4.8 8 4.8 C8.9 4.8 9.7 5.4 9.7 6.3 C9.7 7.4 8 7.5 8 8.8\" fill=\"none\" stroke=\"#7C86F2\" stroke-width=\"1.5\" stroke-linecap=\"round\"/><circle cx=\"8\" cy=\"11\" r=\"0.95\" fill=\"#7C86F2\"/></svg>",
		shield: (small) => "<svg class=\"icon" + (small ? " small" : "") + "\" viewBox=\"0 0 16 16\"><path d=\"M8 1.6 L13.4 3.6 V7.6 C13.4 10.9 11.1 13.3 8 14.4 C4.9 13.3 2.6 10.9 2.6 7.6 V3.6 Z\" fill=\"none\" stroke=\"#F2B84B\" stroke-width=\"1.5\" stroke-linejoin=\"round\"/><path d=\"M8 5.4 V8.6\" stroke=\"#F2B84B\" stroke-width=\"1.5\" stroke-linecap=\"round\"/><circle cx=\"8\" cy=\"10.9\" r=\"0.9\" fill=\"#F2B84B\"/></svg>",
		chat: (small) => "<svg class=\"icon" + (small ? " small" : "") + "\" viewBox=\"0 0 16 16\"><path d=\"M3 3.5 H13 V10.5 H8.6 L5.6 13 V10.5 H3 Z\" fill=\"none\" stroke=\"#F2B84B\" stroke-width=\"1.5\" stroke-linejoin=\"round\"/></svg>",
		plan: (small) => "<svg class=\"icon" + (small ? " small" : "") + "\" viewBox=\"0 0 16 16\"><rect x=\"3\" y=\"2.75\" width=\"10\" height=\"11\" rx=\"2\" fill=\"none\" stroke=\"#F2B84B\" stroke-width=\"1.5\"/><path d=\"M5.75 6.5 H10.25 M5.75 9.5 H9\" stroke=\"#F2B84B\" stroke-width=\"1.5\" stroke-linecap=\"round\"/></svg>",
		warn: (small) => "<svg class=\"icon" + (small ? " small" : "") + "\" viewBox=\"0 0 16 16\"><path d=\"M8 2 L14.5 13.5 H1.5 Z\" fill=\"none\" stroke=\"#EB5757\" stroke-width=\"1.5\" stroke-linejoin=\"round\"/><path d=\"M8 6.4 V9.4\" stroke=\"#EB5757\" stroke-width=\"1.5\" stroke-linecap=\"round\"/><circle cx=\"8\" cy=\"11.5\" r=\"0.9\" fill=\"#EB5757\"/></svg>",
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
			return hours + " h " + String(minutes).padStart(2, "0");
		}
		return minutes + ":" + String(rest).padStart(2, "0");
	}

	function ago(milliseconds) {
		const seconds = Math.max(0, Math.floor(milliseconds / 1000));
		if (seconds < 60) {
			return seconds + " s";
		}
		if (seconds < 3600) {
			return Math.floor(seconds / 60) + " min";
		}
		if (seconds < 86400) {
			return Math.floor(seconds / 3600) + " h";
		}
		return Math.floor(seconds / 86400) + " j";
	}

	function clockTime(timestamp) {
		const date = new Date(timestamp);
		return String(date.getHours()).padStart(2, "0") + ":" + String(date.getMinutes()).padStart(2, "0");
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
			return "il y a " + ago(elapsed);
		}
		return ago(elapsed);
	}

	const PROBLEMS = {
		rateLimit: "Limite d'usage atteinte",
		offline: "Hors ligne",
		server: "Erreur du serveur d'Anthropic",
		authentication: "Connexion requise",
		billing: "Problème de facturation",
		authStorage: "Identifiants inaccessibles",
		toolFailures: "Échecs répétés",
		crashed: "Session interrompue",
		quotaHigh: "Quota presque atteint",
		unknown: "Erreur de Claude"
	};

	function plural(count, singular, pluralForm) {
		return count + " " + (count > 1 ? pluralForm : singular);
	}

	function sessionById(id) {
		return snapshot ? snapshot.sessions.find((session) => session.id === id) : null;
	}

	function toolLine(session) {
		if (!session.tool) {
			return "";
		}
		return session.detail ? session.tool + " · " + session.detail : session.tool;
	}

	function statusMeta(session) {
		switch (session.urgency) {
			case "blocking": {
				const kind = session.blocking ? session.blocking.kind : "permission";
				const label = kind === "question" ? "Question bloquante" : kind === "plan" ? "Plan à valider" : kind === "permission" ? "Permission requise" : "Attend une saisie";
				return "<span class=\"meta keep\" style=\"color: var(--amber);\">" + label + "</span>";
			}
			case "problem": return "<span class=\"meta keep\" style=\"color: var(--red);\">" + escape(PROBLEMS[session.problem.kind] || PROBLEMS.unknown) + "</span>";
			case "question": return "<span class=\"meta keep\" style=\"color: var(--accent);\">Attend ta réponse</span>";
			case "working": return "<span class=\"meta\">" + escape(toolLine(session) || "Réfléchit") + "</span>";
			case "done": return "<span class=\"meta keep\">Terminé</span>";
			default: return "<span class=\"meta dim keep\">En pause</span>";
		}
	}

	function renderCompact(current) {
		const session = current.session;
		let middle = "";
		if (session.urgency === "question") {
			middle = "<span class=\"meta keep\" style=\"color: var(--accent);\">Attend ta réponse</span>";
		} else {
			const parts = [];
			if (session.tool) {
				parts.push("<span class=\"meta\" style=\"max-width: 110px;\">" + escape(session.tool) + "</span>");
			}
			if (session.activeAgents > 0) {
				if (parts.length) {
					parts.push("<span class=\"sep\"></span>");
				}
				parts.push("<span class=\"meta keep\">" + plural(session.activeAgents, "agent", "agents") + "</span>");
			}
			parts.push(since(session.since, "duration", "meta dim keep"));
			middle = parts.join("");
		}
		return "<div class=\"row pill\">" + sessionIcon(session) + "<span class=\"title grow\">" + escape(session.title) + "</span>" + middle + "</div>";
	}

	function renderMulti(current) {
		const working = current.active.filter((session) => session.urgency === "working" || session.urgency === "blocking").length;
		const questions = current.active.filter((session) => session.urgency === "question").length;
		let meta = "<span class=\"meta keep\">" + working + " en cours</span>";
		if (questions > 0) {
			meta += "<span class=\"sep\"></span><span class=\"meta keep\" style=\"color: var(--accent);\">" + plural(questions, "question", "questions") + "</span>";
		}
		return "<div class=\"row pill\">" + sessionIcon(current.session) + "<span class=\"title grow\">" + escape(current.session.title) + "</span>" + meta + "</div>";
	}

	function renderDone(current) {
		const session = current.session;
		return "<div class=\"row pill\">" + ICONS.check() + "<span class=\"title\" style=\"color: var(--green); flex: none;\">Terminé</span><span class=\"meta grow\">" + escape(session.title) + "</span></div>";
	}

	function limitBar(label, limit, resets) {
		const percent = Math.max(0, Math.min(100, Math.round(limit.percent)));
		const level = percent >= 100 ? "full" : percent >= 90 ? "warn" : "";
		let html = "<span class=\"row usage\"><span class=\"meta keep\">" + label + "</span><span class=\"bar\"><i class=\"" + level + "\" style=\"width: " + percent + "%;\"></i></span><span class=\"meta keep\" style=\"color: var(--text);\">" + percent + " %</span>";
		if (resets && limit.resetsAt) {
			html += "<span class=\"meta dim keep\">jusqu'à " + clockTime(limit.resetsAt) + "</span>";
		}
		return html + "</span>";
	}

	function renderAgents(session) {
		const visible = session.agents.filter((agent) => !agent.endedAt || nowMs() - agent.endedAt < 120000);
		return visible.map((agent, index) => {
			const finished = Boolean(agent.endedAt);
			const icon = agent.blocked ? ICONS.shield(true) : finished ? ICONS.check(true) : ICONS.spinner(true);
			const time = finished ? "<span class=\"time\">" + duration(agent.endedAt - agent.startedAt) + "</span>" : "<span class=\"time\" data-since=\"" + agent.startedAt + "\" data-format=\"duration\">" + duration(nowMs() - agent.startedAt) + "</span>";
			const description = agent.tool && !finished ? agent.tool : agent.description || "";
			return "<div class=\"row agent" + (finished ? " faded" : "") + "\" style=\"padding-left: " + (26 + agent.depth * 16) + "px;\"><span class=\"branch" + (index < visible.length - 1 ? " mid" : "") + "\"></span>" + icon + "<span class=\"type\">" + escape(agent.kind) + "</span><span class=\"desc grow\">" + escape(description) + "</span>" + time + "</div>";
		}).join("");
	}

	function renderExpanded() {
		const accounts = snapshot.accounts;
		const primary = accounts.find((account) => account.fiveHour || account.sevenDay) || accounts[0];
		let head = "<div class=\"row head\"><span class=\"title\" style=\"flex: none;\">Claude</span>";
		if (accounts.length > 1) {
			head += "<span class=\"meta\">" + plural(accounts.length, "compte", "comptes") + "</span>";
		} else if (primary) {
			head += "<span class=\"meta\">" + escape(primary.label + (primary.plan ? " · " + primary.plan : "")) + "</span>";
		}
		head += "<span class=\"grow\"></span>";
		if (primary && primary.fiveHour) {
			head += limitBar("5 h", primary.fiveHour, true);
		}
		if (primary && primary.fiveHour && primary.sevenDay) {
			head += "<span class=\"sep\"></span>";
		}
		if (primary && primary.sevenDay) {
			head += limitBar("7 j", primary.sevenDay, false);
		}
		head += "</div><div class=\"divider\"></div>";
		const sessions = snapshot.sessions;
		const shown = sessions.slice(0, 5);
		let rows = shown.map((session) => {
			const faded = session.urgency === "done" || session.urgency === "idle" || session.ended;
			const timeFormat = session.urgency === "working" ? "duration" : "ago";
			const time = "<span class=\"time\" data-since=\"" + session.since + "\" data-format=\"" + timeFormat + "\">" + escape(formatSince(session.since, timeFormat)) + "</span>";
			const where = [session.project, session.branch, session.origin, session.account].filter(Boolean).join(" · ");
			const second = session.question ? "« " + session.question + " »" : session.urgency === "problem" && session.problem.message ? session.problem.message : where;
			return "<div class=\"session" + (faded ? " faded" : "") + "\" data-row data-session=\"" + escape(session.id) + "\"><div class=\"row line1\">" + sessionIcon(session) + "<span class=\"title grow\">" + escape(session.title) + "</span>" + statusMeta(session) + time + "</div><div class=\"row line2\"><span class=\"meta dim\">" + escape(second) + "</span></div>" + renderAgents(session) + "</div>";
		}).join("");
		if (sessions.length > shown.length) {
			rows += "<div class=\"row more\" data-row><span class=\"meta dim\">" + plural(sessions.length - shown.length, "autre session", "autres sessions") + "</span></div>";
		}
		if (sessions.length === 0) {
			rows = "<div class=\"session\" data-row><span class=\"meta dim\">Aucune session</span></div>";
		}
		const summary = [plural(accounts.length || 1, "compte", "comptes"), plural(snapshot.liveSessions, "session", "sessions"), plural(snapshot.activeAgents, "sous-agent actif", "sous-agents actifs")].join(" · ");
		const foot = "<div class=\"row foot\"><span class=\"meta dim\">" + summary + "</span><span class=\"grow\"></span><span class=\"meta dim keep\"><span class=\"kbd\">Ctrl</span> <span class=\"kbd\">Alt</span> <span class=\"kbd\">Espace</span> " + (ui.pinned ? "détacher" : "épingler") + "</span></div>";
		return "<div class=\"panel\">" + head + rows + foot + "</div>";
	}

	function permissionSentence(blocking) {
		switch (blocking.toolName) {
			case "Bash":
			case "PowerShell": return "Claude veut lancer une commande.";
			case "Edit":
			case "MultiEdit":
			case "Write":
			case "NotebookEdit": return "Claude veut modifier un fichier.";
			case "Read": return "Claude veut lire un fichier.";
			case "WebFetch": return "Claude veut ouvrir une page web.";
			case "WebSearch": return "Claude veut faire une recherche web.";
			case undefined:
			case null: return blocking.message || "Claude demande une permission.";
			default: return "Claude veut utiliser " + blocking.toolName + ".";
		}
	}

	function alertHead(icon, label, session, blocking) {
		const origin = blocking.agentId ? " · sous-agent" : "";
		return "<div class=\"row head\">" + icon + "<span class=\"label\" style=\"color: var(--amber);\">" + label + "</span><span class=\"meta dim\">· " + escape(session.title + origin) + "</span><span class=\"grow\"></span>" + since(blocking.at, "relative") + "</div>";
	}

	function terminalButton() {
		return "<button class=\"btn ghost\" data-action=\"terminal\">Ouvrir le terminal</button>";
	}

	function renderPermission(current) {
		const session = current.session;
		const blocking = session.blocking;
		let html = "<div class=\"alert\">" + alertHead(ICONS.shield(true), "Permission requise", session, blocking);
		html += "<div class=\"question\">" + escape(permissionSentence(blocking)) + "</div>";
		if (blocking.toolName) {
			const input = blocking.toolInput || {};
			const full = input.command || input.file_path || input.url || input.query || input.pattern || blocking.detail || "";
			html += "<div class=\"code\"><span class=\"dim\">" + escape(blocking.toolName) + "</span>  " + escape(full) + "</div>";
		}
		html += "<div class=\"row actions\">" + terminalButton() + "<span class=\"grow\"></span>";
		if (blocking.answerable) {
			html += "<button class=\"btn\" data-action=\"deny\">Refuser</button>";
			if (blocking.suggestions && blocking.suggestions.length) {
				html += "<button class=\"btn\" data-action=\"always\">Toujours</button>";
			}
			html += "<button class=\"btn primary\" data-action=\"allow\">Autoriser</button>";
		} else {
			html += "<span class=\"note\">Réponds dans le terminal</span>";
		}
		return html + "</div></div>";
	}

	function renderAsk(current) {
		const session = current.session;
		const blocking = session.blocking;
		const questions = (blocking.toolInput && blocking.toolInput.questions) || [];
		const question = questions[0] || { question: "Claude te pose une question.", options: [] };
		if (!ui.selections[blocking.id]) {
			const recommended = (question.options || []).findIndex((option) => /\(recommended\)|\(recommandé\)/i.test(option.label || ""));
			ui.selections[blocking.id] = recommended >= 0 ? [recommended] : [];
		}
		const selected = ui.selections[blocking.id];
		const label = "Question bloquante" + (questions.length > 1 ? " · 1/" + questions.length : "");
		let html = "<div class=\"alert\">" + alertHead(ICONS.chat(true), label, session, blocking);
		html += "<div class=\"question\">" + escape(question.question) + "</div><div class=\"options\">";
		(question.options || []).slice(0, 6).forEach((option, index) => {
			const recommended = /\(recommended\)|\(recommandé\)/i.test(option.label || "");
			const text = (option.label || "").replace(/\s*\((recommended|recommandé)\)\s*/i, "");
			html += "<div class=\"row option" + (selected.includes(index) ? " selected" : "") + "\" data-option=\"" + index + "\"><span class=\"num\">" + (index + 1) + "</span><span class=\"text\">" + escape(text) + "</span>" + (recommended ? "<span class=\"hint\">Recommandé</span>" : "") + "</div>";
		});
		html += "</div><div class=\"row actions\">" + terminalButton() + "<span class=\"grow\"></span>";
		if (blocking.answerable && questions.length === 1) {
			html += "<button class=\"btn primary\" data-action=\"answer\"" + (selected.length ? "" : " disabled") + ">Répondre</button>";
		} else {
			html += "<span class=\"note\">Réponds dans le terminal</span>";
		}
		return html + "</div></div>";
	}

	function renderNotice(current) {
		const session = current.session;
		const blocking = session.blocking;
		const plan = blocking.kind === "plan";
		const label = plan ? "Plan à valider" : "Attend une saisie";
		const text = plan ? "Claude a préparé un plan et attend ta validation." : blocking.message || "Claude attend une saisie dans le terminal.";
		return "<div class=\"alert\">" + alertHead(plan ? ICONS.plan(true) : ICONS.shield(true), label, session, blocking) + "<div class=\"question\">" + escape(text) + "</div><div class=\"row actions\">" + terminalButton() + "<span class=\"grow\"></span><span class=\"note\">Réponds dans le terminal</span></div></div>";
	}

	function renderProblem(current) {
		const alert = current.alert;
		const parts = [];
		if (alert.sessions.length > 1) {
			parts.push(plural(alert.sessions.length, "session en pause", "sessions en pause"));
		} else if (alert.sessions.length === 1) {
			const session = sessionById(alert.sessions[0]);
			if (session) {
				parts.push(session.title);
			}
		}
		if (alert.resetsAt) {
			parts.push("reprise à " + clockTime(alert.resetsAt));
		} else if (alert.message && alert.kind !== "rateLimit") {
			parts.push(alert.message);
		}
		return "<div class=\"alert\"><div class=\"row\" style=\"gap: 12px;\">" + ICONS.warn() + "<div class=\"grow\"><div class=\"title\" style=\"color: var(--red);\">" + escape(PROBLEMS[alert.kind] || PROBLEMS.unknown) + "</div><div class=\"meta\" style=\"margin-top: 3px;\">" + escape(parts.join(" · ")) + "</div></div><button class=\"btn\" data-action=\"details\">Détails</button></div></div>";
	}

	function renderGame() {
		return "<div class=\"row\" style=\"width: 38px; height: 38px; justify-content: center;\">" + ICONS.shield() + "</div>";
	}

	const RENDERERS = { compact: renderCompact, multi: renderMulti, done: renderDone, expanded: renderExpanded, permission: renderPermission, ask: renderAsk, notice: renderNotice, problem: renderProblem, game: renderGame };

	function createLayer(current) {
		const element = document.createElement("div");
		element.className = "layer";
		const size = SIZES[current.name];
		element.style.width = size.w + "px";
		const renderer = RENDERERS[current.name];
		element.innerHTML = renderer ? renderer(current) : "";
		island.appendChild(element);
		return { element, name: current.name, opacity: new Spring(0, 0.3, 1), since: nowMs() / 1000, w: SIZES[current.name].w, h: SIZES[current.name].h || 1 };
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

	function sizeFor(current, layer) {
		const size = SIZES[current.name];
		return { w: size.w, h: layer ? measure(layer) : size.h, r: size.r, bounce: Boolean(size.bounce) };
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

	function apply(next) {
		if (!["permission", "ask", "notice"].includes(next.name)) {
			setKeyboard(false);
		}
		const key = modeKey(next);
		const sameName = next.name === mode.name;
		mode = next;
		const visible = next.name !== "hidden";
		presence.target = visible ? 1 : 0;
		bubbleShow.target = next.name === "multi" ? 1 : 0;
		if (next.name === "multi") {
			bubble.innerHTML = sessionIcon(next.next);
		}
		const active = layers.find((layer) => layer.opacity.target === 1);
		if (sameName && active && key === currentKey) {
			active.element.innerHTML = RENDERERS[next.name] ? RENDERERS[next.name](next) : "";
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
		reportedBox = box;
		tauri.core.invoke("shape", { width: w, height: h, radius: r, top: 10 }).catch(() => {});
	}

	function render() {
		const w = width.value;
		const h = height.value;
		const shown = Math.max(0, Math.min(1, presence.value));
		island.style.display = shown < 0.002 && presence.target === 0 ? "none" : "block";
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

	function scheduleTicker() {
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

	function update(payload) {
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
		apply(deriveMode(snapshot, ui));
	}

	function refresh() {
		apply(deriveMode(snapshot, ui));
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
	});

	let keyboard = false;

	function setKeyboard(enabled) {
		if (keyboard === enabled) {
			return;
		}
		keyboard = enabled;
		invoke("keyboard", { enabled });
	}

	document.addEventListener("keydown", (event) => {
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
		if (["permission", "ask", "notice"].includes(mode.name)) {
			setKeyboard(true);
		}
		const option = event.target.closest("[data-option]");
		if (option && mode.session && mode.session.blocking) {
			const id = mode.session.blocking.id;
			const index = Number(option.dataset.option);
			const question = mode.session.blocking.toolInput.questions[0];
			const current = ui.selections[id] || [];
			ui.selections[id] = question.multiSelect ? (current.includes(index) ? current.filter((value) => value !== index) : current.concat(index)) : [index];
			apply(mode);
			return;
		}
		const action = event.target.closest("[data-action]");
		if (action) {
			handleAction(action.dataset.action);
			return;
		}
		const row = event.target.closest("[data-session]");
		if (row) {
			invoke("focus_session", { sessionId: row.dataset.session });
		}
	});

	function handleAction(action) {
		const session = mode.session;
		if (action === "details") {
			if (mode.alert) {
				ui.dismissedAlerts.push(alertKey(mode.alert));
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
			invoke("focus_session", { sessionId: session.id });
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
		if (action === "answer") {
			const question = blocking.toolInput.questions[0];
			const labels = (ui.selections[blocking.id] || []).map((index) => question.options[index].label);
			invoke("answer", { blockingId: blocking.id, decision: "answer", answers: { [question.question]: labels.join(", ") } });
		} else {
			invoke("answer", { blockingId: blocking.id, decision: action, answers: null });
		}
		ui.dismissed.push(blocking.id);
		refresh();
	}

	window.HaloIsland = {
		update,
		togglePin() {
			ui.pinned = !ui.pinned;
			refresh();
		},
		advance(dt) {
			virtualNow += dt * 1000;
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
		setHover(value) {
			ui.hover = value;
			refresh();
		},
		state() {
			return { mode: mode.name, width: width.value, height: height.value, radius: Math.max(0, Math.min(radius.value, height.value / 2, width.value / 2)), presence: Math.max(0, Math.min(1, presence.value)), bubble: Math.max(0, Math.min(1, bubbleShow.value)) };
		}
	};

	document.fonts.ready.then(() => {
		width.snap();
		height.snap();
		radius.snap();
		render();
		if (tauri && params.has("live-demo")) {
			tauri.event.listen("halo://demo", (event) => window.HaloDemo.show(window.HaloIsland, event.payload));
			tauri.event.listen("halo://fullscreen", (event) => window.HaloDemo.setFullscreen(window.HaloIsland, event.payload));
			tauri.event.listen("halo://pin", () => window.HaloIsland.togglePin());
		} else if (tauri) {
			tauri.event.listen("halo://snapshot", (event) => update(event.payload));
			tauri.event.listen("halo://pin", () => window.HaloIsland.togglePin());
			invoke("ready");
		} else if (window.HaloDemo) {
			window.HaloDemo.start(window.HaloIsland, params);
		}
		window.__ready = true;
	});
})();