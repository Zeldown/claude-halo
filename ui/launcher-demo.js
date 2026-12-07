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
		shortcut: "Alt+Space",
		now: NOW
	};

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
		blank: { data: Object.assign({}, DATA, { sessions: [], history: [], projects: [] }) }
	};

	function type(text) {
		const input = document.getElementById("query");
		input.value = text;
		input.dispatchEvent(new Event("input", { bubbles: true }));
	}

	function press(key, ctrl) {
		document.dispatchEvent(new KeyboardEvent("keydown", { key, ctrlKey: Boolean(ctrl), bubbles: true }));
	}

	window.HaloLauncherDemo = {
		STATES,
		start(launcher, params) {
			document.body.classList.add("demo");
			if (params.get("theme")) {
				document.documentElement.dataset.theme = params.get("theme");
				document.body.classList.toggle("light", params.get("theme") === "light");
			}
			const state = STATES[params.get("state") || "open"] || STATES.open;
			launcher.load(state.data);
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
		}
	};
})();