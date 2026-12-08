(function () {
	if (window.__TAURI__ && !new URLSearchParams(location.search).has("live-demo")) {
		return;
	}
	const BASE = Date.UTC(2026, 11, 7, 16, 36, 0);

	function session(id, title, urgency, extra) {
		return Object.assign({
			id,
			title,
			project: "api-server",
			branch: "main",
			origin: "terminal",
			account: null,
			urgency,
			since: BASE - 252000,
			tool: null,
			detail: null,
			question: null,
			blocking: null,
			problem: null,
			agents: [],
			activeAgents: 0,
			pid: 1,
			ended: false
		}, extra || {});
	}

	const WORKING = session("a", "Database migration", "working", {
		tool: "Edit",
		detail: "schema.sql",
		activeAgents: 1,
		agents: [
			{ id: "e1", kind: "Explore", description: "Schema usages across services", depth: 0, startedAt: BASE - 62000, endedAt: null, tool: null, blocked: false },
			{ id: "g1", kind: "general-purpose", description: "Build and tests", depth: 0, startedAt: BASE - 110000, endedAt: BASE - 62000, tool: null, blocked: false }
		]
	});
	const ASKING = session("b", "Dashboard design", "question", { project: "claude-halo", question: "Should the sidebar stay collapsed by default?", since: BASE - 120000 });
	const REFACTO = session("c", "Auth middleware refactor", "working", { project: "web-app", branch: "feat/auth", origin: "desktop", tool: "Bash", detail: "npm test", since: BASE - 1104000 });
	const DONE = session("d", "Release notes 2.0", "done", { project: "docs-site", account: "personal", since: BASE - 3000 });
	const IDLE = session("e", "Release notes 2.0", "idle", { project: "docs-site", since: BASE - 180000 });
	const LONG = session("f", "Complete migration of the permission system to the new unified registry with full backward compatibility", "working", { project: "Extremely-Long-Monorepo-Package-Name-For-Testing", branch: "feature/very-long-branch-name-for-testing", tool: "Bash", detail: "npm run test -- --filter=@acme/permissions --reporter=verbose --coverage --runInBand", since: BASE - 4000000 });

	function agent(id, description, depth, extra) {
		return Object.assign({ id, kind: "general-purpose", description, depth, startedAt: BASE - 90000, endedAt: null, tool: null, waiting: false, blocked: false }, extra || {});
	}

	const TREE_ONE = session("t1", "Search indexer", "working", { activeAgents: 1, agents: [agent("o1", "Index the archive", 0, { tool: "Bash · Run the indexer" })] });
	const TREE_TWO = session("t2", "Billing export", "working", { activeAgents: 2, agents: [agent("w1", "Export invoices", 0), agent("w2", "Check totals", 0, { endedAt: BASE - 20000 })] });
	const TREE_DEEP = session("t3", "Release pipeline", "working", {
		activeAgents: 7,
		agents: [
			agent("r1", "Build the release", 0, { waiting: true, tool: "Agent · Package" }),
			agent("r2", "Package the installer", 1),
			agent("r3", "Sign binaries", 2),
			agent("r4", "Upload symbols", 1),
			agent("r5", "Changelog", 0),
			agent("r6", "Smoke tests", 0),
			agent("r7", "Docs", 0),
			agent("r8", "Publish", 0, { waiting: true }),
			agent("r9", "Mirror upload", 1),
			agent("r10", "Checksum", 2)
		]
	});

	const ACCOUNTS = [{ configDir: "C:\\Users\\dev\\.claude", label: "alex", plan: "Max", fiveHour: { percent: 42, resetsAt: BASE + 7440000 }, sevenDay: { percent: 18, resetsAt: null }, sessions: 4 }];

	function snapshot(sessions, extra) {
		return Object.assign({
			now: BASE,
			sessions,
			accounts: ACCOUNTS,
			alerts: [],
			liveSessions: sessions.filter((item) => !item.ended).length,
			activeAgents: sessions.reduce((sum, item) => sum + item.activeAgents, 0),
			blocking: sessions.filter((item) => item.urgency === "blocking").length
		}, extra || {});
	}

	const PERMISSION = session("a", "Database migration", "blocking", {
		blocking: { id: 11, kind: "permission", agentId: null, toolUseId: "t1", toolName: "Bash", detail: "npm publish --tag latest", message: null, toolInput: { command: "npm publish --tag latest" }, suggestions: [{ type: "addRules" }], at: BASE - 8000, answerable: true, always: "Bash(npm publish *)" }
	});
	const ASK = session("b", "Dashboard design", "blocking", {
		blocking: {
			id: 12,
			kind: "question",
			agentId: null,
			toolUseId: "q1",
			toolName: "AskUserQuestion",
			detail: null,
			message: null,
			toolInput: { questions: [{ question: "Where should the island sit?", header: "Position", multiSelect: false, options: [{ label: "Top center (Recommended)", description: "" }, { label: "Top right", description: "" }, { label: "Above the taskbar", description: "" }] }] },
			suggestions: null,
			at: BASE - 3000,
			answerable: true
		}
	});
	const LONG_PERMISSION = session("f", LONG.title, "blocking", {
		blocking: { id: 13, kind: "permission", agentId: "g1", toolUseId: "t2", toolName: "Bash", detail: LONG.detail, message: null, toolInput: { command: LONG.detail + " && npm publish --tag latest --access public" }, suggestions: [], at: BASE - 65000, answerable: false }
	});
	const RATE = { kind: "rateLimit", message: "API Error: Rate limit reached", sessions: ["a", "c", "f"], at: BASE - 5000, resetsAt: BASE + 7440000 };

	const NOTICE = { kind: "quotaHigh", message: null, sessions: [], at: BASE + 7440000, resetsAt: BASE + 7440000, percent: 82.4, window: "fiveHour", threshold: 80, resets: null };
	const WARNING = Object.assign({}, NOTICE, { percent: 96.2, threshold: 95, window: "sevenDay", at: BASE + 302400000, resetsAt: BASE + 302400000 });
	const REACHED = { kind: "rateLimit", message: null, sessions: ["a", "c"], at: BASE - 2000, resetsAt: null, percent: null, window: "sevenDay", threshold: null, resets: { hour: 6, minute: 0, month: 12, day: 9, zone: "Europe/Paris" } };
	const LIMITED = [{ configDir: "C:/Users/dev/.claude", label: "alex", plan: "Max", fiveHour: { percent: 82.4, resetsAt: BASE + 7440000 }, sevenDay: { percent: 96.2, resetsAt: BASE + 302400000 }, limitsAt: BASE - 60000, sessions: 2 }];

	const BUILD = { plugin: "dev.example.builds", pluginName: "Builds", priority: 50, id: "build-42", template: "progress", urgency: "working", icon: "spinner", tone: "neutral", title: { key: "build.title", params: { number: 42 } }, meta: "web-app · main", value: 0.64, rows: [], actions: [{ id: "open", label: { key: "build.open" }, style: "primary" }] };
	const REVIEWS = { plugin: "dev.example.builds", pluginName: "Builds", priority: 50, id: "reviews", template: "list", urgency: "idle", icon: "chat", tone: "accent", title: { key: "build.reviews" }, rows: [{ icon: "dot", tone: "warning", title: "Add retry to the deploy step", meta: "2 h" }, { icon: "dot", tone: "success", title: "Cache npm in CI", meta: "1 d" }], actions: [] };
	const COVERAGE = { plugin: "dev.example.builds", pluginName: "Builds", priority: 50, id: "coverage", template: "metric", urgency: "idle", title: { key: "build.coverage" }, value: 0.87, rows: [], actions: [] };
	const DEPLOY = { plugin: "dev.example.builds", pluginName: "Builds", priority: 50, id: "deploy", template: "alert", urgency: "problem", icon: "warn", tone: "danger", title: { key: "build.failed" }, message: "Step \"migrate\" exited with code 1 on production-eu.", rows: [], actions: [{ id: "logs", label: { key: "build.logs" }, style: "primary" }, { id: "retry", label: { key: "build.retry" }, style: "secondary" }] };
	const WAVED = { plugin: "dev.example.builds", pluginName: "Builds", at: BASE - 500, notice: { title: { key: "build.passed" }, icon: "check", tone: "success" } };

	const STATES = {
		hidden: { payload: { snapshot: snapshot([]), surface: "hidden" }, caption: "demo.hidden" },
		idle: { payload: { snapshot: snapshot([IDLE]), surface: "island" }, caption: "demo.idle" },
		compact: { payload: { snapshot: snapshot([WORKING, IDLE]), surface: "island" }, caption: "demo.compact" },
		multi: { payload: { snapshot: snapshot([WORKING, ASKING, REFACTO]), surface: "island" }, caption: "demo.multi" },
		expanded: { payload: { snapshot: snapshot([ASKING, WORKING, REFACTO, DONE]), surface: "island" }, hover: true, caption: "demo.expanded" },
		permission: { payload: { snapshot: snapshot([PERMISSION, ASKING]), surface: "island" }, caption: "demo.permission" },
		ask: { payload: { snapshot: snapshot([ASK, WORKING]), surface: "island" }, caption: "demo.ask" },
		problem: { payload: { snapshot: snapshot([WORKING, REFACTO], { alerts: [RATE] }), surface: "island" }, caption: "demo.problem" },
		done: { payload: { snapshot: snapshot([DONE]), surface: "island" }, caption: "demo.done" },
		game: { payload: { snapshot: snapshot([Object.assign({}, PERMISSION, { blocking: Object.assign({}, PERMISSION.blocking, { answerable: false, handback: "game" }) })]), surface: "gameAlert" }, caption: "demo.game" },
		"game-prompt": { payload: { snapshot: snapshot([PERMISSION]), surface: "gameAlert" }, caption: "demo.game" },
		"game-ask": { payload: { snapshot: snapshot([ASK]), surface: "gameAlert" }, caption: "demo.game" },
		"handback": { payload: { snapshot: snapshot([Object.assign({}, PERMISSION, { blocking: Object.assign({}, PERMISSION.blocking, { answerable: false, handback: "noWaitHook" }) })]), surface: "island" }, caption: "demo.game" },
		"limit-notice": { payload: { snapshot: snapshot([WORKING], { alerts: [NOTICE], accounts: LIMITED }), surface: "island" }, caption: "demo.limitNotice" },
		"limit-warning": { payload: { snapshot: snapshot([WORKING], { alerts: [WARNING], accounts: LIMITED }), surface: "island" }, caption: "demo.limitWarning" },
		"limit-reached": { payload: { snapshot: snapshot([WORKING, REFACTO], { alerts: [REACHED], accounts: LIMITED, limitReached: true }), surface: "island" }, caption: "demo.limitReached" },
		"limit-game": { payload: { snapshot: snapshot([WORKING], { alerts: [REACHED], limitReached: true }), surface: "gameAlert" }, caption: "demo.limitGame" },
		"limit-expanded": { payload: { snapshot: snapshot([WORKING, ASKING], { accounts: LIMITED }), surface: "island" }, hover: true, caption: "demo.limitExpanded" },
		"plugin-compact": { payload: { snapshot: snapshot([IDLE], { plugins: [BUILD] }), surface: "island" }, caption: "demo.pluginCompact" },
		"plugin-alert": { payload: { snapshot: snapshot([WORKING], { plugins: [DEPLOY, BUILD] }), surface: "island" }, caption: "demo.pluginAlert" },
		"plugin-expanded": { payload: { snapshot: snapshot([WORKING, ASKING], { plugins: [BUILD, REVIEWS, COVERAGE] }), surface: "island" }, hover: true, caption: "demo.pluginExpanded" },
		"plugin-notice": { payload: { snapshot: snapshot([IDLE], { notices: [WAVED] }), surface: "island" }, caption: "demo.pluginNotice" },
		"ask-follow": { payload: { snapshot: snapshot([Object.assign({}, ASK, { blocking: Object.assign({}, ASK.blocking, { answerable: false }) }), WORKING]), surface: "island" }, caption: "demo.askFollow" },
		"permission-follow": { payload: { snapshot: snapshot([Object.assign({}, PERMISSION, { blocking: Object.assign({}, PERMISSION.blocking, { answerable: false }) }), ASKING]), surface: "island" }, caption: "demo.permissionFollow" },
		settings: { payload: { snapshot: snapshot([WORKING]), surface: "island" }, settings: true, caption: "demo.settings" },
		"settings-remote": { payload: { snapshot: snapshot([WORKING]), surface: "island" }, settings: true, remoteAuto: true, caption: "demo.settings" },
		"settings-remote-broken": { payload: { snapshot: snapshot([WORKING]), surface: "island" }, settings: true, remoteAuto: true, remoteHealth: "prompt", caption: "demo.settings" },
		remote: { payload: { snapshot: snapshot([Object.assign({}, WORKING, { remote: true }), Object.assign({}, ASKING, { urgency: "idle" }), REFACTO, DONE]), surface: "island" }, hover: true, remote: [{ sessionId: "b", enabled: true, state: "waiting", reason: null }, { sessionId: "c", enabled: true, state: "fallback", reason: "unrecognised" }, { sessionId: "d", enabled: true, state: "done", reason: null }], caption: "demo.remote" },
		"voice-listening": { payload: { snapshot: snapshot([WORKING]), surface: "island" }, voice: { state: "listening", levels: [0.05, 0.1, 0.2, 0.42, 0.6, 0.35, 0.22, 0.5, 0.8, 0.66, 0.4, 0.3, 0.55, 0.7, 0.45, 0.25, 0.15, 0.3, 0.6, 0.9, 0.75, 0.5, 0.3, 0.2, 0.35, 0.5, 0.3, 0.12], text: "Ajoute un test pour le cas où la liste" }, caption: "demo.voice" },
		"voice-start": { payload: { snapshot: snapshot([WORKING]), surface: "island" }, voice: { state: "listening", levels: [], text: "" }, caption: "demo.voice" },
		"voice-transcribing": { payload: { snapshot: snapshot([WORKING]), surface: "island" }, voice: { state: "transcribing", levels: [0.05, 0.1, 0.2, 0.42, 0.6, 0.35, 0.22, 0.5, 0.8, 0.66, 0.4, 0.3, 0.55, 0.7, 0.45, 0.25, 0.15, 0.3, 0.6, 0.9, 0.75, 0.5, 0.3, 0.2, 0.35, 0.5, 0.3, 0.12], text: "Ajoute un test pour le cas où la liste est vide" }, caption: "demo.voice" },
		"voice-done": { payload: { snapshot: snapshot([WORKING]), surface: "island" }, voice: { state: "done", levels: [], text: "Ajoute un test pour le cas où la liste est vide, puis lance la suite complète avec npm test et corrige ce qui casse" }, caption: "demo.voice" },
		"voice-inserted": { payload: { snapshot: snapshot([WORKING]), surface: "island" }, voice: { state: "done", target: "terminal", levels: [], text: "Ajoute un test pour le cas où la liste est vide.", reason: "inserted" }, caption: "demo.voice" },
		"voice-correcting": { payload: { snapshot: snapshot([WORKING]), surface: "island" }, voice: { state: "transcribing", target: "terminal", levels: [], text: "installe express avec p n p m dans le dossier web", reason: "correcting" }, caption: "demo.voice" },
		"voice-copied": { payload: { snapshot: snapshot([WORKING]), surface: "island" }, voice: { state: "done", target: "terminal", levels: [], text: "Relance la migration de la base de données en production avec le script de sauvegarde", reason: "copied" }, caption: "demo.voice" },
		"voice-confirm": { payload: { snapshot: snapshot([WORKING]), surface: "island" }, voice: { state: "confirm", target: "terminal", levels: [], raw: "installe express avec p n p m dans le dossier web", text: "Installe express avec pnpm dans le dossier web.", reason: null }, caption: "demo.voice" },
		reading: { payload: { snapshot: snapshot([WORKING]), surface: "island" }, read: { state: "reading", text: "Le test échoue parce que la migration 42 a été supprimée par le dernier commit.", seconds: 40, reason: null }, caption: "demo.read" },
		"read-offer": { payload: { snapshot: snapshot([WORKING]), surface: "island" }, read: { state: "offer", text: "", seconds: 260, reason: null }, caption: "demo.read" },
		"read-missing": { payload: { snapshot: snapshot([WORKING]), surface: "island" }, read: { state: "unavailable", text: "", seconds: 0, reason: "voice" }, caption: "demo.read" },
		"voice-missing": { payload: { snapshot: snapshot([]), surface: "hidden" }, voice: { state: "unavailable", levels: [], text: "", reason: "model" }, caption: "demo.voice" },
		"remote-flow": { payload: { snapshot: snapshot([WORKING, Object.assign({}, ASKING, { urgency: "idle" })]), surface: "island" }, hover: true, caption: "demo.remote" },
		"remote-confirm": { payload: { snapshot: snapshot([WORKING, Object.assign({}, ASKING, { urgency: "idle" })]), surface: "island" }, hover: true, remoteConfirm: "b", caption: "demo.remote" },
		news: { payload: { snapshot: snapshot([IDLE]), surface: "island" }, caption: "demo.idle" },
		"news-long": { payload: { snapshot: snapshot([IDLE]), surface: "island" }, caption: "demo.idle" },
		"claude-missing": { payload: { snapshot: snapshot([IDLE]), surface: "island" }, caption: "demo.mini" },
		"claude-signed-out": { payload: { snapshot: snapshot([IDLE]), surface: "island" }, caption: "demo.mini" },
		"claude-outdated": { payload: { snapshot: snapshot([IDLE]), surface: "island" }, caption: "demo.mini" },
		mini: { payload: { snapshot: snapshot([WORKING]), surface: "island" }, age: 6000, caption: "demo.mini" },
		"mini-none": { payload: { snapshot: snapshot([Object.assign({}, WORKING, { activeAgents: 0, agents: [] })]), surface: "island" }, age: 6000, caption: "demo.mini" },
		"mini-few": { payload: { snapshot: snapshot([Object.assign({}, WORKING, { activeAgents: 3 })]), surface: "island" }, age: 6000, caption: "demo.mini" },
		"mini-many": { payload: { snapshot: snapshot([Object.assign({}, WORKING, { activeAgents: 12 })]), surface: "island" }, age: 6000, caption: "demo.mini" },
		long: { payload: { snapshot: snapshot([LONG, IDLE]), surface: "island" }, caption: "demo.long" },
		"long-ask": { payload: { snapshot: snapshot([Object.assign({}, ASK, { blocking: Object.assign({}, ASK.blocking, { answerable: false, handback: "timeout", toolInput: Object.assign({}, ASK.blocking.toolInput, { questions: [Object.assign({}, ASK.blocking.toolInput.questions[0], { question: "We ship version 1.41.0 (automatic tidy-up of the folders, the new arrange command, the import fixes and the three translation updates) to every server tonight, after the nightly backup and before the morning restart, or do we wait for the full regression run that finishes tomorrow around noon and ship it with the next batch?" })] }) }) })]), surface: "island" }, caption: "demo.longPermission" },
		"long-permission": { payload: { snapshot: snapshot([LONG_PERMISSION]), surface: "island" }, caption: "demo.longPermission" },
		tree: { payload: { snapshot: snapshot([TREE_ONE, TREE_TWO, TREE_DEEP]), surface: "island" }, hover: true, caption: "demo.longExpanded" },
		"long-expanded": { payload: { snapshot: snapshot([LONG, WORKING, ASKING, REFACTO, DONE, IDLE, session("g", "Seventh session", "idle")]), surface: "island" }, hover: true, caption: "demo.longExpanded" }
	};

	const TIMELINE = [
		[0, "hidden"],
		[0.8, "idle"],
		[2.4, "compact"],
		[5.2, "multi"],
		[8.0, "expanded"],
		[12.0, "multi"],
		[13.4, "permission"],
		[17.2, "multi"],
		[18.4, "ask"],
		[22.0, "multi"],
		[23.4, "problem"],
		[26.6, "compact"],
		[28.0, "done"],
		[30.6, "compact"],
		[37.0, "multi"],
		[39.4, "idle"],
		[41.0, "hidden"]
	];

	let fullscreen = false;
	let current = null;

	function show(island, name) {
		const state = STATES[name];
		if (!state) {
			return;
		}
		current = name;
		island.setHover(Boolean(state.hover));
		island.openSettings(Boolean(state.settings));
		const blocking = state.payload.snapshot.blocking > 0;
		const surface = fullscreen && state.payload.surface !== "hidden" ? (blocking ? "gameAlert" : "hidden") : state.payload.surface;
		window.HaloDemo.settings.remoteAuto = Boolean(state.remoteAuto);
		island.setRemoteHealth(state.remoteHealth || "recognised");
		island.update(Object.assign({}, state.payload, { surface }));
		(state.remote || []).forEach((update) => island.remoteEvent(update));
		if (state.read) {
			island.readEvent(state.read);
		}
		if (state.voice) {
			island.voiceEvent(Object.assign({ reason: null }, state.voice));
		}
		if (state.remoteConfirm) {
			island.askRemote(state.remoteConfirm);
		}
		if (state.age && new URLSearchParams(location.search).has("state")) {
			island.setVirtualClock(BASE + state.age);
			island.refresh();
		}
		const caption = document.getElementById("caption");
		if (caption && !new URLSearchParams(location.search).has("nocaption")) {
			caption.textContent = island.t(state.caption);
		}
	}

	window.HaloDemo = {
		STATES,
		updateStatus: { state: "ready", version: "0.3.0", managed: true, restored: null, current: "0.2.0", checkedAt: 0, news: {
			news: { version: "0.2.0", en: ["Answer permissions from the launcher bar.", "Updates install the next time Halo starts.", "Dictation works in WSL sessions."], fr: ["Répondez aux permissions depuis la barre de lancement.", "Les mises à jour s'installent au prochain démarrage de Halo.", "La dictée fonctionne dans les sessions WSL."] },
			"news-long": { version: "12.40.0-beta.12", en: ["The launcher bar answers questions about the current repository, opens a full Claude Code session in the terminal of your choice, and keeps the conversation when you switch.", "Updates are downloaded in the background, verified with Halo's own signature and installed the next time Halo starts, with an automatic return to the previous version after two failed starts.", "Configuration-directory-per-account-detection-without-any-space-in-the-name.", "Dictation works in WSL sessions.", "A fifth item that stays hidden behind See all."], fr: ["La barre de lancement répond aux questions sur le dépôt en cours, ouvre une vraie session Claude Code dans le terminal de votre choix et garde la conversation quand vous basculez.", "Les mises à jour sont téléchargées en arrière-plan, vérifiées par la signature propre à Halo et installées au prochain démarrage, avec un retour automatique à la version précédente après deux démarrages ratés.", "Détection-du-dossier-de-configuration-par-compte-sans-aucune-espace-dans-le-nom.", "La dictée fonctionne dans les sessions WSL.", "Un cinquième élément caché derrière Tout voir."] }
		}[new URLSearchParams(location.search).get("state")] || null },
		voiceStatus: [{ id: "runtime", installed: true, size: 20494724, installing: false }, { id: "parakeet-v3", installed: true, size: 487211443, installing: false }, { id: "piper-fr", installed: true, size: 20914888, installing: false }, { id: "kokoro-en", installed: true, size: 103248205, installing: false }, { id: "whisper-turbo", installed: false, size: 1036613791, installing: false }],
		claude: { "claude-missing": { state: "missing", version: null }, "claude-signed-out": { state: "signedOut", version: "2.1.339 (Claude Code)" }, "claude-outdated": { state: "outdated", version: "2.0.9 (Claude Code)" } }[new URLSearchParams(location.search).get("state")] || { state: "ready", version: "2.1.339 (Claude Code)" },
		settings: { locale: { language: "fr", setting: null, languages: [{ code: "en", name: "English" }, { code: "fr", name: "Français" }] }, startup: true, answers: false, quietUntil: 0, gameFollowOnly: false, gameSound: false, answerModifiers: "Ctrl+Alt", compactMode: new URLSearchParams(location.search).get("compact") || "auto", holdSeconds: 90, pinShortcut: "Ctrl+Alt+Space", shortcutError: false, terminal: "wt", terminals: [{ id: "wt", name: "Windows Terminal", shell: "powerShell" }, { id: "pwsh", name: "PowerShell 7", shell: "powerShell" }], repository: "https://github.com/Zeldown/claude-halo", plugins: [{ id: "dev.example.builds", name: "Builds", version: "1.0.0", enabled: true, crashed: false }, { id: "dev.example.reviews", name: "Reviews", version: "0.3.1", enabled: false, crashed: false }], version: "0.1.0" },
		pluginLocales: {
			"dev.example.builds": {
				en: { build: { title: "Build #{number}", open: "Open", reviews: "Reviews waiting for you", coverage: "Coverage", failed: "Deploy failed", logs: "View logs", retry: "Retry", passed: "Build passed" } },
				fr: { build: { title: "Build n° {number}", open: "Ouvrir", reviews: "Revues qui t'attendent", coverage: "Couverture", failed: "Échec du déploiement", logs: "Voir les journaux", retry: "Relancer", passed: "Build réussi" } }
			}
		},
		show,
		setFullscreen(island, value) {
			fullscreen = value;
			if (current) {
				show(island, current);
			}
		},
		TIMELINE,
		end: 43.0,
		start(island, params) {
			document.body.classList.add("demo");
			if (params.has("light")) {
				document.body.classList.add("light");
			}
			if (params.has("state")) {
				island.setVirtualClock(BASE);
				show(island, params.get("state"));
				island.settle();
				return;
			}
			if (params.has("capture")) {
				island.setVirtualClock(BASE);
				let index = -1;
				let elapsed = 0;
				window.__advance = (dt) => {
					elapsed += dt;
					while (index + 1 < TIMELINE.length && elapsed >= TIMELINE[index + 1][0]) {
						index++;
						show(island, TIMELINE[index][1]);
					}
					island.advance(dt);
				};
				window.__end = this.end;
				return;
			}
			let index = -1;
			const started = performance.now();
			const tick = () => {
				const elapsed = ((performance.now() - started) / 1000) % this.end;
				if (elapsed < 0.05 && index > 0) {
					index = -1;
				}
				while (index + 1 < TIMELINE.length && elapsed >= TIMELINE[index + 1][0]) {
					index++;
					show(island, TIMELINE[index][1]);
				}
				setTimeout(tick, 50);
			};
			tick();
		}
	};
})();