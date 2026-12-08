import { spawn } from "node:child_process";
import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { tmpdir } from "node:os";

const root = resolve(process.argv[2] || ".");
const output = resolve(process.argv[3] || join(root, "captures"));
const mode = process.argv[4] || "stills";
const language = process.env.HALO_LANG ? "&lang=" + process.env.HALO_LANG : "";
const page = pathToFileURL(join(root, "ui", process.env.HALO_PAGE || "index.html")).href;
const profile = join(tmpdir(), "claude-halo-capture-" + process.pid);
const port = 9300 + (process.pid % 500);
const chrome = spawn("C:/Program Files/Google/Chrome/Application/chrome.exe", [
	"--headless=new", "--remote-debugging-port=" + port, "--user-data-dir=" + profile,
	"--hide-scrollbars", "--no-first-run", "--no-default-browser-check", "--allow-file-access-from-files", "about:blank"
], { windowsHide: true, stdio: "ignore" });

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
let target;
for (let i = 0; i < 75 && !target; i++) {
	await sleep(200);
	try {
		const list = await (await fetch("http://127.0.0.1:" + port + "/json")).json();
		target = list.find((entry) => entry.type === "page");
	} catch {
	}
}
const socket = new WebSocket(target.webSocketDebuggerUrl);
await new Promise((done) => socket.addEventListener("open", done));
let id = 0;
const pending = new Map();
const errors = [];
socket.addEventListener("message", (event) => {
	const message = JSON.parse(event.data);
	if (message.id && pending.has(message.id)) {
		pending.get(message.id)(message);
		pending.delete(message.id);
	}
	if (message.method === "Runtime.exceptionThrown") {
		errors.push(message.params.exceptionDetails.exception?.description || message.params.exceptionDetails.text);
	}
	if (message.method === "Runtime.consoleAPICalled" && message.params.type === "error") {
		errors.push(message.params.args.map((arg) => arg.value || arg.description).join(" "));
	}
});
const send = (method, params = {}) => new Promise((done) => {
	id++;
	pending.set(id, done);
	socket.send(JSON.stringify({ id, method, params }));
});
const evaluate = async (expression) => (await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true })).result?.result?.value;
const open = async (url, width, height, scale) => {
	await send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: scale, mobile: false });
	await send("Page.navigate", { url });
	for (let i = 0; i < 100 && !(await evaluate("window.__ready === true")); i++) {
		await sleep(50);
	}
	await sleep(100);
};
const shot = async (file) => {
	const result = await send("Page.captureScreenshot", { format: "png" });
	writeFileSync(file, Buffer.from(result.result.data, "base64"));
};

await send("Page.enable");
await send("Runtime.enable");
mkdirSync(output, { recursive: true });
if (mode === "stills") {
	const stills = (process.argv[5] || "hidden,idle,compact,multi,expanded,permission,ask,problem,done,game,long,long-permission,long-expanded").split(",");
	let index = 1;
	for (const state of stills) {
		const light = state.endsWith("@light");
		const name = state.replace("@light", "");
		await open(page + "?state=" + name + (light ? "&light&theme=light" : "") + language, 900, 640, Number(process.env.HALO_SCALE || 2));
		const file = String(index).padStart(2, "0") + "-" + name + (light ? "-clair" : "") + ".png";
		await shot(join(output, file));
		const info = await evaluate("JSON.stringify((window.HaloIsland || window.HaloLauncher).state())");
		console.log(file, info);
		index++;
	}
} else if (mode === "interact") {
	rmSync(join(output, "frames"), { recursive: true, force: true });
	mkdirSync(join(output, "frames"), { recursive: true });
	const geometry = [];
	let index = 0;
	const record = async (label, duration) => {
		const end = Date.now() + duration;
		while (Date.now() < end) {
			const before = await evaluate("JSON.stringify(window.HaloIsland.state())");
			const file = String(index).padStart(5, "0") + ".png";
			await shot(join(output, "frames", file));
			const after = await evaluate("JSON.stringify(window.HaloIsland.state())");
			geometry.push(Object.assign(JSON.parse(after), { file, label, settled: before === after, background: current, scale: currentScale }));
			index++;
		}
	};
	const center = async (selector) => JSON.parse(await evaluate("(() => { const element = document.querySelector(" + JSON.stringify(selector) + "); if (!element) { return 'null'; } const box = element.getBoundingClientRect(); return JSON.stringify({ x: box.left + box.width / 2, y: box.top + box.height / 2 }); })()"));
	const mouse = (type, point) => send("Input.dispatchMouseEvent", { type, x: point.x, y: point.y, button: type === "mouseMoved" ? "none" : "left", clickCount: type === "mouseMoved" ? 0 : 1 });
	const click = async (selector) => {
		const point = await center(selector);
		if (point) {
			await mouse("mouseMoved", point);
			await mouse("mousePressed", point);
			await mouse("mouseReleased", point);
		}
	};
	let current = "";
	let currentScale = 1;
	for (const scale of [1, 1.75]) {
		for (const background of ["#000000", "#1C1C1E", "#F2F2F2"]) {
			current = background;
			currentScale = scale;
			await open(page + "?state=compact" + language, 900, 640, scale);
			await evaluate("document.body.style.setProperty('--desktop', '" + background + "'); true");
			await record("compact", 300);
			const pill = await center("#island");
			await mouse("mouseMoved", pill);
			await record("hover", 900);
			await click("#island [data-toggle]");
			await record("pin", 1200);
			await mouse("mouseMoved", { x: 20, y: 600 });
			await record("leave", 1200);
		}
	}
	writeFileSync(join(output, "geometry.json"), JSON.stringify(geometry));
	console.log("frames", index);
} else if (mode === "bar-video") {
	const frames = join(output, "frames");
	rmSync(frames, { recursive: true, force: true });
	mkdirSync(frames, { recursive: true });
	await open(pathToFileURL(join(root, "ui", "launcher.html")).href + "?state=blank" + language, 900, 640, 1);
	let index = 0;
	const film = async (duration) => {
		const end = Date.now() + duration;
		while (Date.now() < end) {
			await shot(join(frames, String(index++).padStart(5, "0") + ".png"));
		}
	};
	const key = (key, ctrl) => evaluate("document.dispatchEvent(new KeyboardEvent('keydown', { key: '" + key + "', ctrlKey: " + Boolean(ctrl) + ", bubbles: true })); true");
	const typeText = async (text) => {
		for (const character of text) {
			await evaluate("(() => { const input = document.getElementById('query'); input.value += " + JSON.stringify(character) + "; input.dispatchEvent(new Event('input', { bubbles: true })); return true; })()");
			await film(70);
		}
	};
	await evaluate("window.HaloLauncher.load(window.HaloLauncherDemo.STATES.open.data); window.HaloLauncher.reveal(); true");
	await film(600);
	await key("ArrowDown");
	await film(250);
	await key("ArrowDown");
	await film(250);
	await key("k", true);
	await film(700);
	await key("Escape");
	await film(400);
	await typeText("undo the last commit");
	await film(500);
	await key("m", true);
	await film(700);
	await key("ArrowDown");
	await film(250);
	await key("ArrowRight");
	await film(250);
	await key("ArrowRight");
	await film(250);
	await key("Enter");
	await film(500);
	await evaluate("window.HaloLauncher.simulate('How do I undo the last commit without losing my changes?', window.HaloLauncherDemo.STATES.answered.answer.events, { model: 'opus', effort: 'high' }); true");
	await film(1400);
	await key("p", true);
	await film(900);
	await key("ArrowRight");
	await film(300);
	await key("r", true);
	await film(900);
	await evaluate("window.HaloLauncher.task('C:/Users/dev/git/api-server', 'acceptEdits', window.HaloLauncherDemo.STATES.task.task.permissions); true");
	await film(1200);
	const allow = JSON.parse(await evaluate("(() => { const box = document.querySelector('[data-decide=allow]').getBoundingClientRect(); return JSON.stringify({ x: box.left + box.width / 2, y: box.top + box.height / 2 }); })()"));
	await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: allow.x, y: allow.y });
	await film(300);
	await send("Input.dispatchMouseEvent", { type: "mousePressed", x: allow.x, y: allow.y, button: "left", clickCount: 1 });
	await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: allow.x, y: allow.y, button: "left", clickCount: 1 });
	await film(1200);
	await key("Escape");
	await film(700);
	console.log("frames", index);
} else if (mode === "confirm-video") {
	const frames = join(output, "frames");
	rmSync(frames, { recursive: true, force: true });
	mkdirSync(frames, { recursive: true });
	let index = 0;
	const film = async (duration) => {
		const end = Date.now() + duration;
		while (Date.now() < end) {
			await evaluate("window.HaloIsland.advance(" + (1 / 30) + ")");
			await shot(join(frames, String(index++).padStart(5, "0") + ".png"));
		}
	};
	const clickOn = async (selector) => {
		const point = JSON.parse(await evaluate("(() => { const box = document.querySelector(" + JSON.stringify(selector) + ").getBoundingClientRect(); return JSON.stringify({ x: box.left + box.width / 2, y: box.top + box.height / 2 }); })()"));
		await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: point.x, y: point.y });
		await film(200);
		await send("Input.dispatchMouseEvent", { type: "mousePressed", x: point.x, y: point.y, button: "left", clickCount: 1 });
		await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: point.x, y: point.y, button: "left", clickCount: 1 });
	};
	for (const [state, selector] of [["permission", "#island [data-action=allow]"], ["ask", "#island [data-option]"]]) {
		await open(page + "?state=" + state + "&nocaption" + language, 900, 420, 1);
		await evaluate("document.body.classList.add('demo'); true");
		await film(500);
		await clickOn(selector);
		if (state === "ask") {
			await film(300);
			await clickOn("#island [data-action=answer]");
		}
		await film(1300);
	}
	console.log("frames", index);
} else if (mode === "news-video") {
	const frames = join(output, "frames");
	rmSync(frames, { recursive: true, force: true });
	mkdirSync(frames, { recursive: true });
	let index = 0;
	const film = async (duration) => {
		const end = Date.now() + duration;
		while (Date.now() < end) {
			await evaluate("window.HaloIsland.advance(" + (1 / 30) + ")");
			await shot(join(frames, String(index++).padStart(5, "0") + ".png"));
		}
	};
	await open(page + "?state=news&nocaption" + language, 900, 420, 1);
	await evaluate("document.body.classList.add('demo'); window.HaloDemo.show(window.HaloIsland, 'hidden'); window.HaloIsland.settle(); true");
	await film(400);
	await evaluate("window.HaloDemo.show(window.HaloIsland, 'news'); true");
	await film(2200);
	const point = JSON.parse(await evaluate("(() => { const box = document.querySelector('#island [data-action=newsDone]').getBoundingClientRect(); return JSON.stringify({ x: box.left + box.width / 2, y: box.top + box.height / 2 }); })()"));
	await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: point.x, y: point.y });
	await film(300);
	await send("Input.dispatchMouseEvent", { type: "mousePressed", x: point.x, y: point.y, button: "left", clickCount: 1 });
	await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: point.x, y: point.y, button: "left", clickCount: 1 });
	await film(400);
	await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: 450, y: 400 });
	await film(1500);
	console.log("frames", index);
} else if (mode === "quota-video") {
	const frames = join(output, "frames");
	rmSync(frames, { recursive: true, force: true });
	mkdirSync(frames, { recursive: true });
	let index = 0;
	const film = async (duration) => {
		const end = Date.now() + duration;
		while (Date.now() < end) {
			await evaluate("window.HaloIsland.advance(" + (1 / 30) + ")");
			await shot(join(frames, String(index++).padStart(5, "0") + ".png"));
		}
	};
	await open(page + "?state=compact&nocaption" + language, 900, 420, 1);
	await evaluate("document.body.classList.add('demo'); window.HaloDemo.show(window.HaloIsland, 'compact'); window.HaloIsland.settle(); true");
	await film(800);
	await evaluate("window.HaloDemo.show(window.HaloIsland, 'limit-warning'); true");
	await film(8000);
	await evaluate("window.HaloDemo.show(window.HaloIsland, 'limit-notice'); true");
	await film(1600);
	const point = JSON.parse(await evaluate("(() => { const box = document.querySelector('#island .alert').getBoundingClientRect(); return JSON.stringify({ x: box.left + 40, y: box.top + box.height / 2 }); })()"));
	await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: point.x, y: point.y });
	await send("Input.dispatchMouseEvent", { type: "mousePressed", x: point.x, y: point.y, button: "left", clickCount: 1 });
	await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: point.x, y: point.y, button: "left", clickCount: 1 });
	await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: 450, y: 400 });
	await film(2000);
	console.log("frames", index);
} else if (mode === "hover-video") {
	const frames = join(output, "frames");
	rmSync(frames, { recursive: true, force: true });
	mkdirSync(frames, { recursive: true });
	await open(pathToFileURL(join(root, "ui", "launcher.html")).href + "?state=blank" + language, 900, 640, 1);
	let index = 0;
	const film = async (duration) => {
		const end = Date.now() + duration;
		while (Date.now() < end) {
			await shot(join(frames, String(index++).padStart(5, "0") + ".png"));
		}
	};
	await evaluate("window.HaloLauncher.load(window.HaloLauncherDemo.STATES.open.data); window.HaloLauncher.reveal(); true");
	await film(700);
	const rows = JSON.parse(await evaluate("JSON.stringify([...document.querySelectorAll('.content .list > .row[data-index]')].map((row) => { const box = row.getBoundingClientRect(); return { x: box.left + box.width / 2, y: box.top + box.height / 2 }; }))"));
	for (const row of rows.slice(0, 6).concat(rows.slice(0, 3).reverse())) {
		await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: row.x, y: row.y });
		await film(350);
	}
	await evaluate("document.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true })); true");
	await film(400);
	await evaluate("document.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true })); true");
	await film(600);
	console.log("frames", index);
} else if (mode === "image-video") {
	const frames = join(output, "frames");
	rmSync(frames, { recursive: true, force: true });
	mkdirSync(frames, { recursive: true });
	await open(pathToFileURL(join(root, "ui", "launcher.html")).href + "?state=blank" + language, 900, 640, 1);
	let index = 0;
	const film = async (duration) => {
		const end = Date.now() + duration;
		while (Date.now() < end) {
			await shot(join(frames, String(index++).padStart(5, "0") + ".png"));
		}
	};
	const center = async (selector) => JSON.parse(await evaluate("(() => { const box = [...document.querySelectorAll('" + selector + "')].pop().getBoundingClientRect(); return JSON.stringify({ x: box.left + box.width / 2, y: box.top + box.height / 2 }); })()"));
	await evaluate("window.placeholderFile = (width, height) => new Promise((resolve) => { const canvas = document.createElement('canvas'); canvas.width = width; canvas.height = height; const context = canvas.getContext('2d'); context.fillStyle = '#DDDDDD'; context.fillRect(0, 0, width, height); context.fillStyle = '#999999'; context.font = '600 ' + Math.round(Math.min(width, height) / 8) + 'px sans-serif'; context.textAlign = 'center'; context.textBaseline = 'middle'; context.fillText(width + ' × ' + height, width / 2, height / 2); canvas.toBlob((blob) => resolve(new File([blob], 'capture.png', { type: 'image/png' })), 'image/png'); }); true");
	await evaluate("window.HaloLauncher.load(window.HaloLauncherDemo.STATES.open.data); window.HaloLauncher.reveal(); true");
	await film(700);
	await evaluate("window.placeholderFile(1280, 800).then((file) => { const transfer = new DataTransfer(); transfer.items.add(file); document.getElementById('query').dispatchEvent(new ClipboardEvent('paste', { clipboardData: transfer, bubbles: true, cancelable: true })); return true; })");
	await film(700);
	await evaluate("window.placeholderFile(600, 900).then((file) => { const transfer = new DataTransfer(); transfer.items.add(file); document.getElementById('bar').dispatchEvent(new DragEvent('drop', { dataTransfer: transfer, bubbles: true, cancelable: true })); return true; })");
	await film(700);
	for (const word of "why is the header misaligned here".split(" ")) {
		await evaluate("(() => { const input = document.getElementById('query'); input.value = (input.value + ' ' + " + JSON.stringify(word) + ").trim(); input.dispatchEvent(new Event('input', { bubbles: true })); return true; })()");
		await film(120);
	}
	await film(300);
	const thumb = await center(".thumb");
	await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: thumb.x, y: thumb.y });
	await film(1400);
	await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: 450, y: 600 });
	await film(500);
	await evaluate("window.HaloLauncher.simulate('Why is the header misaligned here?', [{ kind: 'init', model: 'claude-opus-5-5' }, { kind: 'text', text: 'The logo has a fixed height of 40 px while the menu grows with the font size, so their centers drift apart at 150 %.' }, { kind: 'result', error: false }]); true");
	await film(1800);
	console.log("frames", index);
} else if (mode === "plugin-video") {
	const frames = join(output, "frames");
	rmSync(frames, { recursive: true, force: true });
	mkdirSync(frames, { recursive: true });
	await open(pathToFileURL(join(root, "ui", "launcher.html")).href + "?state=blank" + language, 900, 640, 1);
	let index = 0;
	const film = async (duration) => {
		const end = Date.now() + duration;
		while (Date.now() < end) {
			await shot(join(frames, String(index++).padStart(5, "0") + ".png"));
		}
	};
	const key = (key, extra) => evaluate("document.dispatchEvent(new KeyboardEvent('keydown', Object.assign({ key: '" + key + "', bubbles: true }, " + JSON.stringify(extra || {}) + "))); true");
	const typeInto = async (selector, text) => {
		for (const character of text) {
			await evaluate("(() => { const input = document.querySelector(" + JSON.stringify(selector) + "); input.value += " + JSON.stringify(character) + "; input.dispatchEvent(new Event('input', { bubbles: true })); return true; })()");
			await film(80);
		}
	};
	await evaluate("window.HaloLauncher.load(window.HaloLauncherDemo.STATES.open.data).then(() => window.HaloLauncher.reveal()); true");
	await film(600);
	await typeInto("#query", ">");
	await film(500);
	await key("ArrowDown");
	await film(300);
	for (let step = 0; step < 3; step++) {
		await key("ArrowDown");
		await film(250);
	}
	await key("Enter");
	await film(500);
	await typeInto(".plugin-form .field.active .field-input", "api");
	await film(400);
	await key("ArrowDown");
	await film(300);
	await key("ArrowDown");
	await film(300);
	await key("Enter");
	await film(500);
	await key("ArrowRight");
	await film(300);
	await key("Enter");
	await film(400);
	await key("Enter");
	await film(1200);
	await key("Enter");
	await film(1400);
	await key("ArrowDown");
	await film(250);
	await key("Enter");
	await film(500);
	await typeInto(".plugin-form .field.active .field-input", "auth");
	await film(300);
	await key("Enter");
	await film(1200);
	await typeInto("#plugin-phrase", "auth");
	await film(600);
	await key("Enter");
	await film(1400);
	await key("Escape");
	await film(400);
	await typeInto("#query", "doc data");
	await film(1200);
	await key("ArrowDown");
	await film(800);
	console.log("frames", index);
} else if (mode === "view-video") {
	const frames = join(output, "frames");
	rmSync(frames, { recursive: true, force: true });
	mkdirSync(frames, { recursive: true });
	await open(pathToFileURL(join(root, "ui", "launcher.html")).href + "?state=blank" + language, 900, 640, 1);
	let index = 0;
	const film = async (duration) => {
		const end = Date.now() + duration;
		while (Date.now() < end) {
			await shot(join(frames, String(index++).padStart(5, "0") + ".png"));
		}
	};
	const key = (key, extra) => evaluate("document.dispatchEvent(new KeyboardEvent('keydown', Object.assign({ key: '" + key + "', bubbles: true }, " + JSON.stringify(extra || {}) + "))); true");
	const typeInto = async (selector, text) => {
		for (const character of text) {
			await evaluate("(() => { const input = document.querySelector(" + JSON.stringify(selector) + "); input.value += " + JSON.stringify(character) + "; input.dispatchEvent(new Event('input', { bubbles: true })); return true; })()");
			await film(80);
		}
	};
	const update = (view, change) => evaluate("(() => { const opened = JSON.parse(JSON.stringify(window.HaloLauncherDemo.call('plugin_view_open', { view: " + JSON.stringify(view) + " }))); const content = opened.content; (" + change + ")(content); window.HaloLauncher.receiveView({ plugin: 'dev.example.deploy', view: " + JSON.stringify(view) + ", content, closed: false }); return true; })()");
	await evaluate("window.HaloLauncher.load(window.HaloLauncherDemo.STATES.open.data).then(() => window.HaloLauncher.reveal()); true");
	await film(600);
	const words = process.env.HALO_LANG === "fr" ? { releases: "versions", log: "journal", schedule: "planif" } : { releases: "releases", log: "deployment log", schedule: "schedule" };
	await typeInto("#query", ">services");
	await film(500);
	await key("Enter");
	await film(900);
	await key("ArrowDown");
	await film(300);
	await key("ArrowDown");
	await film(500);
	await update("services", "(content) => { content.rows[4].cells.state = { text: { key: 'view.ok' }, tone: 'success', icon: 'check' }; content.rows[4].cells.load = { text: '12 %' }; content.updatedAt = Date.UTC(2026, 11, 7, 16, 36, 0); }");
	await film(900);
	await typeInto("#query", "api");
	await film(700);
	await key("Escape");
	await film(400);
	await key("k", { ctrlKey: true });
	await film(800);
	await key("Escape");
	await film(300);
	await key("Enter");
	await film(900);
	await typeInto("#plugin-phrase", "restart");
	await film(500);
	await key("Enter");
	await film(1400);
	await key("Escape");
	await film(500);
	await typeInto("#query", words.releases);
	await film(400);
	await key("Enter");
	await film(900);
	await key("ArrowDown");
	await film(700);
	await key("Escape");
	await film(300);
	await typeInto("#query", words.log);
	await film(300);
	await key("Enter");
	await film(800);
	for (const [time, text] of [["02:06:41", "backup of db-primary done"], ["02:06:44", "cache-02 flushed"]]) {
		await update("deploy-log", "(content) => { content.lines[5].icon = 'check'; content.lines[5].tone = 'success'; content.lines.push({ at: Date.UTC(2026, 11, 7, " + time.split(":").map(Number).join(", ") + ") + new Date().getTimezoneOffset() * 60000, icon: 'check', tone: 'success', text: " + JSON.stringify(text) + " }); }");
		await film(700);
	}
	await key("Escape");
	await film(300);
	await typeInto("#query", words.schedule);
	await film(300);
	await key("Enter");
	await film(800);
	await key("Tab");
	await film(300);
	await key("ArrowLeft");
	await film(500);
	await key("Enter", { ctrlKey: true });
	await film(1000);
	await key("Enter");
	await film(1400);
	console.log("frames", index);
} else if (mode === "remote-video") {
	const frames = join(output, "frames");
	rmSync(frames, { recursive: true, force: true });
	mkdirSync(frames, { recursive: true });
	let index = 0;
	const film = async (duration) => {
		const end = Date.now() + duration;
		while (Date.now() < end) {
			await evaluate("window.HaloIsland.advance(" + (1 / 30) + ")");
			await shot(join(frames, String(index++).padStart(5, "0") + ".png"));
		}
	};
	const clickOn = async (selector) => {
		const point = JSON.parse(await evaluate("(() => { const box = document.querySelector(" + JSON.stringify(selector) + ").getBoundingClientRect(); return JSON.stringify({ x: box.left + box.width / 2, y: box.top + box.height / 2 }); })()"));
		await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: point.x, y: point.y });
		await film(300);
		await send("Input.dispatchMouseEvent", { type: "mousePressed", x: point.x, y: point.y, button: "left", clickCount: 1 });
		await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: point.x, y: point.y, button: "left", clickCount: 1 });
	};
	await open(page + "?state=remote-flow&nocaption" + language, 900, 420, 1);
	await evaluate("document.body.classList.add('demo'); true");
	await film(700);
	await clickOn("[data-remote=b]");
	await film(1400);
	await clickOn("[data-remote=b]");
	await film(2200);
	await evaluate("window.HaloIsland.remoteEvent({ sessionId: 'b', enabled: true, state: 'done', reason: null }); true");
	await film(1600);
	await evaluate("(() => { const payload = JSON.parse(JSON.stringify(window.HaloDemo.STATES['remote-flow'].payload)); payload.snapshot.sessions[1].remote = true; window.HaloIsland.update(payload); return true; })()");
	await film(1600);
	console.log("frames", index);
} else if (mode === "voice-video") {
	const frames = join(output, "frames");
	rmSync(frames, { recursive: true, force: true });
	mkdirSync(frames, { recursive: true });
	let index = 0;
	const words = "Ajoute un test pour le cas où la liste est vide puis lance la suite".split(" ");
	await open(page + "?state=idle&nocaption" + language, 900, 200, 1);
	await evaluate("document.body.classList.add('demo'); true");
	const frame = async () => {
		await evaluate("window.HaloIsland.advance(" + (1 / 30) + ")");
		await shot(join(frames, String(index++).padStart(5, "0") + ".png"));
	};
	for (let step = 0; step < 15; step++) {
		await frame();
	}
	const levels = [];
	for (let step = 0; step < 150; step++) {
		levels.push(Math.max(0.05, Math.abs(Math.sin(step / 3) * Math.sin(step / 11)) * (step < 8 ? step / 8 : 1)));
		const shown = levels.slice(-28);
		const text = words.slice(0, Math.floor(step / 10)).join(" ");
		await evaluate("window.HaloIsland.voiceEvent(" + JSON.stringify({ state: "listening", levels: new Array(28 - shown.length).fill(0).concat(shown), text, reason: null }) + "); true");
		await frame();
	}
	await evaluate("window.HaloIsland.voiceEvent(" + JSON.stringify({ state: "transcribing", levels: levels.slice(-28), text: words.join(" "), reason: null }) + "); true");
	for (let step = 0; step < 20; step++) {
		await frame();
	}
	if (process.env.HALO_VOICE_TARGET === "terminal") {
		await evaluate("window.HaloIsland.voiceEvent(" + JSON.stringify({ state: "transcribing", target: "terminal", levels: [], text: words.join(" "), reason: "correcting" }) + "); true");
		for (let step = 0; step < 35; step++) {
			await frame();
		}
	}
	if (process.env.HALO_VOICE_SEND) {
		await evaluate("window.HaloIsland.voiceEvent(" + JSON.stringify({ state: "confirm", target: "terminal", levels: [], raw: "ajoute un test pour le cas où la liste est vide puis lance la suite", text: "Ajoute un test pour le cas où la liste est vide, puis lance la suite.", reason: null }) + "); true");
		for (let step = 0; step < 50; step++) {
			await frame();
		}
		const point = JSON.parse(await evaluate("(() => { const box = document.querySelector('[data-voice-send=corrected]').getBoundingClientRect(); return JSON.stringify({ x: box.left + box.width / 2, y: box.top + box.height / 2 }); })()"));
		await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: point.x, y: point.y });
		for (let step = 0; step < 8; step++) {
			await frame();
		}
		await send("Input.dispatchMouseEvent", { type: "mousePressed", x: point.x, y: point.y, button: "left", clickCount: 1 });
		await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: point.x, y: point.y, button: "left", clickCount: 1 });
		for (let step = 0; step < 12; step++) {
			await frame();
		}
	}
	await evaluate("window.HaloIsland.voiceEvent(" + JSON.stringify({ state: "done", levels: [], text: "Ajoute un test pour le cas où la liste est vide, puis lance la suite.", reason: process.env.HALO_VOICE_SEND ? "sent" : process.env.HALO_VOICE_TARGET === "terminal" ? "inserted" : null }) + "); true");
	for (let step = 0; step < 75; step++) {
		await frame();
	}
	console.log("frames", index);
} else if (mode === "bar-voice-video") {
	const frames = join(output, "frames");
	rmSync(frames, { recursive: true, force: true });
	mkdirSync(frames, { recursive: true });
	await open(pathToFileURL(join(root, "ui", "launcher.html")).href + "?state=blank" + language, 900, 420, 1);
	let index = 0;
	const film = async (duration) => {
		const end = Date.now() + duration;
		while (Date.now() < end) {
			await shot(join(frames, String(index++).padStart(5, "0") + ".png"));
		}
	};
	const typeText = async (text) => {
		for (const character of text) {
			await evaluate("(() => { const input = document.getElementById('query'); const at = input.selectionStart; input.value = input.value.slice(0, at) + " + JSON.stringify(character) + " + input.value.slice(at); input.setSelectionRange(at + 1, at + 1); input.dispatchEvent(new Event('input', { bubbles: true })); return true; })()");
			await film(60);
		}
	};
	const say = (update) => evaluate("window.HaloLauncher.voice(" + JSON.stringify(update) + "); true");
	await evaluate("window.HaloLauncher.load(window.HaloLauncherDemo.STATES.open.data); window.HaloLauncher.reveal(); true");
	await film(500);
	await typeText("Dans le dossier web, ");
	await film(300);
	const words = "ajoute un test pour le cas où la liste est vide".split(" ");
	for (let step = 0; step < 60; step++) {
		const levels = Array.from({ length: 28 }, (_, bar) => Math.abs(Math.sin((step + bar) / 3)) * 0.8);
		await say({ state: "listening", levels, text: words.slice(0, Math.floor(step / 6)).join(" ") });
		if (step === 30) {
			await evaluate("(() => { const input = document.getElementById('query'); input.setSelectionRange(input.value.length, input.value.length); return true; })()");
			await typeText(" (urgent)");
		}
		await film(50);
	}
	await say({ state: "transcribing", levels: [], text: words.join(" ") });
	await film(500);
	await say({ state: "done", levels: [], text: "Ajoute un test pour le cas où la liste est vide." });
	await film(1500);
	await evaluate("document.dispatchEvent(new KeyboardEvent('keydown', { key: 'z', ctrlKey: true, bubbles: true })); true");
	await film(1200);
	console.log("frames", index);
} else if (mode === "correction-video") {
	const frames = join(output, "frames");
	rmSync(frames, { recursive: true, force: true });
	mkdirSync(frames, { recursive: true });
	await open(pathToFileURL(join(root, "ui", "launcher.html")).href + "?state=blank" + language, 900, 420, 1);
	let index = 0;
	const film = async (duration) => {
		const end = Date.now() + duration;
		while (Date.now() < end) {
			await shot(join(frames, String(index++).padStart(5, "0") + ".png"));
		}
	};
	const say = (update) => evaluate("window.HaloLauncher.voice(" + JSON.stringify(update) + "); true");
	const raw = "installe express avec p n p m dans le dossier web";
	await evaluate("window.HaloLauncher.load(window.HaloLauncherDemo.STATES.open.data); window.HaloLauncher.reveal(); true");
	await film(500);
	const words = raw.split(" ");
	for (let step = 0; step < 50; step++) {
		await say({ state: "listening", levels: Array.from({ length: 28 }, (_, bar) => Math.abs(Math.sin((step + bar) / 3)) * 0.8), text: words.slice(0, Math.floor(step / 5)).join(" ") });
		await film(50);
	}
	await say({ state: "done", levels: [], text: raw });
	await film(900);
	await evaluate("window.HaloLauncher.correction(" + JSON.stringify(raw) + ", 'Installe express avec pnpm dans le dossier web.', false); true");
	await film(2200);
	await evaluate("document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })); true");
	await film(1500);
	console.log("frames", index);
} else if (mode === "read-video") {
	const frames = join(output, "frames");
	rmSync(frames, { recursive: true, force: true });
	mkdirSync(frames, { recursive: true });
	let index = 0;
	await open(page + "?state=idle&nocaption" + language, 900, 260, 1);
	await evaluate("document.body.classList.add('demo'); true");
	const frame = async () => {
		await evaluate("window.HaloIsland.advance(" + (1 / 30) + ")");
		await shot(join(frames, String(index++).padStart(5, "0") + ".png"));
	};
	const read = (update) => evaluate("window.HaloIsland.readEvent(" + JSON.stringify(Object.assign({ text: "", seconds: 0, reason: null }, update)) + "); true");
	const clickOn = async (selector) => {
		const point = JSON.parse(await evaluate("(() => { const box = document.querySelector(" + JSON.stringify(selector) + ").getBoundingClientRect(); return JSON.stringify({ x: box.left + box.width / 2, y: box.top + box.height / 2 }); })()"));
		await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: point.x, y: point.y });
		for (let step = 0; step < 8; step++) {
			await frame();
		}
		await send("Input.dispatchMouseEvent", { type: "mousePressed", x: point.x, y: point.y, button: "left", clickCount: 1 });
		await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: point.x, y: point.y, button: "left", clickCount: 1 });
	};
	for (let step = 0; step < 12; step++) {
		await frame();
	}
	await read({ state: "offer", seconds: 260 });
	for (let step = 0; step < 40; step++) {
		await frame();
	}
	await clickOn("[data-read-choice=summary]");
	for (let step = 0; step < 12; step++) {
		await frame();
	}
	await read({ state: "summarizing" });
	for (let step = 0; step < 30; step++) {
		await frame();
	}
	for (const sentence of ["Le test échouait parce que la migration 42 avait été supprimée.", "Je l'ai restaurée et ajouté un test sur la liste vide.", "La suite complète passe, la CI est verte."]) {
		await read({ state: "reading", text: sentence, seconds: 20 });
		for (let step = 0; step < 45; step++) {
			await frame();
		}
	}
	await read({ state: "done" });
	for (let step = 0; step < 45; step++) {
		await frame();
	}
	console.log("frames", index);
} else if (mode === "settings-stills") {
	const settings = pathToFileURL(join(root, "ui", "settings.html")).href;
	const theme = process.env.HALO_THEME ? "&theme=" + process.env.HALO_THEME : "";
	await open(settings + "?state=general", 1000, 720, 1);
	const names = process.argv[5] ? process.argv[5].split(",") : await evaluate("Object.keys(window.HaloSettingsDemo.STATES)");
	for (const name of names) {
		await open(settings + "?state=" + name + theme + language, 1000, 720, Number(process.env.HALO_SCALE || 1));
		await sleep(250);
		await shot(join(output, name + ".png"));
	}
} else if (mode === "settings-video" || mode === "plugins-video") {
	const frames = join(output, "frames");
	rmSync(frames, { recursive: true, force: true });
	mkdirSync(frames, { recursive: true });
	const settings = pathToFileURL(join(root, "ui", "settings.html")).href;
	const theme = process.env.HALO_THEME ? "&theme=" + process.env.HALO_THEME : "";
	await send("Emulation.setFocusEmulationEnabled", { enabled: true });
	await open(settings + "?state=" + (mode === "plugins-video" ? "plugins-update" : "general") + theme + language, 1000, 720, Number(process.env.HALO_SCALE || 1));
	let index = 0;
	const started = Date.now();
	const film = async (duration) => {
		const end = Date.now() + duration;
		while (Date.now() < end) {
			await shot(join(frames, String(index++).padStart(5, "0") + ".png"));
		}
	};
	const point = async (selector) => JSON.parse(await evaluate("(() => { const element = document.querySelector(" + JSON.stringify(selector) + "); element.scrollIntoView({ block: 'nearest' }); const box = element.getBoundingClientRect(); return JSON.stringify({ x: box.left + box.width / 2, y: box.top + box.height / 2 }); })()"));
	const hover = async (selector, duration) => {
		const at = await point(selector);
		await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: at.x, y: at.y });
		await film(duration);
		return at;
	};
	const clickOn = async (selector, duration) => {
		const at = await hover(selector, 250);
		await send("Input.dispatchMouseEvent", { type: "mousePressed", x: at.x, y: at.y, button: "left", clickCount: 1 });
		await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: at.x, y: at.y, button: "left", clickCount: 1 });
		await film(duration);
	};
	const press = async (key, code, modifiers, keyCode, duration) => {
		await send("Input.dispatchKeyEvent", { type: "keyDown", key, code, modifiers, windowsVirtualKeyCode: keyCode });
		await send("Input.dispatchKeyEvent", { type: "keyUp", key, code, modifiers, windowsVirtualKeyCode: keyCode });
		await film(duration);
	};
	const type = async (text) => {
		for (const character of text) {
			await send("Input.insertText", { text: character });
			await film(70);
		}
	};
	const english = process.env.HALO_LANG === "en";
	if (mode === "plugins-video") {
		const id = (prefix, name) => "[id=\"" + prefix + name + "\"]";
		await film(1400);
		await clickOn(id("u-plugin-", "dev.example.builds"), 1300);
		await clickOn(id("l-plugin-", "dev.example.builds"), 1600);
		await clickOn(id("o-plugin-", "dev.example.builds"), 700);
		await clickOn(id("o-plugin-", "dev.example.metrics"), 900);
		await clickOn(id("x-plugin-", "dev.example.metrics"), 900);
		await clickOn(id("x-plugin-", "dev.example.metrics"), 1200);
		await clickOn(id("i-official-", "dev.example.deploy"), 1700);
		await clickOn(id("ic-official-", "dev.example.deploy"), 1500);
		await clickOn("#c-pluginUpdates", 1400);
		await clickOn("#c-registryUrl", 200);
		await type("https://plugins.example.org/index.json");
		await clickOn("#c-registryKey", 200);
		await type("RWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3");
		await clickOn("#c-registryAdd", 1400);
		await clickOn("#c-pluginDeveloper", 900);
		await clickOn("#c-pluginFolder", 200);
		await type(english ? "C:\\code\\my-plugin" : "C:\\code\\mon-plugin");
		await clickOn("#c-pluginFolderLoad", 1800);
	} else {
		await film(900);
		await press("f", "KeyF", 2, 70, 300);
		await type(english ? "shortcut" : "raccourci");
		await film(1400);
		await press("Escape", "Escape", 0, 27, 600);
		await clickOn("#n-appearance", 900);
		for (const swatch of [1, 2, 4, 5]) {
			await hover("#c-accent-" + swatch, 450);
		}
		await clickOn("#c-accent-2", 700);
		await clickOn("#c-theme-2", 900);
		await clickOn("#c-barBackground-1", 900);
		await clickOn("#c-compactMode-0", 900);
		await clickOn("#n-shortcuts", 800);
		await clickOn("#c-dictateShortcut", 600);
		await press("Control", "ControlLeft", 2, 17, 150);
		await press("l", "KeyL", 3, 76, 1500);
		await clickOn("#c-dictateShortcut", 500);
		await press("k", "KeyK", 3, 75, 1300);
		await clickOn("#r-dictateShortcut", 900);
		await clickOn("#n-voice", 600);
		await clickOn("#c-voiceVocabulary", 200);
		await type("Tauri");
		await press("Enter", "Enter", 0, 13, 900);
		await clickOn("#reset-all", 900);
		await clickOn("#reset-all", 1600);
	}
	const seconds = (Date.now() - started) / 1000;
	writeFileSync(join(output, "fps.txt"), String(Math.round(index / seconds)));
	console.log("frames", index, "fps", Math.round(index / seconds));
} else if (mode === "install-video") {
	const frames = join(output, "frames");
	rmSync(frames, { recursive: true, force: true });
	mkdirSync(frames, { recursive: true });
	let index = 0;
	const missing = [{ id: "runtime", installed: false, size: 20494724, installing: false }, { id: "parakeet-v3", installed: false, size: 487211443, installing: false }, { id: "piper-fr", installed: false, size: 20914888, installing: false }, { id: "kokoro-en", installed: false, size: 103248205, installing: false }, { id: "whisper-turbo", installed: false, size: 1036613791, installing: false }];
	await open(page + "?state=settings&nocaption" + language, 900, 640, 1);
	await evaluate("window.HaloIsland.setVoiceStatus(" + JSON.stringify(missing) + "); true");
	await evaluate("new Promise((done) => setTimeout(done, 700))");
	await evaluate("(() => { const body = document.querySelector('.settings-body'); const rows = [...body.querySelectorAll('.prop')]; const engine = rows.findIndex((entry) => entry.querySelector('[data-setting=voiceEngine]')); body.scrollTop += rows[engine - 1].getBoundingClientRect().top - body.getBoundingClientRect().top - 8; return true; })()");
	const frame = async () => {
		await evaluate("window.HaloIsland.advance(" + (1 / 30) + ")");
		await shot(join(frames, String(index++).padStart(5, "0") + ".png"));
	};
	for (let step = 0; step < 20; step++) {
		await frame();
	}
	const point = JSON.parse(await evaluate("(() => { const box = document.querySelector('[data-voice-install]').getBoundingClientRect(); return JSON.stringify({ x: box.left + box.width / 2, y: box.top + box.height / 2 }); })()"));
	await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: point.x, y: point.y });
	for (let step = 0; step < 10; step++) {
		await frame();
	}
	await send("Input.dispatchMouseEvent", { type: "mousePressed", x: point.x, y: point.y, button: "left", clickCount: 1 });
	await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: point.x, y: point.y, button: "left", clickCount: 1 });
	await evaluate("window.HaloIsland.setVoiceStatus(" + JSON.stringify(missing.map((component) => Object.assign({}, component, { installing: component.id !== "whisper-turbo" }))) + "); true");
	const total = 631869260;
	for (let step = 0; step <= 60; step++) {
		await evaluate("window.HaloIsland.installEvent(" + JSON.stringify({ id: "parakeet-v3", received: Math.round(total * step / 60), total, state: "downloading" }) + "); true");
		await frame();
	}
	await evaluate("window.HaloIsland.installEvent({ id: 'kokoro-en', received: 1, total: 1, state: 'extracting' }); true");
	for (let step = 0; step < 20; step++) {
		await frame();
	}
	await evaluate("window.HaloIsland.setVoiceStatus(" + JSON.stringify(missing.map((component) => Object.assign({}, component, { installed: component.id !== "whisper-turbo" }))) + "); true");
	for (let step = 0; step < 45; step++) {
		await frame();
	}
	console.log("frames", index);
} else if (mode === "calm") {
	const frames = join(output, "frames");
	rmSync(frames, { recursive: true, force: true });
	mkdirSync(frames, { recursive: true });
	await open(page + "?state=compact&compact=hidden&nocaption&capture" + language, 900, 400, 1);
	const timeline = [];
	let index = 0;
	let clock = 0;
	const watch = async (label, duration) => {
		for (let elapsed = 0; elapsed < duration; elapsed += 1000 / 30) {
			await evaluate("window.HaloIsland.advance(" + (1 / 30) + ")");
			clock += 1000 / 30;
			const state = JSON.parse(await evaluate("JSON.stringify(window.HaloIsland.state())"));
			timeline.push({ label, at: clock, mode: state.mode, presence: state.presence });
			await shot(join(frames, String(index++).padStart(5, "0") + ".png"));
		}
	};
	const push = (expression, added) => evaluate("(() => { const payload = JSON.parse(JSON.stringify(window.HaloDemo.STATES." + expression + ".payload)); payload.snapshot.sessions[0].activeAgents += " + added + "; window.HaloIsland.update(payload); return true; })()");
	await push("compact", 1);
	await watch("calm", 7000);
	await push("compact", 2);
	await watch("change", 7000);
	await evaluate("window.HaloIsland.update(window.HaloDemo.STATES.permission.payload); true");
	await watch("blocking", 7000);
	writeFileSync(join(output, "timeline.json"), JSON.stringify(timeline));
	const modes = (label, from, to) => timeline.filter((entry) => entry.label === label).filter((entry, position, list) => entry.at - list[0].at >= from && entry.at - list[0].at <= to).map((entry) => entry.mode);
	const checks = {
		shownFirst: modes("calm", 0, 3000).every((name) => name === "compact"),
		hiddenWhenCalm: modes("calm", 6200, 7000).every((name) => name === "hidden"),
		backOnChange: modes("change", 300, 3000).every((name) => name === "compact"),
		hiddenAgain: modes("change", 6200, 7000).every((name) => name === "hidden"),
		blockingStays: modes("blocking", 300, 7000).every((name) => name === "permission")
	};
	console.log("[Claude Halo] hidden when calm " + JSON.stringify(checks));
	if (Object.values(checks).some((value) => !value)) {
		process.exitCode = 1;
	}
} else if (mode === "phase") {
	await open(page + "?state=tree" + language, 900, 900, 1);
	const result = await evaluate(`new Promise((done) => {
		const base = window.HaloDemo.STATES.tree.payload;
		let samples = 0;
		let jumps = 0;
		let spinners = 0;
		let updates = 0;
		const started = performance.now();
		const timer = setInterval(() => {
			updates++;
			const payload = JSON.parse(JSON.stringify(base));
			payload.snapshot.sessions.forEach((session) => session.agents.forEach((agent, index) => { agent.tool = "Bash · step " + updates + "." + index; }));
			window.HaloIsland.update(payload);
		}, 200);
		const sample = () => {
			const now = document.timeline.currentTime;
			const step = Math.floor((now % 800) / 100);
			const edge = (now % 100) < 6 || (now % 100) > 94;
			for (const spinner of document.querySelectorAll("#island .spin")) {
				const matrix = new DOMMatrix(getComputedStyle(spinner).transform);
				const angle = (Math.round(Math.atan2(matrix.b, matrix.a) * 180 / Math.PI / 45) * 45 + 360) % 360;
				spinners++;
				if (!edge && angle !== step * 45) {
					jumps++;
				}
			}
			samples++;
			if (now - started < 10000) {
				requestAnimationFrame(sample);
			} else {
				clearInterval(timer);
				done(JSON.stringify({ samples, spinners, updates, jumps }));
			}
		};
		requestAnimationFrame(sample);
	})`);
	console.log("[Claude Halo] spinner phase " + result);
	if (JSON.parse(result).jumps > 0) {
		process.exitCode = 1;
	}
} else {
	const frames = join(output, "frames");
	rmSync(frames, { recursive: true, force: true });
	mkdirSync(frames, { recursive: true });
	const scale = Number(process.env.HALO_SCALE || 1);
	await open(page + "?capture" + language, 960, 600, scale);
	const end = await evaluate("window.__end");
	const fps = 30;
	const geometry = [];
	for (let frame = 0; frame < end * fps; frame++) {
		await evaluate("window.__advance(" + (1 / fps) + ")");
		geometry.push(Object.assign(JSON.parse(await evaluate("JSON.stringify(window.HaloIsland.state())")), { scale }));
		await shot(join(frames, String(frame).padStart(5, "0") + ".png"));
	}
	writeFileSync(join(output, "geometry.json"), JSON.stringify(geometry));
	console.log("frames", Math.round(end * fps));
}
if (errors.length) {
	console.log("ERRORS", JSON.stringify(errors));
}
socket.close();
chrome.kill();
await sleep(1500);
rmSync(profile, { recursive: true, force: true });