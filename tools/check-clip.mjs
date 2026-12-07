import { readFileSync, readdirSync } from "node:fs";
import { join, resolve } from "node:path";
import { inflateSync } from "node:zlib";

const output = resolve(process.argv[2]);
const geometry = JSON.parse(readFileSync(join(output, "geometry.json"), "utf8"));
const BACKGROUND = [0x47, 0x4B, 0x53];
const VIEWPORT = 960;
const CAPTION_TOP = 540;
const TOP = 10;

function decode(file) {
	const data = readFileSync(file);
	let offset = 8;
	let width = 0;
	let height = 0;
	let channels = 0;
	const chunks = [];
	while (offset < data.length) {
		const length = data.readUInt32BE(offset);
		const type = data.toString("ascii", offset + 4, offset + 8);
		const body = data.subarray(offset + 8, offset + 8 + length);
		if (type === "IHDR") {
			width = body.readUInt32BE(0);
			height = body.readUInt32BE(4);
			channels = body[9] === 6 ? 4 : 3;
		} else if (type === "IDAT") {
			chunks.push(body);
		}
		offset += 12 + length;
	}
	const raw = inflateSync(Buffer.concat(chunks));
	const stride = width * channels;
	const pixels = Buffer.alloc(height * stride);
	for (let y = 0; y < height; y++) {
		const filter = raw[y * (stride + 1)];
		for (let x = 0; x < stride; x++) {
			const value = raw[y * (stride + 1) + 1 + x];
			const left = x >= channels ? pixels[y * stride + x - channels] : 0;
			const up = y > 0 ? pixels[(y - 1) * stride + x] : 0;
			const corner = y > 0 && x >= channels ? pixels[(y - 1) * stride + x - channels] : 0;
			let predicted = 0;
			if (filter === 1) {
				predicted = left;
			} else if (filter === 2) {
				predicted = up;
			} else if (filter === 3) {
				predicted = (left + up) >> 1;
			} else if (filter === 4) {
				const estimate = left + up - corner;
				const distances = [Math.abs(estimate - left), Math.abs(estimate - up), Math.abs(estimate - corner)];
				predicted = distances[0] <= distances[1] && distances[0] <= distances[2] ? left : distances[1] <= distances[2] ? up : corner;
			}
			pixels[y * stride + x] = (value + predicted) & 255;
		}
	}
	return { width, height, channels, pixels };
}

function signed(x, y, left, top, w, h, r) {
	const qx = Math.abs(x - (left + w / 2)) - (w / 2 - r);
	const qy = Math.abs(y - (top + h / 2)) - (h / 2 - r);
	return Math.hypot(Math.max(qx, 0), Math.max(qy, 0)) + Math.min(Math.max(qx, qy), 0) - r;
}

function outside(x, y, left, top, w, h, r) {
	const cx = Math.max(left + r, Math.min(x, left + w - r));
	const cy = Math.max(top + r, Math.min(y, top + h - r));
	const inside = x >= left && x <= left + w && y >= top && y <= top + h && Math.hypot(x - cx, y - cy) <= r;
	if (inside) {
		return 0;
	}
	const dx = Math.max(left - x, 0, x - (left + w));
	const dy = Math.max(top - y, 0, y - (top + h));
	if (dx > 0 || dy > 0) {
		if (x >= left + r && x <= left + w - r || y >= top + r && y <= top + h - r) {
			return Math.max(dx, dy);
		}
	}
	return Math.hypot(x - cx, y - cy) - r;
}

const files = readdirSync(join(output, "frames")).sort();
let bad = 0;
let rims = 0;
const report = [];
files.forEach((file, index) => {
	const state = geometry[index];
	if (!state || state.presence < 0.01) {
		return;
	}
	const { width, height, channels, pixels } = decode(join(output, "frames", file));
	const device = state.scale || 1;
	const scale = (0.85 + 0.15 * state.presence) * device;
	const w = state.width * scale;
	const h = state.height * scale;
	const r = state.radius * scale;
	const left = VIEWPORT * device / 2 - w / 2;
	const top = TOP * device;
	const show = state.bubble * state.presence;
	const bubbleX = (VIEWPORT / 2 + (state.width / 2 + 27) * show) * device;
	const bubbleRadius = (19 * (0.4 + 0.6 * show) + 2) * device;
	let count = 0;
	let rim = 0;
	const settled = index > 0 && geometry[index - 1].mode === state.mode;
	for (let y = 0; y < Math.min(height, CAPTION_TOP * device); y++) {
		for (let x = 0; x < width; x++) {
			if (show > 0.001 && Math.hypot(x + 0.5 - bubbleX, y + 0.5 - (TOP + 19) * device) <= bubbleRadius) {
				continue;
			}
			const index = (y * width + x) * channels;
			const distance = signed(x + 0.5, y + 0.5, left, top, w, h, r);
			if (settled && distance > -2 * device && distance < 2 * device) {
				if (Math.max(pixels[index] - BACKGROUND[0], pixels[index + 1] - BACKGROUND[1], pixels[index + 2] - BACKGROUND[2]) > 6) {
					const gx = signed(x + 1.5, y + 0.5, left, top, w, h, r) - signed(x - 0.5, y + 0.5, left, top, w, h, r);
					const gy = signed(x + 0.5, y + 1.5, left, top, w, h, r) - signed(x + 0.5, y - 0.5, left, top, w, h, r);
					const length = Math.hypot(gx, gy) || 1;
					const ix = Math.round(x - gx / length * 4 * device);
					const iy = Math.round(y - gy / length * 4 * device);
					const inner = (iy * width + ix) * channels;
					if (ix >= 0 && iy >= 0 && ix < width && iy < height && Math.max(pixels[inner], pixels[inner + 1], pixels[inner + 2]) < 24) {
						rim++;
					}
				}
			}
			if (outside(x + 0.5, y + 0.5, left, top, w, h, r) <= 1.5 * device) {
				continue;
			}
			const difference = Math.max(Math.abs(pixels[index] - BACKGROUND[0]), Math.abs(pixels[index + 1] - BACKGROUND[1]), Math.abs(pixels[index + 2] - BACKGROUND[2]));
			if (difference > 6) {
				count++;
			}
		}
	}
	if (count > 0) {
		bad++;
		report.push(file + " " + state.mode + " " + count + " px");
	}
	if (rim > 0) {
		rims++;
		report.push(file + " " + state.mode + " light rim " + rim + " px");
	}
});
console.log("[Claude Halo] frames checked: " + files.length + ", frames with pixels outside the shape: " + bad + ", frames with a light rim: " + rims);
for (const line of report.slice(0, 40)) {
	console.log(line);
}