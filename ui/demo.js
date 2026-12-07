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
			origin: "Terminal",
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

	const WORKING = session("a", "Migration de la base", "working", {
		tool: "Edit",
		detail: "schema.sql",
		activeAgents: 1,
		agents: [
			{ id: "e1", kind: "Explore", description: "Usages du schéma dans les services", depth: 0, startedAt: BASE - 62000, endedAt: null, tool: null, blocked: false },
			{ id: "g1", kind: "general-purpose", description: "Compilation et tests", depth: 0, startedAt: BASE - 110000, endedAt: BASE - 62000, tool: null, blocked: false }
		]
	});
	const ASKING = session("b", "Design du tableau de bord", "question", { project: "claude-halo", question: "Garde-t-on la barre latérale repliée par défaut ?", since: BASE - 120000 });
	const REFACTO = session("c", "Refonte du middleware d'auth", "working", { project: "web-app", branch: "feat/auth", origin: "Claude Desktop", tool: "Bash", detail: "npm test", since: BASE - 1104000 });
	const DONE = session("d", "Notes de version 2.0", "done", { project: "docs-site", account: "compte perso", since: BASE - 3000 });
	const IDLE = session("e", "Notes de version 2.0", "idle", { project: "docs-site", since: BASE - 180000 });
	const LONG = session("f", "Migration complète du système de permissions vers le nouveau registre unifié avec compatibilité ascendante", "working", { project: "Extremely-Long-Monorepo-Package-Name-For-Testing", branch: "feature/very-long-branch-name-for-testing", tool: "Bash", detail: "npm run test -- --filter=@acme/permissions --reporter=verbose --coverage --runInBand", since: BASE - 4000000 });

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

	const PERMISSION = session("a", "Migration de la base", "blocking", {
		blocking: { id: 11, kind: "permission", agentId: null, toolUseId: "t1", toolName: "Bash", detail: "npm publish --tag latest", message: null, toolInput: { command: "npm publish --tag latest" }, suggestions: [{ type: "addRules" }], at: BASE - 8000, answerable: true }
	});
	const ASK = session("b", "Design du tableau de bord", "blocking", {
		blocking: {
			id: 12,
			kind: "question",
			agentId: null,
			toolUseId: "q1",
			toolName: "AskUserQuestion",
			detail: null,
			message: null,
			toolInput: { questions: [{ question: "Quelle position pour l'island ?", header: "Position", multiSelect: false, options: [{ label: "En haut au centre (Recommended)", description: "" }, { label: "En haut à droite", description: "" }, { label: "Au-dessus de la barre des tâches", description: "" }] }] },
			suggestions: null,
			at: BASE - 3000,
			answerable: true
		}
	});
	const LONG_PERMISSION = session("f", LONG.title, "blocking", {
		blocking: { id: 13, kind: "permission", agentId: "g1", toolUseId: "t2", toolName: "Bash", detail: LONG.detail, message: null, toolInput: { command: LONG.detail + " && npm publish --tag latest --access public" }, suggestions: [], at: BASE - 65000, answerable: false }
	});
	const RATE = { kind: "rateLimit", message: "API Error: Rate limit reached", sessions: ["a", "c", "f"], at: BASE - 5000, resetsAt: BASE + 7440000 };

	const STATES = {
		hidden: { payload: { snapshot: snapshot([]), surface: "hidden" }, caption: "Aucune session : rien n'est affiché" },
		idle: { payload: { snapshot: snapshot([IDLE]), surface: "island" }, caption: "Sessions ouvertes, rien à signaler : une fine pastille" },
		compact: { payload: { snapshot: snapshot([WORKING, IDLE]), surface: "island" }, caption: "Une session au travail : action en cours, sous-agents, durée" },
		multi: { payload: { snapshot: snapshot([WORKING, ASKING, REFACTO]), surface: "island" }, caption: "Plusieurs sessions : la plus urgente au centre, la suivante en bulle" },
		expanded: { payload: { snapshot: snapshot([ASKING, WORKING, REFACTO, DONE]), surface: "island" }, hover: true, caption: "Étendu au survol : compte, quotas, sessions, sous-agents" },
		permission: { payload: { snapshot: snapshot([PERMISSION, ASKING]), surface: "island" }, caption: "Permission : s'ouvre seule, sans prendre le focus" },
		ask: { payload: { snapshot: snapshot([ASK, WORKING]), surface: "island" }, caption: "Question bloquante : réponse au clic" },
		problem: { payload: { snapshot: snapshot([WORKING, REFACTO], { alerts: [RATE] }), surface: "island" }, caption: "Problème commun à 3 sessions : une seule alerte" },
		done: { payload: { snapshot: snapshot([DONE]), surface: "island" }, caption: "Terminé : confirmation brève, puis repos" },
		game: { payload: { snapshot: snapshot([PERMISSION]), surface: "gameAlert" }, caption: "Jeu en plein écran : seule une pastille ambre signale un bloquant" },
		long: { payload: { snapshot: snapshot([LONG, IDLE]), surface: "island" }, caption: "Textes très longs : abrégés, rien ne déborde" },
		"long-permission": { payload: { snapshot: snapshot([LONG_PERMISSION]), surface: "island" }, caption: "Permission d'un sous-agent, commande très longue, réponse au terminal" },
		"long-expanded": { payload: { snapshot: snapshot([LONG, WORKING, ASKING, REFACTO, DONE, IDLE, session("g", "Septième session", "idle")]), surface: "island" }, hover: true, caption: "Étendu avec 7 sessions et textes longs" }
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
		[30.6, "idle"],
		[32.4, "hidden"]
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
		const blocking = state.payload.snapshot.blocking > 0;
		const surface = fullscreen && state.payload.surface !== "hidden" ? (blocking ? "gameAlert" : "hidden") : state.payload.surface;
		island.update(Object.assign({}, state.payload, { surface }));
		const caption = document.getElementById("caption");
		if (caption && !new URLSearchParams(location.search).has("nocaption")) {
			caption.textContent = state.caption;
		}
	}

	window.HaloDemo = {
		STATES,
		show,
		setFullscreen(island, value) {
			fullscreen = value;
			if (current) {
				show(island, current);
			}
		},
		TIMELINE,
		end: 34.4,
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