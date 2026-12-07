(function (root) {
	const SIZES = {
		hidden: { w: 64, h: 8, r: 4 },
		idle: { w: 108, h: 8, r: 4 },
		game: { w: 38, h: 38, r: 19 },
		compact: { w: 360, h: 38, r: 19 },
		multi: { w: 372, h: 38, r: 19 },
		done: { w: 320, h: 38, r: 19 },
		expanded: { w: 600, h: 0, r: 28 },
		permission: { w: 540, h: 0, r: 28, bounce: true },
		ask: { w: 540, h: 0, r: 28, bounce: true },
		notice: { w: 540, h: 0, r: 28, bounce: true },
		problem: { w: 500, h: 0, r: 26, bounce: true }
	};

	const ACTIVE = ["working", "question"];

	function blockingMode(kind) {
		if (kind === "permission") {
			return "permission";
		}
		if (kind === "question") {
			return "ask";
		}
		return "notice";
	}

	function deriveMode(snapshot, ui) {
		if (!snapshot || ui.surface === "hidden") {
			return { name: "hidden" };
		}
		const sessions = snapshot.sessions.filter((session) => !session.ended || session.problem);
		const blocked = sessions.find((session) => session.urgency === "blocking" && session.blocking);
		if (ui.surface === "gameAlert") {
			return { name: "game", session: blocked, alert: blocked ? null : snapshot.alerts.find((candidate) => candidate.kind === "rateLimit") };
		}
		if (blocked && !ui.pinned && !ui.dismissed.includes(blocked.blocking.id)) {
			return { name: blockingMode(blocked.blocking.kind), session: blocked };
		}
		if (ui.pinned || ui.hover) {
			return { name: "expanded" };
		}
		const alert = snapshot.alerts.find((candidate) => !ui.dismissedAlerts.includes(alertKey(candidate)));
		if (alert) {
			return { name: "problem", alert };
		}
		const active = sessions.filter((session) => ACTIVE.includes(session.urgency) || session.urgency === "blocking");
		if (active.length >= 2) {
			return { name: "multi", session: active[0], next: active[1], active };
		}
		if (active.length === 1) {
			return { name: "compact", session: active[0] };
		}
		const done = sessions.find((session) => session.urgency === "done");
		if (done) {
			return { name: "done", session: done };
		}
		return { name: "idle" };
	}

	function alertKey(alert) {
		return alert.kind + ":" + alert.at + ":" + (alert.threshold || "");
	}

	function modeKey(mode) {
		const parts = [mode.name];
		if (mode.session) {
			parts.push(mode.session.id, mode.session.urgency, mode.session.blocking ? mode.session.blocking.id : "");
		}
		if (mode.alert) {
			parts.push(alertKey(mode.alert));
		}
		return parts.join("|");
	}

	const api = { SIZES, deriveMode, alertKey, modeKey };
	if (typeof module !== "undefined" && module.exports) {
		module.exports = api;
	} else {
		root.HaloMode = api;
	}
})(typeof globalThis !== "undefined" ? globalThis : this);