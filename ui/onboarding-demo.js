(function (root) {
	const READY = { state: "ready", version: "2.1.240 (Claude Code)", path: "C:\\Users\\dev\\.local\\bin\\claude.exe" };
	const FILES = [{ path: "~\\.claude\\settings.json", error: null }];
	const WSL = [{ distro: "Ubuntu-24.04", config: "/home/dev/.claude" }];
	const INFO = { claude: READY, files: FILES, wsl: WSL, launcherShortcut: "Alt+Space", launcherWanted: "Alt+Space", pinShortcut: "Ctrl+Alt+Space", answerModifiers: "Ctrl+Alt", version: "0.2.0" };
	const DIFF = [
		{ kind: "ctx", number: 1, text: "{" },
		{ kind: "ctx", number: 2, text: "  \"model\": \"opus\"," },
		{ kind: "add", number: 3, text: "  \"hooks\": {" },
		{ kind: "add", number: 4, text: "    \"SessionStart\": [{ \"hooks\": [{ \"type\": \"command\"," },
		{ kind: "add", number: 5, text: "      \"command\": \"\\\"C:/…/claude-halo.exe\\\" hook\", \"async\": true }] }]," },
		{ kind: "add", number: 6, text: "    \"PermissionRequest\": [{ \"hooks\": [{ \"type\": \"command\"," },
		{ kind: "add", number: 7, text: "      \"command\": \"\\\"C:/…/claude-halo.exe\\\" hook --wait\" }] }]" },
		{ kind: "add", number: 8, text: "  }," },
		{ kind: "gap", number: null, text: "" },
		{ kind: "del", number: 14, text: "  \"statusLine\": { \"type\": \"command\", \"command\": \"~/bin/status.sh\" }" },
		{ kind: "add", number: 14, text: "  \"statusLine\": { \"type\": \"command\"," },
		{ kind: "add", number: 15, text: "    \"command\": \"\\\"C:/…/claude-halo.exe\\\" tap | ~/bin/status.sh\" }" },
		{ kind: "ctx", number: 16, text: "}" }
	];
	const PLAN = [
		{ kind: "settings", path: "~\\.claude\\settings.json", added: 31, removed: 1, lines: DIFF, error: null, wsl: null },
		{ kind: "settings", path: "\\\\wsl.localhost\\Ubuntu-24.04\\home\\dev\\.claude\\settings.json", added: 30, removed: 0, lines: DIFF, error: null, wsl: "Ubuntu-24.04" },
		{ kind: "startup", path: "HKCU\\…\\CurrentVersion\\Run · Claude Halo", added: 1, removed: 0, lines: [], error: null, wsl: null }
	];
	const STEPS = [
		{ id: "settings", ok: true, count: 0, detail: null },
		{ id: "backup", ok: true, count: 2, detail: null },
		{ id: "hooks", ok: true, count: 2, detail: null },
		{ id: "wsl", ok: true, count: 1, detail: "Ubuntu-24.04" },
		{ id: "startup", ok: true, count: 1, detail: null },
		{ id: "test", ok: true, count: 12, detail: null }
	];

	const info = (patch) => Object.assign({}, INFO, patch);
	const STATES = {
		"welcome": (state) => { Object.assign(state, { page: "intro", info: INFO }); state.choices.wsl = ["Ubuntu-24.04"]; },
		"claude-checking": (state) => Object.assign(state, { page: "claude", info: null, checking: true }),
		"claude-ready": (state) => Object.assign(state, { page: "claude", info: INFO, checking: false }),
		"claude-absent": (state) => Object.assign(state, { page: "claude", info: info({ claude: { state: "missing", version: null, path: null }, wsl: [] }), checking: false }),
		"claude-logged-out": (state) => Object.assign(state, { page: "claude", info: info({ claude: Object.assign({}, READY, { state: "signedOut" }) }), checking: false }),
		"claude-old": (state) => Object.assign(state, { page: "claude", info: info({ claude: { state: "outdated", version: "2.0.14 (Claude Code)", path: READY.path } }), checking: false }),
		"settings-unreadable": (state) => Object.assign(state, { page: "claude", info: info({ files: [{ path: "~\\.claude\\settings.json", error: "expected `,` or `}` at line 12 column 5" }] }), checking: false }),
		"answers": (state) => Object.assign(state, { page: "answers", info: INFO }),
		"answers-follow": (state) => { Object.assign(state, { page: "answers", info: INFO }); state.choices.answers = false; },
		"shortcuts": (state) => Object.assign(state, { page: "shortcuts", info: INFO }),
		"shortcut-taken": (state) => Object.assign(state, { page: "shortcuts", info: info({ launcherShortcut: "Alt+Shift+Space" }) }),
		"shortcut-wayland": (state) => Object.assign(state, { page: "shortcuts", info: info({ launcherShortcut: "Ctrl+Alt+Space", launcherWanted: "Ctrl+Alt+Space", pinShortcut: "Ctrl+Alt+Shift+Space", wayland: true }) }),
		"game": (state) => Object.assign(state, { page: "game", info: INFO }),
		"game-essential": (state) => { Object.assign(state, { page: "game", info: INFO }); state.choices.gameFollowOnly = true; state.choices.gameSound = true; },
		"system": (state) => { Object.assign(state, { page: "system", info: INFO }); state.choices.wsl = ["Ubuntu-24.04"]; },
		"system-manual": (state) => { Object.assign(state, { page: "system", info: info({ wsl: [] }) }); state.choices.updateMode = "manual"; state.choices.updateChannel = "beta"; state.choices.startup = false; },
		"review": (state) => Object.assign(state, { page: "review", info: INFO, plan: PLAN }),
		"review-diff": (state) => Object.assign(state, { page: "review", info: INFO, plan: PLAN, diff: 0 }),
		"review-broken": (state) => Object.assign(state, { page: "review", info: INFO, plan: [Object.assign({}, PLAN[0], { added: 0, removed: 0, lines: [], error: "expected `,` or `}` at line 12 column 5" }), PLAN[2]] }),
		"review-nothing": (state) => Object.assign(state, { page: "review", info: INFO, plan: [] }),
		"applying": (state) => { Object.assign(state, { page: "applying", info: INFO, applying: true, steps: STEPS.slice(0, 3) }); state.choices.wsl = ["Ubuntu-24.04"]; },
		"done": (state) => { Object.assign(state, { page: "done", info: INFO, steps: STEPS }); state.choices.wsl = ["Ubuntu-24.04"]; },
		"done-failed": (state) => Object.assign(state, { page: "done", info: INFO, steps: [STEPS[0], STEPS[1], { id: "hooks", ok: false, count: 0, detail: "~\\.claude\\settings.json: access denied (os error 5)" }, STEPS[4], { id: "test", ok: false, count: 0, detail: null }] }),
		"tour-1": (state) => Object.assign(state, { page: "tour", info: INFO, tour: 0 }),
		"tour-2": (state) => Object.assign(state, { page: "tour", info: INFO, tour: 1 }),
		"tour-3": (state) => Object.assign(state, { page: "tour", info: INFO, tour: 2 })
	};

	function apply(name, state) {
		(STATES[name] || STATES.welcome)(state);
	}

	const wait = (milliseconds) => new Promise((done) => setTimeout(done, milliseconds));

	async function invoke(command, args, state) {
		if (command === "welcome_state") {
			await wait(700);
			return state.info || INFO;
		}
		if (command === "welcome_plan") {
			await wait(300);
			return PLAN;
		}
		if (command === "welcome_apply") {
			for (const step of STEPS) {
				await wait(380);
				root.dispatchEvent(new CustomEvent("halo-welcome-step", { detail: step }));
			}
			return STEPS;
		}
		return null;
	}

	root.HaloSetupDemo = { STATES, apply, invoke, languages: [{ code: "en", name: "English" }, { code: "fr", name: "Français" }] };
})(typeof globalThis !== "undefined" ? globalThis : this);