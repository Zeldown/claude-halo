import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync } from "node:fs";
import { join, resolve } from "node:path";

const root = resolve(process.argv[2] || ".");
const host = execFileSync("rustc", ["-vV"], { encoding: "utf8" }).match(/^host: (.+)$/m)[1].trim();
const triple = process.env.TAURI_ENV_TARGET_TRIPLE || host;
const windows = triple.includes("windows");
const suffix = windows ? ".exe" : "";
const binaries = join(root, "app", "binaries");
const target = join(binaries, "claude-halo-voice-" + triple + suffix);
mkdirSync(binaries, { recursive: true });

function build(architecture) {
	execFileSync("cargo", ["build", "--release", "--locked", "-p", "halo-voice", "--target", architecture], { cwd: root, stdio: "inherit" });
	return join(root, "target", architecture, "release", "claude-halo-voice" + suffix);
}

if (triple === "universal-apple-darwin") {
	const parts = ["aarch64-apple-darwin", "x86_64-apple-darwin"].map(build);
	execFileSync("lipo", ["-create", "-output", target, ...parts], { stdio: "inherit" });
} else {
	copyFileSync(build(triple), target);
}
console.log("[Claude Halo] voice sidecar ready: " + target);