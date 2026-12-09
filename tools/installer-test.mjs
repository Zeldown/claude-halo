import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";

const [setup, previous] = process.argv.slice(2).map((path) => resolve(path));
const folder = join(process.env.LOCALAPPDATA, "Claude Halo");
const program = join(folder, "claude-halo.exe");
const claude = join(process.env.USERPROFILE, ".claude", "settings.json");
const halo = join(process.env.APPDATA, "ClaudeHalo", "settings.json");

function run(file, args) {
	const result = spawnSync(file, args, { windowsHide: true, stdio: "inherit" });
	if (result.status !== 0) {
		throw new Error(file + " " + args.join(" ") + " exited with " + result.status);
	}
}

function commands() {
	if (!existsSync(claude)) {
		return [];
	}
	const settings = JSON.parse(readFileSync(claude, "utf8"));
	const hooks = Object.values(settings.hooks || {}).flat().flatMap((entry) => entry.hooks || []).map((hook) => hook.command);
	return hooks.concat(settings.statusLine ? [settings.statusLine.command] : []).filter((command) => command.includes("claude-halo"));
}

function startup() {
	return spawnSync("reg", ["query", "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run", "/v", "Claude Halo"], { windowsHide: true, encoding: "utf8" }).status === 0;
}

function expect(step, connected, launched) {
	const found = commands();
	const expected = '"' + program.replace(/\\/g, "/").toLowerCase() + '"';
	const pointed = found.length > 0 && found.every((command) => command.toLowerCase().startsWith(expected));
	if (connected ? !pointed || !existsSync(program) || startup() !== launched : found.length > 0) {
		console.error("[Claude Halo] installer test failed after " + step + ": " + JSON.stringify(found));
		process.exit(1);
	}
	console.log("[Claude Halo] " + step + ": " + (connected ? found.length + " commands on " + program : "nothing left"));
}

function waitGone(path) {
	const deadline = Date.now() + 60000;
	while (existsSync(path) && Date.now() < deadline) {
		spawnSync("powershell", ["-NoProfile", "-Command", "Start-Sleep -Milliseconds 500"], { windowsHide: true });
	}
}

run(previous, ["/S"]);
for (const file of [halo, claude]) {
	mkdirSync(dirname(file), { recursive: true });
	writeFileSync(file, "{}");
}
run(program, ["install", "--exe", program]);
expect("the previous version set up", true, false);
run(setup, ["/S"]);
expect("an install over the previous version", true, true);
run(setup, ["/S"]);
expect("the same version installed again", true, true);
run(setup, ["/S", "/UPDATE"]);
expect("an update", true, true);
run(join(folder, "uninstall.exe"), ["/S"]);
waitGone(program);
expect("an uninstall", false, false);