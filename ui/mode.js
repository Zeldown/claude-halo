(function (root) {
	const SIZES = {
		hidden: { w: 64, h: 8, r: 4 },
		idle: { w: 108, h: 8, r: 4 },
		game: { w: 38, h: 38, r: 19 },
		gamePrompt: { w: 440, h: 0, r: 22 },
		compact: { w: 360, h: 38, r: 19 },
		multi: { w: 372, h: 38, r: 19 },
		done: { w: 320, h: 38, r: 19 },
		expanded: { w: 600, h: 0, r: 28 },
		permission: { w: 540, h: 0, r: 28, bounce: true },
		ask: { w: 540, h: 0, r: 28, bounce: true },
		notice: { w: 540, h: 0, r: 28, bounce: true },
		problem: { w: 500, h: 0, r: 26, bounce: true },
		pluginAlert: { w: 500, h: 0, r: 26, bounce: true },
		pluginNotice: { w: 320, h: 38, r: 19 },
		mini: { w: 0, h: 38, r: 19 },
		claude: { w: 0, h: 38, r: 19 },
		voice: { w: 460, h: 38, r: 19 },
		voiceConfirm: { w: 540, h: 0, r: 28, bounce: true },
		reading: { w: 460, h: 38, r: 19 },
		readOffer: { w: 500, h: 0, r: 26, bounce: true },
		news: { w: 460, h: 0, r: 26 }
	};

	const RANK = ["blocking", "problem", "question", "working", "done", "idle"];

	function rank(urgency) {
		const index = RANK.indexOf(urgency);
		return index < 0 ? RANK.length : index;
	}

	function itemKey(item) {
		return item.plugin + "/" + item.id;
	}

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
			if (blocked && blocked.blocking.answerable && ["permission", "question"].includes(blocked.blocking.kind)) {
				return { name: "gamePrompt", session: blocked };
			}
			return { name: "game", session: blocked, alert: blocked ? null : snapshot.alerts.find((candidate) => candidate.kind === "rateLimit") };
		}
		if (blocked && !ui.pinned && !ui.dismissed.includes(blocked.blocking.id)) {
			return { name: blockingMode(blocked.blocking.kind), session: blocked };
		}
		const items = (snapshot.plugins || []).filter((item) => !(ui.dismissedItems || []).includes(itemKey(item)));
		const urgentItem = items.find((item) => item.template === "alert" && item.urgency === "blocking");
		if (urgentItem && !ui.pinned) {
			return { name: "pluginAlert", item: urgentItem };
		}
		if (ui.pinned) {
			return { name: "expanded" };
		}
		const alert = snapshot.alerts.find((candidate) => !ui.dismissedAlerts.includes(alertKey(candidate)));
		if (alert) {
			return { name: "problem", alert };
		}
		const problemItem = items.find((item) => item.template === "alert" && item.urgency === "problem");
		if (problemItem) {
			return { name: "pluginAlert", item: problemItem };
		}
		if (ui.hover) {
			return { name: "expanded" };
		}
		const entries = sessions
			.filter((session) => ACTIVE.includes(session.urgency) || session.urgency === "blocking")
			.map((session) => ({ session, rank: rank(session.urgency), order: 0 }))
			.concat(items.filter((item) => ["status", "progress"].includes(item.template) && rank(item.urgency) <= rank("working")).map((item) => ({ item, rank: rank(item.urgency), order: 1 })))
			.sort((left, right) => left.rank - right.rank || left.order - right.order);
		if (entries.length >= 2) {
			return { name: "multi", session: entries[0].session, item: entries[0].item, next: entries[1].session, nextItem: entries[1].item, active: entries };
		}
		if (entries.length === 1) {
			return { name: "compact", session: entries[0].session, item: entries[0].item };
		}
		const notice = (snapshot.notices || [])[snapshot.notices ? snapshot.notices.length - 1 : 0];
		if (notice) {
			return { name: "pluginNotice", notice };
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
		if (mode.item) {
			parts.push(itemKey(mode.item), mode.item.urgency);
		}
		if (mode.notice) {
			parts.push(mode.notice.plugin, mode.notice.at);
		}
		if (mode.alert) {
			parts.push(alertKey(mode.alert));
		}
		return parts.join("|");
	}

	const api = { SIZES, deriveMode, alertKey, modeKey, itemKey };
	if (typeof module !== "undefined" && module.exports) {
		module.exports = api;
	} else {
		root.HaloMode = api;
	}
})(typeof globalThis !== "undefined" ? globalThis : this);