import { spawn } from "node:child_process";
import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { tmpdir } from "node:os";
import { pathToFileURL } from "node:url";

const root = resolve(process.argv[2] || ".");
const output = resolve(process.argv[3] || join(root, "captures", "layout"));
const quick = process.env.HALO_QUICK === "1";
const profile = join(tmpdir(), "claude-halo-layout-" + process.pid);
const port = 9700 + (process.pid % 200);
const chrome = spawn("C:/Program Files/Google/Chrome/Application/chrome.exe", ["--headless=new", "--remote-debugging-port=" + port, "--user-data-dir=" + profile, "--hide-scrollbars", "--no-first-run", "--allow-file-access-from-files", "about:blank"], { windowsHide: true, stdio: "ignore" });
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
let target;
for (let attempt = 0; attempt < 75 && !target; attempt++) {
	await sleep(200);
	try {
		target = (await (await fetch("http://127.0.0.1:" + port + "/json")).json()).find((entry) => entry.type === "page");
	} catch {
		continue;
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

const AUDIT = `(() => {
	const root = document.querySelector("#island") || document.querySelector("#bar") || document.querySelector("#wizard") || document.querySelector("#prefs");
	if (!root) {
		return [];
	}
	const issues = [];
	const visible = (element) => {
		const style = getComputedStyle(element);
		const box = element.getBoundingClientRect();
		return style.visibility !== "hidden" && style.display !== "none" && Number(style.opacity) > 0.05 && box.width > 0.5 && box.height > 0.5;
	};
	const name = (element) => element.tagName.toLowerCase() + (element.className && typeof element.className === "string" ? "." + element.className.trim().split(/\\s+/).join(".") : "") + (element.textContent ? " \\"" + element.textContent.trim().slice(0, 30) + "\\"" : "");
	const parse = (color) => (color.match(/[\\d.]+/g) || []).map(Number);
	const backdrop = (element) => {
		const stack = [];
		for (let node = element; node; node = node.parentElement) {
			const [red, green, blue, alpha = 1] = parse(getComputedStyle(node).backgroundColor);
			if (alpha > 0) {
				stack.push([red, green, blue, alpha]);
				if (alpha >= 1) {
					break;
				}
			}
		}
		let color = [0, 0, 0];
		for (const [red, green, blue, alpha] of stack.reverse()) {
			color = [red * alpha + color[0] * (1 - alpha), green * alpha + color[1] * (1 - alpha), blue * alpha + color[2] * (1 - alpha)];
		}
		return color;
	};
	const luminance = (color) => color.map((value) => { const channel = value / 255; return channel <= 0.03928 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4; }).reduce((sum, value, index) => sum + value * [0.2126, 0.7152, 0.0722][index], 0);
	const contrast = (front, back) => { const [high, low] = [luminance(front), luminance(back)].sort((left, right) => right - left); return (high + 0.05) / (low + 0.05); };
	const layers = [...root.querySelectorAll(".layer")].filter((layer) => getComputedStyle(layer).opacity === "1");
	const scopes = layers.length ? layers : [root];
	const bounds = root.getBoundingClientRect();
	for (const scope of scopes) {
		for (const element of scope.querySelectorAll("*")) {
			if (!visible(element) || element.closest("svg") !== null && element.tagName.toLowerCase() !== "svg") {
				continue;
			}
			const box = element.getBoundingClientRect();
			let inScroller = false;
			for (let ancestor = element.parentElement; ancestor && ancestor !== root; ancestor = ancestor.parentElement) {
				if (["auto", "scroll"].includes(getComputedStyle(ancestor).overflowY)) {
					inScroller = true;
					break;
				}
			}
			if (!inScroller && (box.left < bounds.left - 1 || box.right > bounds.right + 1 || box.top < bounds.top - 1 || box.bottom > bounds.bottom + 1)) {
				issues.push("outside: " + name(element));
			}
			const text = [...element.childNodes].some((node) => node.nodeType === 3 && node.textContent.trim());
			if (text && element.scrollWidth > element.clientWidth + 1 && getComputedStyle(element).overflowX !== "visible") {
				if (!element.closest("[title]") && !element.closest("input")) {
					issues.push("cut without tooltip: " + name(element));
				}
			}
			if (text && /(^|\\s)(null|undefined|NaN)(\\s|$)|^[a-z]+\\.[a-zA-Z]+(\\.[a-zA-Z]+)+$/.test(element.textContent.trim())) {
				issues.push("raw value: " + name(element));
			}
			if (text && !element.closest(".faded, [disabled], .disabled") && element.closest("[aria-hidden=true]") === null) {
				const [red, green, blue, alpha = 1] = parse(getComputedStyle(element).color);
				const back = backdrop(element);
				const front = [red * alpha + back[0] * (1 - alpha), green * alpha + back[1] * (1 - alpha), blue * alpha + back[2] * (1 - alpha)];
				const size = parseFloat(getComputedStyle(element).fontSize);
				const large = size >= 24 || (size >= 18.66 && Number(getComputedStyle(element).fontWeight) >= 700);
				const ratio = contrast(front, back);
				if (ratio < (large ? 3 : 4.5)) {
					issues.push("contrast " + ratio.toFixed(2) + ": " + name(element));
				}
			}
			const style = getComputedStyle(element);
			if (/\\b(btn|chip|kbd|pill|key-choice|act)\\b/.test(element.className) && Math.abs(parseFloat(style.paddingLeft) - parseFloat(style.paddingRight)) > 0.5 && !element.querySelector("svg, .icon") ) {
				issues.push("asymmetric padding: " + name(element));
			}
		}
		for (const parent of scope.querySelectorAll("*")) {
			if (parent.closest("svg")) {
				continue;
			}
			const children = [...parent.children].filter((child) => visible(child) && getComputedStyle(child).position !== "absolute");
			for (let left = 0; left < children.length; left++) {
				for (let right = left + 1; right < children.length; right++) {
					const a = children[left].getBoundingClientRect();
					const b = children[right].getBoundingClientRect();
					const overlap = Math.min(a.right, b.right) - Math.max(a.left, b.left);
					const vertical = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top);
					if (overlap > 1 && vertical > 1) {
						issues.push("overlap: " + name(children[left]) + " / " + name(children[right]));
					}
				}
			}
			if (getComputedStyle(parent).display.includes("flex") && getComputedStyle(parent).flexDirection === "row" && getComputedStyle(parent).alignItems === "center" && getComputedStyle(parent).flexWrap === "nowrap") {
				const middles = children.filter((child) => child.getBoundingClientRect().height < 40).map((child) => { const box = child.getBoundingClientRect(); return box.top + box.height / 2; });
				if (middles.length > 1 && Math.max(...middles) - Math.min(...middles) > 1.01) {
					issues.push("off the center line: " + name(parent));
				}
			}
			const icons = children.filter((child) => child.tagName.toLowerCase() === "svg");
			if (icons.length > 1 && new Set(icons.map((icon) => Math.round(icon.getBoundingClientRect().width))).size > 1) {
				issues.push("mixed icon sizes: " + name(parent));
			}
		}
		const labels = [...scope.querySelectorAll(".prop-label")].map((label) => Math.round(label.getBoundingClientRect().left));
		const values = [...scope.querySelectorAll(".prop-value")].map((value) => Math.round(value.getBoundingClientRect().left));
		if (new Set(labels).size > 1 || new Set(values).size > 1) {
			issues.push("properties not on one grid");
		}
	}
	return [...new Set(issues)];
})()`;

async function audit(page, states, light, language, scale) {
	const results = [];
	for (const state of states) {
		const url = page + "?state=" + state + (light ? "&light&theme=light" : "") + "&lang=" + language;
		await send("Emulation.setDeviceMetricsOverride", { width: 1100, height: 900, deviceScaleFactor: scale, mobile: false });
		await send("Page.navigate", { url });
		for (let attempt = 0; attempt < 100 && !(await evaluate("window.__ready === true")); attempt++) {
			await sleep(40);
		}
		await evaluate("window.HaloIsland && window.HaloIsland.settle ? (window.HaloIsland.settle(), true) : true");
		await sleep(400);
		const issues = await evaluate(AUDIT);
		for (const issue of issues || []) {
			results.push(state + " " + language + (light ? " light" : " dark") + " @" + scale + " · " + issue);
		}
	}
	return results;
}

await send("Page.enable");
await send("Runtime.enable");
rmSync(output, { recursive: true, force: true });
mkdirSync(output, { recursive: true });
const island = pathToFileURL(join(root, "ui", "index.html")).href;
const launcher = pathToFileURL(join(root, "ui", "launcher.html")).href;
await send("Page.navigate", { url: island });
await sleep(800);
const islandStates = (await evaluate("Object.keys(window.HaloDemo.STATES)")) || [];
await send("Page.navigate", { url: launcher });
await sleep(800);
const launcherStates = (await evaluate("Object.keys(window.HaloLauncherDemo.STATES)")) || [];
const setup = pathToFileURL(join(root, "ui", "onboarding.html")).href;
await send("Page.navigate", { url: setup });
await sleep(800);
const setupStates = (await evaluate("Object.keys(window.HaloSetupDemo.STATES)")) || [];
const preferences = pathToFileURL(join(root, "ui", "settings.html")).href;
await send("Page.navigate", { url: preferences });
await sleep(800);
const preferenceStates = (await evaluate("Object.keys(window.HaloSettingsDemo.STATES)")) || [];
const only = process.env.HALO_COMBO ? process.env.HALO_COMBO.split(",") : null;
const combos = only ? [[only[0] === "light", only[1], Number(only[2])]] : quick ? [[false, "fr", 1]] : [false, true].flatMap((light) => ["fr", "en"].flatMap((language) => [1, 1.5, 1.75].map((scale) => [light, language, scale])));
const problems = [];
let screens = 0;
for (const [light, language, scale] of combos) {
	problems.push(...await audit(island, islandStates, light, language, scale));
	problems.push(...await audit(launcher, launcherStates, light, language, scale));
	problems.push(...await audit(setup, setupStates, light, language, scale));
	problems.push(...await audit(preferences, preferenceStates, light, language, scale));
	screens += islandStates.length + launcherStates.length + setupStates.length + preferenceStates.length;
}
writeFileSync(join(output, "layout.txt"), problems.join("\n"));
console.log("[Claude Halo] screens checked: " + screens + ", layout issues: " + problems.length);
for (const line of problems.slice(0, 60)) {
	console.log(line);
}
if (problems.length) {
	process.exitCode = 1;
}
socket.close();
chrome.kill();
await sleep(1200);
rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 300 });