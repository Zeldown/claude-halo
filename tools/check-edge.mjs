import { readFileSync } from "node:fs";
import { join, resolve } from "node:path";

import { decode } from "./png.mjs";

const output = resolve(process.argv[2]);
const geometry = JSON.parse(readFileSync(join(output, "geometry.json"), "utf8"));
const TOP = 10;

function signed(x, y, left, top, w, h, r) {
	const qx = Math.abs(x - (left + w / 2)) - (w / 2 - r);
	const qy = Math.abs(y - (top + h / 2)) - (h / 2 - r);
	return Math.hypot(Math.max(qx, 0), Math.max(qy, 0)) + Math.min(Math.max(qx, qy), 0) - r;
}

let bad = 0;
const report = [];
for (const state of geometry) {
	if (!state.settled || state.presence < 0.999 || state.bubble > 0.001) {
		continue;
	}
	const { width, height, channels, pixels } = decode(join(output, "frames", state.file));
	const device = state.scale;
	const background = [1, 3, 5].map((offset) => parseInt(state.background.slice(offset, offset + 2), 16));
	const dark = background[0] < 128;
	const w = state.width * device;
	const h = state.height * device;
	const r = state.radius * device;
	const left = width / 2 - w / 2;
	const top = TOP * device;
	let count = 0;
	for (let y = 0; y < Math.min(height, top + h + 4 * device); y++) {
		for (let x = Math.max(0, Math.floor(left - 4 * device)); x < Math.min(width, Math.ceil(left + w + 4 * device)); x++) {
			const distance = signed(x + 0.5, y + 0.5, left, top, w, h, r);
			const index = (y * width + x) * channels;
			const pixel = [pixels[index], pixels[index + 1], pixels[index + 2]];
			if (distance > 0.8 * device && distance < 3 * device) {
				if (Math.max(...pixel.map((value, channel) => Math.abs(value - background[channel]))) > 8) {
					count++;
				}
			} else if (dark && distance > -1.6 * device && distance < -0.7 * device) {
				if (Math.max(...pixel) > Math.max(...background) + 10) {
					count++;
				}
			}
		}
	}
	if (count > 0) {
		bad++;
		report.push(state.file + " " + state.label + " " + state.background + " @" + device + " " + state.mode + " " + count + " px");
	}
}
console.log("[Claude Halo] frames checked: " + geometry.length + ", frames with a rim or outline: " + bad);
for (const line of report.slice(0, 30)) {
	console.log(line);
}
if (bad > 0) {
	process.exitCode = 1;
}