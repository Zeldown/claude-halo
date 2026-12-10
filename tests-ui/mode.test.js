const test = require("node:test");
const assert = require("node:assert");
const { deriveMode, SIZES } = require("../ui/mode.js");

const ui = (extra) => Object.assign({ surface: "island", hover: false, pinned: false, dismissed: [], dismissedAlerts: [] }, extra || {});

function session(id, urgency, extra) {
	return Object.assign({ id, title: id, urgency, ended: false, problem: null, blocking: null, activeAgents: 0 }, extra || {});
}

function snapshot(sessions, alerts) {
	return { sessions, alerts: alerts || [], accounts: [], liveSessions: sessions.length, activeAgents: 0, blocking: 0 };
}

test("nothing is shown without any session", () => {
	assert.strictEqual(deriveMode(snapshot([]), ui({ surface: "hidden" })).name, "hidden");
	assert.strictEqual(deriveMode(null, ui()).name, "hidden");
});

test("open sessions with nothing to report give the thin pill", () => {
	assert.strictEqual(deriveMode(snapshot([session("a", "idle")]), ui()).name, "idle");
	assert.strictEqual(SIZES.idle.h, 8);
});

test("one active session is compact, several are multi with a bubble", () => {
	assert.strictEqual(deriveMode(snapshot([session("a", "working"), session("b", "idle")]), ui()).name, "compact");
	const multi = deriveMode(snapshot([session("a", "working"), session("b", "question")]), ui());
	assert.strictEqual(multi.name, "multi");
	assert.strictEqual(multi.session.id, "b");
	assert.strictEqual(multi.next.id, "a");
});

test("blocking wins over hover and alerts, and can be dismissed to the terminal", () => {
	const blocked = session("a", "blocking", { blocking: { id: 7, kind: "permission" } });
	const alert = { kind: "offline", at: 1, sessions: ["b"] };
	assert.strictEqual(deriveMode(snapshot([blocked], [alert]), ui({ hover: true })).name, "permission");
	assert.strictEqual(deriveMode(snapshot([session("a", "blocking", { blocking: { id: 8, kind: "question" } })]), ui()).name, "ask");
	assert.strictEqual(deriveMode(snapshot([session("a", "blocking", { blocking: { id: 9, kind: "plan" } })]), ui()).name, "notice");
	assert.strictEqual(deriveMode(snapshot([blocked], [alert]), ui({ dismissed: [7] })).name, "problem");
});

test("hover expands, an alert shows until dismissed even on hover, done confirms", () => {
	assert.strictEqual(deriveMode(snapshot([session("a", "working")]), ui({ hover: true })).name, "expanded");
	const alert = { kind: "rateLimit", at: 5, sessions: ["a"] };
	assert.strictEqual(deriveMode(snapshot([session("a", "idle")], [alert]), ui()).name, "problem");
	assert.strictEqual(deriveMode(snapshot([session("a", "idle")], [alert]), ui({ hover: true })).name, "problem");
	assert.strictEqual(deriveMode(snapshot([session("a", "idle")], [alert]), ui({ dismissedAlerts: ["rateLimit:5:"] })).name, "idle");
	assert.strictEqual(deriveMode(snapshot([session("a", "done")]), ui()).name, "done");
});

test("game mode only shows the amber pill", () => {
	const blocked = session("a", "blocking", { blocking: { id: 7, kind: "permission" } });
	assert.strictEqual(deriveMode(snapshot([blocked]), ui({ surface: "gameAlert" })).name, "game");
	assert.strictEqual(deriveMode(snapshot([blocked]), ui({ surface: "hidden" })).name, "hidden");
});

test("usage alerts escalate and only a reached limit stays in game mode", () => {
	const notice = { kind: "quotaHigh", at: 9, threshold: 80, window: "fiveHour", percent: 82, sessions: [] };
	const warning = Object.assign({}, notice, { threshold: 95, percent: 96 });
	assert.strictEqual(deriveMode(snapshot([session("a", "working")], [notice]), ui()).name, "problem");
	assert.strictEqual(deriveMode(snapshot([session("a", "working")], [warning]), ui({ dismissedAlerts: ["quotaHigh:9:80"] })).name, "problem");
	const reached = { kind: "rateLimit", at: 9, window: "sevenDay", sessions: [] };
	const game = deriveMode(snapshot([session("a", "idle")], [reached]), ui({ surface: "gameAlert" }));
	assert.strictEqual(game.name, "game");
	assert.strictEqual(game.alert.kind, "rateLimit");
});

test("plugin items take their place by urgency, after sessions at the same level", () => {
	const status = { plugin: "dev.example", id: "build", template: "status", urgency: "working", title: "Build" };
	const alone = deriveMode(Object.assign(snapshot([session("a", "idle")]), { plugins: [status] }), ui());
	assert.strictEqual(alone.name, "compact");
	assert.strictEqual(alone.item.id, "build");
	const both = deriveMode(Object.assign(snapshot([session("a", "working")]), { plugins: [status] }), ui());
	assert.strictEqual(both.name, "multi");
	assert.strictEqual(both.session.id, "a");
	assert.strictEqual(both.nextItem.id, "build");
	const alert = { plugin: "dev.example", id: "deploy", template: "alert", urgency: "problem", title: "Deploy failed" };
	assert.strictEqual(deriveMode(Object.assign(snapshot([session("a", "working")]), { plugins: [alert] }), ui()).name, "pluginAlert");
	assert.strictEqual(deriveMode(Object.assign(snapshot([session("a", "working")]), { plugins: [alert] }), ui({ hover: true })).name, "pluginAlert");
	assert.strictEqual(deriveMode(Object.assign(snapshot([session("a", "working")]), { plugins: [alert] }), ui({ dismissedItems: ["dev.example/deploy"] })).name, "compact");
	const notice = { plugin: "dev.example", at: 5, notice: { title: "Done" } };
	assert.strictEqual(deriveMode(Object.assign(snapshot([session("a", "idle")]), { notices: [notice] }), ui()).name, "pluginNotice");
});