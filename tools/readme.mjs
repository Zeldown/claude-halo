import { spawn, spawnSync } from "node:child_process";
import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const root = resolve(process.argv[2] || ".");
const output = join(root, "docs", "images", "readme");
const ffmpeg = process.env.FFMPEG || "ffmpeg";
const chromePath = process.env.CHROME || "C:/Program Files/Google/Chrome/Application/chrome.exe";
const profile = join(tmpdir(), "claude-halo-readme-" + process.pid);
const port = 9300 + (process.pid % 500);
const chrome = spawn(chromePath, ["--headless=new", "--remote-debugging-port=" + port, "--user-data-dir=" + profile, "--hide-scrollbars", "--disable-lcd-text", "--no-first-run", "--no-default-browser-check", "--allow-file-access-from-files", "about:blank"], { windowsHide: true, stdio: "ignore" });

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
const shot = async (file) => writeFileSync(file, Buffer.from((await send("Page.captureScreenshot", { format: "png" })).result.data, "base64"));
const page = (name) => pathToFileURL(join(root, "ui", name)).href;
const open = async (url, width, height, scale) => {
	await send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: scale, mobile: false });
	await send("Emulation.setDefaultBackgroundColorOverride", { color: { r: 0, g: 0, b: 0, a: 0 } });
	await send("Page.navigate", { url });
	for (let i = 0; i < 100 && !(await evaluate("window.__ready === true || Boolean(window.HaloLauncher)")); i++) {
		await sleep(50);
	}
	await sleep(150);
};

const TEXT = {
	en: {
		title: "api-server · claude",
		lines: ["> Publish the new release", "", "● Bash(npm test)", "  ⎿  42 passed", "● Edit(CHANGELOG.md)", "  ⎿  Updated with 6 additions", "● Bash(npm publish --tag latest)", "  ⎿  Waiting for permission…"],
		download: "Download for {os}",
		question: "How do I undo the last commit without losing my changes?",
		task: "Find why the CI fails on main and fix it",
		finding: "The last commit removed a migration that the tests still expect. I will restore it and run the tests.",
		answer: "Use a **soft reset**: it moves the branch back one commit and keeps your changes staged.\n\n```\ngit reset --soft HEAD~1\n```\n\n- `--soft` keeps changes staged\n- `--mixed` keeps them unstaged\n- `--hard` throws them away\n\nIf the commit is already pushed, prefer `git revert`.",
	},
	fr: {
		title: "api-server · claude",
		lines: ["> Publie la nouvelle version", "", "● Bash(npm test)", "  ⎿  42 réussis", "● Edit(CHANGELOG.md)", "  ⎿  6 ajouts", "● Bash(npm publish --tag latest)", "  ⎿  En attente de permission…"],
		download: "Télécharger pour {os}",
		question: "Comment annuler le dernier commit sans perdre mes changements ?",
		task: "Trouve pourquoi la CI échoue sur main et corrige-la",
		finding: "Le dernier commit a retiré une migration que les tests attendent encore. Je la remets et je lance les tests.",
		answer: "Utilisez un **reset soft** : la branche recule d'un commit et vos changements restent indexés.\n\n```\ngit reset --soft HEAD~1\n```\n\n- `--soft` garde les changements indexés\n- `--mixed` les garde non indexés\n- `--hard` les supprime\n\nSi le commit est déjà poussé, préférez `git revert`.",
	}
};

const desk = (language, behind) => "(() => {"
	+ "const style = document.createElement('style');"
	+ "style.textContent = " + JSON.stringify("html, body { background: transparent !important; } #caption { display: none !important; } #readme-desk { position: fixed; inset: 0; border-radius: 16px; background: #474B53; overflow: hidden; z-index: 0; } #readme-term { position: absolute; left: 50%; width: 640px; margin-left: -320px; top: 128px; bottom: -40px; border-radius: 10px; background: #1B1C1F; border: 1px solid rgba(255, 255, 255, 0.08); font: 13px/21px 'Cascadia Mono', Consolas, monospace; color: #C9CCD3; } #readme-term .readme-title { height: 34px; border-bottom: 1px solid rgba(255, 255, 255, 0.06); display: flex; align-items: center; justify-content: center; font: 500 12px 'Inter', sans-serif; color: #8B9099; } #readme-term .readme-lines { padding: 14px 18px; white-space: pre; } #readme-term .readme-dim { color: #8B9099; } " + behind)
	+ ";document.head.appendChild(style);"
	+ "const desk = document.createElement('div'); desk.id = 'readme-desk';"
	+ "desk.innerHTML = " + JSON.stringify("<div id=\"readme-term\"><div class=\"readme-title\">" + TEXT[language].title + "</div><div class=\"readme-lines\">" + TEXT[language].lines.map((line) => "<div" + (line.startsWith("  ") ? " class=\"readme-dim\"" : "") + ">" + (line || " ") + "</div>").join("") + "</div></div>")
	+ ";document.body.insertBefore(desk, document.body.firstChild); return true; })()";
const islandDesk = (language) => desk(language, "#island, #bubble { z-index: 1; }");
const barDesk = (language) => desk(language, ".bar { position: relative; z-index: 1; } body.demo { padding: 72px 40px 40px; } #readme-term { top: 36px; }");

const center = async (selector) => JSON.parse(await evaluate("(() => { const box = document.querySelector(" + JSON.stringify(selector) + ").getBoundingClientRect(); return JSON.stringify({ x: box.left + box.width / 2, y: box.top + box.height / 2 }); })()"));
const click = async (point) => {
	await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: point.x, y: point.y });
	await send("Input.dispatchMouseEvent", { type: "mousePressed", x: point.x, y: point.y, button: "left", clickCount: 1 });
	await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: point.x, y: point.y, button: "left", clickCount: 1 });
};

function video(frames, file) {
	const result = spawnSync(ffmpeg, ["-y", "-loglevel", "error", "-framerate", "30", "-i", join(frames, "%05d.png"), "-vf", "fps=25", "-pix_fmt", "yuva420p", "-c:v", "libwebp_anim", "-lossless", "0", "-quality", "82", "-compression_level", "6", "-loop", "0", file], { windowsHide: true, stdio: "inherit" });
	if (result.status !== 0) {
		throw new Error("ffmpeg failed for " + file);
	}
}

async function islandStill(language, state, file, height, after) {
	await open(page("index.html") + "?state=" + state + "&nocaption&lang=" + language, 960, height, 2);
	await evaluate(islandDesk(language));
	if (after) {
		await evaluate(after);
	}
	await sleep(200);
	await shot(file);
}

async function barStill(language, file, setup) {
	await open(page("launcher.html") + "?state=blank&lang=" + language, 800, 593, 2);
	await evaluate(barDesk(language));
	await evaluate("window.HaloLauncher.load(window.HaloLauncherDemo.STATES.open.data); window.HaloLauncher.reveal(); true");
	await sleep(300);
	await setup();
	await sleep(700);
	await shot(file);
}

async function heroVideo(language, file) {
	const frames = join(output, "frames");
	rmSync(frames, { recursive: true, force: true });
	mkdirSync(frames, { recursive: true });
	await open(page("index.html") + "?state=hidden&nocaption&lang=" + language, 960, 460, 1.5);
	await evaluate(islandDesk(language));
	let index = 0;
	const film = async (seconds) => {
		for (let step = 0; step < seconds * 30; step++) {
			await evaluate("window.HaloIsland.advance(" + (1 / 30) + ")");
			await shot(join(frames, String(index++).padStart(5, "0") + ".png"));
		}
	};
	const show = (state) => evaluate("window.HaloDemo.show(window.HaloIsland, '" + state + "'); true");
	await film(0.4);
	for (const [state, seconds] of [["compact", 1.8], ["multi", 1.8], ["permission", 1.2]]) {
		await show(state);
		await film(seconds);
	}
	await click(await center("#island [data-action=allow]"));
	await film(1.4);
	await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: 900, y: 440 });
	for (const [state, seconds] of [["compact", 1.2], ["ask", 1.6]]) {
		await show(state);
		await film(seconds);
	}
	await click(await center("#island [data-option]"));
	await film(0.5);
	await click(await center("#island [data-action=answer]"));
	await film(1.4);
	await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: 900, y: 440 });
	for (const [state, seconds] of [["done", 2.0], ["expanded", 2.6], ["compact", 1.2]]) {
		await show(state);
		await film(seconds);
	}
	video(frames, file);
	rmSync(frames, { recursive: true, force: true });
}

async function button(language, os, file) {
	const font = pathToFileURL(join(root, "ui", "fonts", "InterVariable.ttf")).href;
	const label = TEXT[language].download.replace("{os}", os);
	const html = "<!doctype html><meta charset=utf-8><style>@font-face { font-family: Inter; src: url('" + font + "'); } html, body { margin: 0; background: transparent; } a { display: inline-flex; align-items: center; gap: 10px; height: 44px; padding: 0 20px 0 16px; box-sizing: border-box; border-radius: 10px; background: #FFFFFF; border: 1px solid #C9CCD3; font: 600 15px/1 Inter, sans-serif; color: #111216; letter-spacing: -0.1px; } svg { flex: none; }</style><a id=b><svg width=18 height=18 viewBox='0 0 18 18' fill=none stroke='#111216' stroke-width=1.8 stroke-linecap=round stroke-linejoin=round><path d='M9 2.5v9M5 8l4 4 4-4M3 15h12'/></svg>" + label + "</a><script>window.__ready = true;</script>";
	const temp = join(profile, "button.html");
	writeFileSync(temp, html);
	await open(pathToFileURL(temp).href, 400, 60, 2);
	await sleep(150);
	const box = JSON.parse(await evaluate("JSON.stringify(document.getElementById('b').getBoundingClientRect())"));
	const result = await send("Page.captureScreenshot", { format: "png", clip: { x: box.x, y: box.y, width: box.width, height: box.height, scale: 1 } });
	writeFileSync(file, Buffer.from(result.result.data, "base64"));
}

async function social(file) {
	const font = pathToFileURL(join(root, "ui", "fonts", "InterVariable.ttf")).href;
	const icon = pathToFileURL(join(root, "app", "icons", "icon.png")).href;
	const picture = pathToFileURL(join(output, "en", "permission.png")).href;
	const html = "<!doctype html><meta charset=utf-8><style>@font-face { font-family: Inter; src: url('" + font + "'); } html, body { margin: 0; width: 1280px; height: 640px; overflow: hidden; background: #0B0B0D; font-family: Inter, sans-serif; color: #EDEEF0; } header { position: absolute; left: 0; right: 0; top: 64px; display: flex; flex-direction: column; align-items: center; } .name { display: flex; align-items: center; gap: 20px; font-size: 64px; line-height: 72px; font-weight: 680; letter-spacing: -0.02em; } .name img { width: 72px; height: 72px; border-radius: 18px; } .tagline { margin-top: 16px; font-size: 30px; line-height: 40px; font-weight: 500; color: #A3A8B3; } .picture { position: absolute; left: 160px; top: 272px; width: 960px; border-radius: 16px; }</style><header><div class=name><img src='" + icon + "'>Claude Halo</div><div class=tagline>Dynamic Island &amp; launch bar for Claude Code</div></header><img class=picture src='" + picture + "'><script>window.__ready = true;</script>";
	const temp = join(profile, "social.html");
	writeFileSync(temp, html);
	await open(pathToFileURL(temp).href, 1280, 640, 1);
	await sleep(300);
	await shot(file);
}

await send("Page.enable");
await send("Runtime.enable");
for (const language of ["en", "fr"]) {
	const folder = join(output, language);
	mkdirSync(folder, { recursive: true });
	for (const os of ["Windows", "macOS", "Linux"]) {
		await button(language, os, join(folder, "download-" + os.toLowerCase() + ".png"));
	}
	await islandStill(language, "permission", join(folder, "permission.png"), 420);
	await islandStill(language, "expanded", join(folder, "sessions.png"), 400);
	await islandStill(language, "remote", join(folder, "remote.png"), 400, "window.HaloIsland.remoteEvent({ sessionId: 'c', enabled: true, state: 'done', reason: null }); true");
	await islandStill(language, "voice-confirm", join(folder, "voice.png"), 420);
	await islandStill(language, "plugin-alert", join(folder, "plugins.png"), 420);
	await barStill(language, join(folder, "bar.png"), () => evaluate("window.HaloLauncher.simulate(" + JSON.stringify(TEXT[language].question) + ", [{ kind: 'init', model: 'claude-opus-5-5' }, { kind: 'text', text: " + JSON.stringify(TEXT[language].answer) + " }, { kind: 'result', error: false }], { model: 'opus', effort: 'high' }); true"));
	await barStill(language, join(folder, "task.png"), () => evaluate("window.HaloLauncher.simulate(" + JSON.stringify(TEXT[language].task) + ", [{ kind: 'init', model: 'claude-opus-5-5' }, { kind: 'text', text: " + JSON.stringify(TEXT[language].finding) + " }, { kind: 'result', error: false }], { model: 'opus', effort: 'high' }); window.HaloLauncher.task('C:/Users/dev/git/api-server', 'acceptEdits', window.HaloLauncherDemo.STATES.task.task.permissions); true"));
	await heroVideo(language, join(folder, "hero.webp"));
	console.log("[Claude Halo] README visuals written for " + language);
}
await social(join(output, "social.png"));
socket.close();
chrome.kill();
await sleep(300);
rmSync(profile, { recursive: true, force: true });