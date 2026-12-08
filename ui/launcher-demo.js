(function () {
	if (window.__TAURI__) {
		return;
	}
	const NOW = Date.UTC(2026, 11, 7, 16, 36, 0);
	const minutes = (count) => NOW - count * 60000;

	const READY = { state: "ready", version: "2.1.339 (Claude Code)", path: "C:\\Users\\dev\\.local\\bin\\claude.exe" };

	const DATA = {
		sessions: [
			{ id: "a1", title: "Dashboard design", project: "claude-halo", cwd: "C:\\Users\\dev\\git\\claude-halo", urgency: "blocking", since: minutes(2), activeAgents: 0, waiting: true },
			{ id: "a2", title: "Database migration", project: "api-server", cwd: "C:\\Users\\dev\\git\\api-server", urgency: "working", since: minutes(14), activeAgents: 2, waiting: false }
		],
		history: [
			{ sessionId: "b1", title: "Fix the flaky login test", cwd: "C:\\Users\\dev\\git\\web-app", modified: minutes(48) },
			{ sessionId: "b2", title: "Release notes 2.0", cwd: "C:\\Users\\dev\\git\\docs-site", modified: minutes(180) },
			{ sessionId: "b3", title: "Upgrade the build to the new toolchain", cwd: "C:\\Users\\dev\\git\\api-server", modified: minutes(1500) },
			{ sessionId: "b4", title: "Explain the cache invalidation bug", cwd: "C:\\Users\\dev\\git\\web-app", modified: minutes(4000) },
			{ sessionId: "b5", title: "Translate the onboarding emails", cwd: "C:\\Users\\dev\\git\\docs-site", modified: minutes(9000) },
			{ sessionId: "b6", title: "Refactor the payment webhooks", cwd: "C:\\Users\\dev\\git\\api-server", modified: minutes(20000) }
		],
		projects: ["C:\\Users\\dev\\git\\claude-halo", "C:\\Users\\dev\\git\\api-server", "C:\\Users\\dev\\git\\web-app", "C:\\Users\\dev\\git\\docs-site"],
		claude: READY,
		models: [
			{ value: "default", displayName: "Default (recommended)", description: "Opus 5.5 · Best for everyday, complex tasks", efforts: ["low", "medium", "high", "xhigh", "max"] },
			{ value: "opus", displayName: "Opus 5.5", resolved: "claude-opus-5-5", description: "For complex work and everyday tasks", efforts: ["low", "medium", "high", "xhigh", "max"] },
			{ value: "sonnet", displayName: "Sonnet 5.5", description: "Most efficient for simpler tasks", efforts: ["low", "medium", "high", "xhigh", "max"] },
			{ value: "haiku", displayName: "Haiku 5.5", description: "Fastest for quick answers", efforts: ["low", "medium", "high"] }
		],
		terminals: [{ id: "wt", name: "Windows Terminal", shell: "powerShell" }, { id: "wt:Ubuntu", name: "Windows Terminal · Ubuntu", shell: "bash" }, { id: "pwsh", name: "PowerShell 7", shell: "powerShell" }, { id: "cmd", name: "cmd", shell: "cmd" }, { id: "gitbash", name: "Git Bash", shell: "bash" }],
		terminal: "wt",
		limit: 42,
		limitResets: NOW + 7200000,
		shortcut: "Alt+Space",
		now: NOW
	};

	const PLUGIN = "dev.example.deploy";
	const PLUGINS = [{
		id: PLUGIN,
		name: "Deploy",
		commands: [
			{ id: "scale", title: { key: "command.scale" }, subtitle: { key: "command.scaleHint" }, risk: "medium" },
			{ id: "restart", title: { key: "command.restart" }, subtitle: { key: "command.restartHint" }, risk: "high" },
			{ id: "status", title: { key: "command.status" }, risk: "read" }
		],
		sources: [{ id: "runbooks", title: { key: "source.runbooks" }, keyword: "doc" }]
	}];
	const PLUGIN_LOCALES = {
		[PLUGIN]: {
			en: { command: { scale: "Scale a service", scaleHint: "Changes the number of instances", restart: "Restart a service", restartHint: "Cuts the service for a few seconds", status: "Service status" }, param: { service: "Service", servicePlaceholder: "Which service", size: "Instances", dryRun: "Dry run" }, size: { one: "1", three: "3", five: "5" }, preview: { scale: "Scale {service} to {size} instances.", restart: "Restart {service} in production. Users are disconnected for about 10 seconds." }, source: { runbooks: "Runbooks" } },
			fr: { command: { scale: "Redimensionner un service", scaleHint: "Change le nombre d'instances", restart: "Redémarrer un service", restartHint: "Coupe le service quelques secondes", status: "État des services" }, param: { service: "Service", servicePlaceholder: "Quel service", size: "Instances", dryRun: "À blanc" }, size: { one: "1", three: "3", five: "5" }, preview: { scale: "Passer {service} à {size} instances.", restart: "Redémarrer {service} en production. Les utilisateurs sont déconnectés une dizaine de secondes." }, source: { runbooks: "Procédures" } }
		}
	};
	const SERVICES = ["api-gateway", "api-server", "auth", "billing", "web-app"];
	const RUNBOOKS = [
		{ id: "r1", title: "Roll back a deployment", snippet: "Revert to the previous release in two steps", meta: "deploy" },
		{ id: "r2", title: "Rotate the database password", snippet: "Without downtime, using the secondary user", meta: "database" },
		{ id: "r3", title: "Investigate a slow API", snippet: "Traces, slow queries and cache hit rate", meta: "api" },
		{ id: "r4", title: "Scale before a launch", snippet: "Warm the caches, then add instances", meta: "deploy" },
		{ id: "r5", title: "Restore a backup", snippet: "Point-in-time recovery from the nightly snapshot", meta: "database" }
	];
	const LONG_RUNBOOKS = [{ id: "l1", title: "Complete procedure to migrate every regional cluster to the new load balancer without interrupting the traffic", snippet: "Supercalifragilisticexpialidocious_identifier_without_any_space_at_all_in_the_snippet", meta: "infrastructure-and-networking" }];
	const DETAILS = {
		scale: { id: "scale", params: [{ name: "service", title: { key: "param.service" }, placeholder: { key: "param.servicePlaceholder" }, type: "text", required: true, complete: true, choices: [] }, { name: "size", title: { key: "param.size" }, type: "choice", required: true, complete: false, choices: [{ value: "1", title: { key: "size.one" } }, { value: "3", title: { key: "size.three" } }, { value: "5", title: { key: "size.five" } }] }, { name: "dryRun", title: { key: "param.dryRun" }, type: "toggle", required: false, complete: false, choices: [] }] },
		restart: { id: "restart", params: [{ name: "service", title: { key: "param.service" }, placeholder: { key: "param.servicePlaceholder" }, type: "text", required: true, complete: true, choices: [] }] },
		status: { id: "status", params: [] }
	};
	let runbooks = RUNBOOKS;

	function call(command, args) {
		const matching = (list, query) => list.filter((entry) => !query || (entry.title + " " + entry.snippet + " " + entry.meta).toLowerCase().includes(query.toLowerCase()));
		switch (command) {
			case "plugin_catalog": return PLUGINS;
			case "plugin_locales": return PLUGIN_LOCALES;
			case "plugin_command": return DETAILS[args.command] || null;
			case "plugin_complete": return SERVICES.filter((service) => service.startsWith(String(args.value).toLowerCase())).map((service) => ({ value: service, title: service }));
			case "plugin_prepare": return args.command === "status" ? { token: "t", risk: "read", preview: null } : { token: "t", risk: args.command === "restart" ? "high" : "medium", preview: { summary: { key: "preview." + args.command, params: args.params }, effect: args.command === "restart" ? "deploy restart " + args.params.service + " --env production" : "deploy scale " + args.params.service + " --replicas " + args.params.size, confirm: args.params.service } };
			case "plugin_run": return true;
			case "plugin_query": {
				const results = matching(runbooks, args.query).slice(0, args.plugin ? 50 : 3);
				return results.length ? [{ plugin: PLUGIN, source: "runbooks", results }] : [];
			}
			case "plugin_open": return true;
			default: return null;
		}
	}

	const settle = (milliseconds) => new Promise((resolve) => setTimeout(resolve, milliseconds || 120));

	const STATES = {
		open: { data: DATA },
		typing: { data: DATA, query: "web" },
		commands: { data: DATA, prefix: ">" },
		projects: { data: DATA, prefix: "@" },
		history: { data: DATA, prefix: "#", query: "api" },
		help: { data: DATA, prefix: "?" },
		actions: { data: DATA, select: 1, panel: true },
		empty: { data: DATA, query: "kubernetes cluster" },
		missing: { data: Object.assign({}, DATA, { claude: { state: "missing", version: null, path: null } }) },
		"signed-out": { data: Object.assign({}, DATA, { claude: Object.assign({}, READY, { state: "signedOut" }) }) },
		outdated: { data: Object.assign({}, DATA, { claude: { state: "outdated", version: "2.0.9 (Claude Code)", path: READY.path } }) },
		blank: { data: Object.assign({}, DATA, { sessions: [], history: [], projects: [] }) },
		ask: { data: DATA, query: "how do I undo the last commit" },
		long: { data: Object.assign({}, DATA, { sessions: [{ id: "l1", title: "Complete migration of the permission system to the new unified registry with full backward compatibility and audit trail", project: "Extremely-Long-Monorepo-Package-Name-For-Testing-Without-Any-Space", cwd: "C:\Users\dev\git\Extremely-Long-Monorepo-Package-Name-For-Testing-Without-Any-Space", urgency: "working", since: minutes(3), activeAgents: 12, waiting: false }], history: [{ sessionId: "l2", title: "Supercalifragilisticexpialidocious_and_another_identifier_without_any_space_at_all", cwd: "C:\Users\dev\git\docs-site", modified: minutes(9) }] }), query: "" },
		picker: { data: Object.assign({}, DATA, { limit: 86 }), picker: true },
		streaming: { data: DATA, answer: { question: "How do I undo the last commit without losing my changes?", choice: { model: "opus", effort: "high" }, events: [{ kind: "init", model: "claude-opus-5-5" }, { kind: "text", text: "Use a soft reset: it moves the branch back one commit and keeps your changes staged.\n\n```\ngit reset --soft HEAD~1\n```\n\nThen you can" }] } },
		answered: { data: DATA, answer: { question: "How do I undo the last commit without losing my changes?", events: [{ kind: "init", model: "claude-opus-5-5" }, { kind: "tools", tools: [{ name: "WebSearch", detail: "git reset soft vs mixed" }] }, { kind: "text", text: "Use a **soft reset**: it moves the branch back one commit and keeps your changes staged.\n\n```\ngit reset --soft HEAD~1\n```\n\n- `--soft` keeps changes staged\n- `--mixed` keeps them unstaged\n- `--hard` throws them away\n\nIf the commit is already pushed, prefer `git revert`." }, { kind: "result", error: false }] } },
		offer: { data: DATA, offer: "Revert the commit and fix the failing test in api-server.", answer: { question: "Why does the CI fail on main?", events: [{ kind: "init", model: "claude-opus-5-5" }, { kind: "text", text: "The last commit removed a migration that the tests still expect." }, { kind: "result", error: false }] } },
		promote: { data: DATA, promote: true, answer: { question: "Why does the CI fail on main?", events: [{ kind: "init", model: "claude-opus-5-5" }, { kind: "text", text: "The last commit removed a migration that the tests still expect." }, { kind: "result", error: false }] } },
		"promote-remote": { data: DATA, promote: true, remote: true, answer: { question: "Why does the CI fail on main?", events: [{ kind: "init", model: "claude-opus-5-5" }, { kind: "text", text: "The last commit removed a migration that the tests still expect." }, { kind: "result", error: false }] } },
		task: { data: DATA, task: { folder: "C:\\Users\\dev\\git\\api-server", mode: "acceptEdits", permissions: [{ id: 41, kind: "permission", toolName: "Bash", detail: "npm test -- --runInBand migrations", always: "Bash(npm test *)" }] }, answer: { question: "Why does the CI fail on main?", events: [{ kind: "init", model: "claude-opus-5-5" }, { kind: "text", text: "The last commit removed a migration that the tests still expect." }, { kind: "result", error: false }] } },
		"task-long": { data: DATA, task: { folder: "C:\\Users\\dev\\git\\a-repository-with-an-extremely-long-name-for-testing", mode: "default", permissions: [{ id: 42, kind: "permission", toolName: "Bash", detail: "powershell -NoProfile -Command \"Get-ChildItem -Recurse -Filter *.json | ForEach-Object { (Get-Content $_.FullName -Raw | ConvertFrom-Json).dependencies } | Sort-Object -Unique\" && npm run build:all -- --verbose --no-cache", always: null }] }, answer: { question: "Rebuild everything", events: [{ kind: "init", model: "claude-opus-5-5" }, { kind: "result", error: false }] } },
		dictating: { data: DATA, query: "Dans le dossier web, ", voice: [{ state: "listening", levels: [0.2, 0.5, 0.8, 0.4, 0.6, 0.9, 0.3, 0.5, 0.7, 0.2], text: "ajoute un test pour le cas où la liste est vide" }] },
		correction: { data: DATA, query: "installe express avec p n p m dans le dossier web", correction: ["installe express avec p n p m dans le dossier web", "Installe express avec pnpm dans le dossier web."] },
		"correction-rephrased": { data: DATA, query: "ajoute un test", correction: ["ajoute un test", "Ajoute un test unitaire complet qui couvre aussi la liste vide et les entrées nulles du module de configuration", true] },
		"plugin-commands": { data: DATA, prefix: ">" },
		"plugin-mixed": { data: DATA, query: "deploy" },
		"plugin-source": { data: DATA, query: "doc database" },
		"plugin-source-long": { data: DATA, query: "doc ", runbooks: LONG_RUNBOOKS },
		"plugin-form": { data: DATA, plugin: { command: "scale", type: "api" } },
		"plugin-form-empty": { data: DATA, plugin: { command: "restart" } },
		"plugin-preview": { data: DATA, plugin: { command: "scale", type: "api-server", enter: 3 } },
		"plugin-confirm": { data: DATA, plugin: { command: "restart", type: "auth", enter: 1, phrase: "au" } },
		"plugin-confirm-ready": { data: DATA, plugin: { command: "restart", type: "auth", enter: 1, phrase: "auth" } },
		failed: { data: DATA, answer: { question: "Summarize the release notes", events: [{ kind: "result", error: true, text: "Claude Code could not answer. Try again, or check that Claude Code is signed in." }] } }
	};

	function type(text) {
		const input = document.getElementById("query");
		input.value = text;
		input.dispatchEvent(new Event("input", { bubbles: true }));
	}

	function press(key, ctrl) {
		document.dispatchEvent(new KeyboardEvent("keydown", { key, ctrlKey: Boolean(ctrl), bubbles: true }));
	}

	function fill(selector, text) {
		const input = document.querySelector(selector);
		input.value = text;
		input.dispatchEvent(new Event("input", { bubbles: true }));
	}

	async function runPlugin(launcher, plugin) {
		launcher.pluginCommand(PLUGIN, plugin.command);
		await settle();
		if (plugin.type) {
			fill(".plugin-form .field.active .field-input", plugin.type);
			await settle();
		}
		for (let step = 0; step < (plugin.enter || 0); step++) {
			press("Enter");
			await settle();
		}
		if (plugin.phrase) {
			fill("#plugin-phrase", plugin.phrase);
		}
	}

	window.HaloLauncherDemo = {
		STATES,
		call,
		async start(launcher, params) {
			document.body.classList.add("demo");
			if (params.get("theme")) {
				document.documentElement.dataset.theme = params.get("theme");
				document.body.classList.toggle("light", params.get("theme") === "light");
			}
			const state = STATES[params.get("state") || "open"] || STATES.open;
			runbooks = state.runbooks || RUNBOOKS;
			await launcher.load(state.data);
			if (state.prefix) {
				type(state.prefix);
			}
			if (state.query) {
				type(state.query);
			}
			for (let step = 0; step < (state.select || 0); step++) {
				press("ArrowDown");
			}
			if (state.panel) {
				press("k", true);
			}
			if (state.picker) {
				launcher.picker();
			}
			if (state.answer) {
				launcher.simulate(state.answer.question, state.answer.events, state.answer.choice);
			}
			if (state.offer) {
				launcher.offer(state.offer);
			}
			if (state.promote) {
				launcher.promote();
			}
			if (state.remote) {
				launcher.toggleRemote();
			}
			if (state.correction) {
				launcher.correction(state.correction[0], state.correction[1], Boolean(state.correction[2]));
			}
			for (const update of state.voice || []) {
				launcher.voice(update);
			}
			if (state.task) {
				launcher.task(state.task.folder, state.task.mode, state.task.permissions);
			}
			if (state.plugin) {
				await runPlugin(launcher, state.plugin);
			}
			if (state.query) {
				await settle();
			}
		}
	};
})();