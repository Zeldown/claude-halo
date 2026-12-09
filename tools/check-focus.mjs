import { spawn } from "node:child_process";
import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

import { decode } from "./png.mjs";

const root = resolve(process.argv[2] || ".");
const output = resolve(process.argv[3] || join(root, "captures", "focus"));
const profile = join(tmpdir(), "claude-halo-focus-" + process.pid);
const port = 9200 + (process.pid % 300);
const chrome = spawn("C:/Program Files/Google/Chrome/Application/chrome.exe", [
	"--headless=new", "--remote-debugging-port=" + port, "--user-data-dir=" + profile, "--allow-file-access-from-files", "--no-first-run", "--window-size=900,640", "about:blank"
], { windowsHide: true, stdio: "ignore" });

const WINDOWS = [
	{ name: "settings", page: "settings.html", demo: "HaloSettingsDemo", first: "[id^=n-][aria-selected=true], [id^=n-]" },
	{ name: "launcher", page: "launcher.html", demo: "HaloLauncherDemo", first: "button, [tabindex='0']" },
	{ name: "welcome", page: "onboarding.html", demo: "HaloSetupDemo", first: "button" },
	{ name: "island", page: "index.html", demo: "HaloDemo", first: "button, [data-toggle]" }
];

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
const key = async (code, name, keyCode) => {
	for (const type of ["keyDown", "keyUp"]) {
		await send("Input.dispatchKeyEvent", { type, key: name, code, windowsVirtualKeyCode: keyCode });
	}
	await sleep(150);
};
const RING = `(() => {
	const element = document.activeElement;
	if (!element || element === document.body) return null;
	const style = getComputedStyle(element);
	const rect = element.getBoundingClientRect();
	return { ring: style.outlineStyle !== "none" && style.outlineWidth !== "0px" || /0px 0px 0px 2px inset|0px 0px 0px 4px/.test(style.boxShadow), rect: [rect.x, rect.y, rect.width, rect.height], label: element.id || element.className || element.tagName };
})()`;

await send("Page.enable");
rmSync(output, { recursive: true, force: true });
mkdirSync(output, { recursive: true });
const problems = [];
for (const window of WINDOWS) {
	const url = pathToFileURL(join(root, "ui", window.page)).href;
	await send("Page.navigate", { url });
	await sleep(700);
	const state = await evaluate("Object.keys(window." + window.demo + ".STATES)[0]");
	await send("Page.navigate", { url: url + "?state=" + state + "&lang=fr" });
	await sleep(1200);
	await send("Input.dispatchKeyEvent", { type: "keyDown", key: "Control", code: "ControlLeft", windowsVirtualKeyCode: 17 });
	await send("Input.dispatchKeyEvent", { type: "keyUp", key: "Control", code: "ControlLeft", windowsVirtualKeyCode: 17 });
	const focus = (on) => evaluate(`(() => { const element = document.querySelector(${JSON.stringify(window.first)}); if (!element) return false; if (${on}) element.focus(); else element.blur(); return true; })()`);
	const capture = async (name) => {
		await sleep(250);
		const file = join(output, window.name + "-" + name + ".png");
		writeFileSync(file, Buffer.from((await send("Page.captureScreenshot", { format: "png" })).result.data, "base64"));
		return decode(file);
	};
	if (await focus(true)) {
		const atOpen = await evaluate(RING);
		const focused = await capture("open");
		await focus(false);
		const blurred = await capture("blurred");
		const [x, y, w, h] = atOpen.rect.map(Math.round);
		let changed = 0;
		for (let row = Math.max(0, y - 4); row < Math.min(focused.height, y + h + 4); row++) {
			for (let column = Math.max(0, x - 4); column < Math.min(focused.width, x + w + 4); column++) {
				const at = (row * focused.width + column) * focused.channels;
				if ([0, 1, 2].some((channel) => Math.abs(focused.pixels[at + channel] - blurred.pixels[at + channel]) > 24)) {
					changed++;
				}
			}
		}
		console.log("[Claude Halo] " + window.name + ": " + atOpen.label + " focused at open, " + changed + " pixels differ from its unfocused look");
		if (changed > 0) {
			problems.push(window.name + ": focus ring on " + atOpen.label + " as soon as the window opens");
		}
		await focus(true);
	}
	await key("Tab", "Tab", 9);
	const tabbed = await evaluate(RING);
	if (tabbed && !tabbed.ring) {
		problems.push(window.name + ": no focus ring on " + tabbed.label + " after Tab");
	}
	if (tabbed) {
		const [x, y, w, h] = tabbed.rect;
		await send("Input.dispatchMouseEvent", { type: "mousePressed", x: x + w / 2, y: y + h / 2, button: "left", clickCount: 1 });
		await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: x + w / 2, y: y + h / 2, button: "left", clickCount: 1 });
		await sleep(250);
		const clicked = await evaluate(RING);
		if (clicked && clicked.ring) {
			problems.push(window.name + ": focus ring on " + clicked.label + " after a click");
		}
	}
}
socket.close();
chrome.kill();
await sleep(500);
rmSync(profile, { recursive: true, force: true });
for (const problem of problems) {
	console.error("[Claude Halo] " + problem);
}
process.exit(problems.length ? 1 : 0);