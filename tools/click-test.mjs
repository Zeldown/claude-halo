import { spawn } from "node:child_process";
import { rmSync } from "node:fs";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { tmpdir } from "node:os";

const root = resolve(process.argv[2] || ".");
const states = (process.argv[3] || "idle,compact,multi,expanded,permission,ask,problem,done,limit-warning,plugin-alert,plugin-expanded,plugin-compact,ask-follow,permission-follow,news").split(",");
const page = pathToFileURL(join(root, "ui", "index.html")).href + "?live-demo";
const profile = join(tmpdir(), "claude-halo-click-" + process.pid);
const port = 9500 + (process.pid % 300);
const chrome = spawn("C:/Program Files/Google/Chrome/Application/chrome.exe", [
	"--headless=new", "--remote-debugging-port=" + port, "--user-data-dir=" + profile, "--allow-file-access-from-files", "--no-first-run", "about:blank"
], { windowsHide: true, stdio: "ignore" });

const STUB = `if (location.pathname.endsWith("index.html")) {
window.__invokes = [];
window.__listeners = {};
window.__TAURI__ = {
	core: { invoke: (command, args) => {
		window.__invokes.push(command + " " + JSON.stringify(args || {}));
		if (command === "locale_info") return Promise.resolve({ language: "fr", setting: null, languages: [{ code: "en", name: "English" }, { code: "fr", name: "Français" }] });
		if (command === "set_language") return Promise.resolve({ language: "fr", setting: (args || {}).language || null, languages: [{ code: "en", name: "English" }, { code: "fr", name: "Français" }] });
		if (command === "focus_session") return Promise.resolve(false);
		if (command === "update_status") return Promise.resolve(window.HaloDemo.updateStatus);
		if (command === "settings_info" || command === "set_setting") { const info = window.HaloDemo.settings; if (args && args.key) info[args.key] = args.value; return Promise.resolve(JSON.parse(JSON.stringify(info))); }
		return Promise.resolve(null);
	} },
	event: { listen: (name, callback) => { window.__listeners[name] = callback; return Promise.resolve(() => {}); } }
};
}`;

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
let target;
for (let i = 0; i < 75 && !target; i++) {
	await sleep(200);
	try {
		target = (await (await fetch("http://127.0.0.1:" + port + "/json")).json()).find((entry) => entry.type === "page");
	} catch {
	}
}
const socket = new WebSocket(target.webSocketDebuggerUrl);
await new Promise((done) => socket.addEventListener("open", done));
let id = 0;
const pending = new Map();
socket.addEventListener("message", (event) => {
	const message = JSON.parse(event.data);
	if (message.id && pending.has(message.id)) {
		pending.get(message.id)(message);
		pending.delete(message.id);
	}
});
const send = (method, params = {}) => new Promise((done) => {
	id++;
	pending.set(id, done);
	socket.send(JSON.stringify({ id, method, params }));
});
const evaluate = async (expression) => (await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true })).result?.result?.value;
await send("Page.enable");
await send("Page.addScriptToEvaluateOnNewDocument", { source: STUB });
await send("Emulation.setDeviceMetricsOverride", { width: 900, height: 640, deviceScaleFactor: 1, mobile: false });

async function load(state) {
	await send("Page.navigate", { url: page + "&state=" + state });
	for (let i = 0; i < 100 && !(await evaluate("window.__ready === true")); i++) {
		await sleep(50);
	}
	await evaluate("window.__listeners['halo://demo']({ payload: '" + state + "' }); true");
	await sleep(900);
}

const signature = `JSON.stringify([document.getElementById('island').innerHTML.replace(/style="[^"]*"/g, ''), window.__invokes.length, document.querySelectorAll('.motion-shaking').length, window.HaloIsland.state().mode])`;
const targets = `JSON.stringify([...document.querySelectorAll('#island *')].filter((element) => {
	const style = getComputedStyle(element);
	const box = element.getBoundingClientRect();
	return style.cursor === 'pointer' && box.width > 0 && style.visibility !== 'hidden' && !(element.parentElement && getComputedStyle(element.parentElement).cursor === 'pointer');
}).map((element) => { const box = element.getBoundingClientRect(); return { x: box.left + box.width / 2, y: box.top + box.height / 2, label: (element.className || element.tagName) + ' ' + element.textContent.trim().slice(0, 30) }; }))`;

const failures = [];
let clicks = 0;
for (const state of states) {
	await load(state);
	const lookalikes = JSON.parse(await evaluate(`JSON.stringify([...document.querySelectorAll('#island .btn, #island .option, #island .icon-btn, #island .switch, #island .link, #island .segmented button')].filter((element) => getComputedStyle(element).cursor !== 'pointer' && getComputedStyle(element).visibility !== 'hidden' && (element.classList.contains('option') ? getComputedStyle(element).backgroundColor !== 'rgba(0, 0, 0, 0)' : true)).map((element) => element.className + ' ' + element.textContent.trim().slice(0, 30)))`));
	for (const lookalike of lookalikes) {
		failures.push(state + " → looks clickable but is not: " + lookalike);
		console.log(state.padEnd(16), "FAKE", lookalike);
	}
	const count = JSON.parse(await evaluate(targets)).length;
	for (let index = 0; index < count; index++) {
		await load(state);
		const list = JSON.parse(await evaluate(targets));
		const item = list[index];
		if (!item) {
			continue;
		}
		const before = await evaluate(signature);
		await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: item.x, y: item.y });
		await send("Input.dispatchMouseEvent", { type: "mousePressed", x: item.x, y: item.y, button: "left", clickCount: 1 });
		await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: item.x, y: item.y, button: "left", clickCount: 1 });
		await sleep(80);
		const shaking = await evaluate("document.querySelectorAll('.motion-shaking').length");
		await sleep(500);
		const after = await evaluate(signature);
		const invokes = await evaluate("JSON.stringify(window.__invokes.filter((entry) => !entry.startsWith('locale_info') && !entry.startsWith('plugin_locales') && !entry.startsWith('ready') && !entry.startsWith('shape')))");
		clicks++;
		if (before === after && !shaking && invokes === "[]") {
			failures.push(state + " → " + item.label);
		}
		console.log(state.padEnd(16), (before !== after || shaking || invokes !== "[]" ? "ok  " : "DEAD"), item.label, shaking ? "(shake)" : "", invokes !== "[]" ? invokes : "");
	}
}
await load("expanded");
await evaluate("window.HaloIsland.setHover(true); true");
await sleep(600);
const unfolded = await evaluate("window.HaloIsland.state().mode");
const gear = JSON.parse(await evaluate("JSON.stringify((() => { const box = document.querySelector('[data-action=settings]').getBoundingClientRect(); return { x: box.left + box.width / 2, y: box.top + box.height / 2 }; })())"));
await send("Input.dispatchMouseEvent", { type: "mousePressed", x: gear.x, y: gear.y, button: "left", clickCount: 1 });
await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: gear.x, y: gear.y, button: "left", clickCount: 1 });
await evaluate("window.__listeners['halo://collapse'] && window.__listeners['halo://collapse']({ payload: null }); true");
await sleep(900);
const folded = await evaluate("window.HaloIsland.state().mode");
const asked = await evaluate("window.__invokes.some((entry) => entry.startsWith('settings_open'))");
console.log("settings".padEnd(16), unfolded + " → " + folded);
if (unfolded !== "expanded" || folded === "expanded" || !asked) {
	failures.push("the island stays unfolded over the settings it opened (" + unfolded + " → " + folded + ")");
}
const CLICKABLE = "[data-index], [data-action-index], [data-back], [data-copy-command], [data-decide], [data-effort-index], [data-folder-index], [data-follow], [data-mode-index], [data-model-index], [data-notice], [data-panel], [data-picker], [data-primary], [data-promote], [data-remote-toggle], [data-stop], [data-task-copy], [data-task-terminal], [data-terminal], [data-vrow], [data-vaction], [data-vback], [data-vprimary], [data-vchoice], [data-vtoggle], [data-vfield-row], button";
const launcher = pathToFileURL(join(root, "ui", "launcher.html")).href;
await send("Page.navigate", { url: launcher });
await sleep(800);
const launcherStates = (await evaluate("Object.keys(window.HaloLauncherDemo.STATES)")) || [];
let launcherElements = 0;
for (const state of launcherStates) {
	await send("Page.navigate", { url: launcher + "?state=" + state });
	for (let i = 0; i < 100 && !(await evaluate("window.__ready === true")); i++) {
		await sleep(50);
	}
	await sleep(300);
	const found = JSON.parse(await evaluate(`JSON.stringify([...document.querySelectorAll(${JSON.stringify(CLICKABLE)})].filter((element) => element.getBoundingClientRect().width > 0 && getComputedStyle(element).visibility !== 'hidden' && !element.disabled).map((element) => [getComputedStyle(element).cursor, (element.className || element.tagName) + ' ' + element.textContent.trim().slice(0, 30)]))`));
	launcherElements += found.length;
	for (const [cursor, label] of found.filter(([cursor]) => cursor !== "pointer")) {
		failures.push("launcher " + state + " → clickable without pointer: " + label);
		console.log(("bar " + state).padEnd(16), "NO CURSOR", cursor, label);
	}
}
const preferences = pathToFileURL(join(root, "ui", "settings.html")).href;
await send("Page.navigate", { url: preferences + "?state=general" });
await sleep(800);
const preferenceStates = (await evaluate("Object.keys(window.HaloSettingsDemo.STATES)")) || [];
const READS = ["settings_info", "settings_schema", "voice_status", "update_status", "claude_status", "remote_health"];
const preferenceTargets = (reveal) => `JSON.stringify([...document.querySelectorAll('#prefs *')].filter((element) => {
	const style = getComputedStyle(element);
	const box = element.getBoundingClientRect();
	return style.cursor === 'pointer' && box.width > 0 && style.visibility !== 'hidden' && !element.disabled && !(element.parentElement && getComputedStyle(element.parentElement).cursor === 'pointer');
}).map((element, index) => { if (index === ${reveal}) { element.scrollIntoView({ block: 'center' }); } const box = element.getBoundingClientRect(); return { x: box.left + box.width / 2, y: box.top + box.height / 2, label: (element.id || element.className || element.tagName) + ' ' + element.textContent.trim().slice(0, 30) }; }))`;
const preferenceSignature = `JSON.stringify([document.getElementById('prefs').innerHTML, (window.__invokes || []).filter((entry) => !${JSON.stringify(READS)}.includes(entry.split(' ')[0])).length, document.activeElement && document.activeElement.id, document.querySelectorAll('.motion-shaking').length])`;
const loadPreferences = async (state) => {
	await send("Emulation.setDeviceMetricsOverride", { width: 1000, height: 720, deviceScaleFactor: 1, mobile: false });
	await send("Page.navigate", { url: preferences + "?state=" + state });
	for (let i = 0; i < 100 && !(await evaluate("window.__ready === true")); i++) {
		await sleep(50);
	}
	await sleep(250);
};
for (const state of preferenceStates) {
	await loadPreferences(state);
	const lookalikes = JSON.parse(await evaluate(`JSON.stringify([...document.querySelectorAll('#prefs button, #prefs select, #prefs [role=radio], #prefs [role=switch]')].filter((element) => !element.disabled && element.getBoundingClientRect().width > 0 && getComputedStyle(element).cursor !== 'pointer').map((element) => (element.id || element.className) + ' ' + element.textContent.trim().slice(0, 30)))`));
	for (const lookalike of lookalikes) {
		failures.push("settings " + state + " → clickable without pointer: " + lookalike);
		console.log(("settings " + state).padEnd(24), "NO CURSOR", lookalike);
	}
	const count = JSON.parse(await evaluate(preferenceTargets(-1))).length;
	for (let index = 0; index < count; index++) {
		await loadPreferences(state);
		const item = JSON.parse(await evaluate(preferenceTargets(index)))[index];
		if (!item) {
			continue;
		}
		const before = await evaluate(preferenceSignature);
		await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: item.x, y: item.y });
		await send("Input.dispatchMouseEvent", { type: "mousePressed", x: item.x, y: item.y, button: "left", clickCount: 1 });
		await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: item.x, y: item.y, button: "left", clickCount: 1 });
		await sleep(250);
		const after = await evaluate(preferenceSignature);
		clicks++;
		if (before === after) {
			failures.push("settings " + state + " → " + item.label);
		}
		console.log(("settings " + state).padEnd(24), before !== after ? "ok  " : "DEAD", item.label);
	}
}
console.log("[Claude Halo] clicks tested: " + clicks + ", bar elements checked: " + launcherElements + ", problems: " + failures.length);
if (failures.length) {
	process.exitCode = 1;
}
socket.close();
chrome.kill();
await sleep(500);
rmSync(profile, { recursive: true, force: true });
process.exit(failures.length ? 1 : 0);