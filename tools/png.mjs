import { readFileSync } from "node:fs";
import { inflateSync } from "node:zlib";

export function decode(file) {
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