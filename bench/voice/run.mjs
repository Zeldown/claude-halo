import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { createWriteStream, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { cpus, platform, tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { Readable } from "node:stream";
import { pipeline } from "node:stream/promises";
import { fileURLToPath } from "node:url";
import { createGunzip } from "node:zlib";

const here = dirname(fileURLToPath(import.meta.url));
const options = Object.fromEntries(process.argv.slice(2).map((argument) => argument.replace(/^--/, "").split("=")).map(([key, value]) => [key, value ?? "true"]));
const work = resolve(options.work || join(tmpdir(), "claude-halo-voice-bench"));
const fleursCount = Number(options.fleurs || 100);
const threads = (options.threads || "2,4").split(",").map(Number);
const correct = options.correct !== "false";
const report = resolve(options.report || join(here, "..", "..", "docs", "voice-benchmark.md"));
const windows = platform() === "win32";
const exe = windows ? ".exe" : "";

const SHERPA = { tag: "v2.0.3", name: windows ? "sherpa-onnx-v2.0.3-win-x64-shared-MD-Release.tar.bz2" : "sherpa-onnx-v2.0.3-linux-x64-shared.tar.bz2" };
const SPEECH = { tag: "v1.13.8", name: windows ? "sherpa-onnx-v1.13.8-win-x64-shared-MD-Release.tar.bz2" : "sherpa-onnx-v1.13.8-linux-x64-shared.tar.bz2" };
const ENGINES = {
	parakeet: { tag: "asr-models", name: "sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2" },
	whisper: { huggingFace: "csukuangfj/sherpa-onnx-whisper-turbo", files: ["turbo-encoder.int8.onnx", "turbo-decoder.int8.onnx", "turbo-tokens.txt"] }
};
const VOICES = [
	{ lang: "fr", name: "vits-piper-fr_FR-siwis-medium-int8.tar.bz2" },
	{ lang: "fr", name: "vits-piper-fr_FR-tom-medium-int8.tar.bz2" },
	{ lang: "fr", name: "vits-piper-fr_FR-gilles-low-int8.tar.bz2" },
	{ lang: "fr", name: "vits-piper-fr_FR-upmc-medium-int8.tar.bz2", sid: 1 },
	{ lang: "en", name: "vits-piper-en_US-amy-low-int8.tar.bz2" },
	{ lang: "en", name: "vits-piper-en_US-ryan-high-int8.tar.bz2" },
	{ lang: "en", name: "vits-piper-en_US-kristin-medium-int8.tar.bz2" }
];
const FLEURS = [["fr", "fr_fr"], ["en", "en_us"]];

function voiceLabel(voice) {
	return voice.name.replace(/^vits-piper-/, "").replace(/-int8\.tar\.bz2$/, "");
}

function log(text) {
	console.log("[Claude Halo] " + text);
}

const digests = new Map();

async function digestOf(tag, name) {
	if (!digests.has(tag)) {
		const release = await (await fetch("https://api.github.com/repos/k2-fsa/sherpa-onnx/releases/tags/" + tag)).json();
		const assets = new Map();
		for (let page = 1; ; page++) {
			const batch = await (await fetch("https://api.github.com/repos/k2-fsa/sherpa-onnx/releases/" + release.id + "/assets?per_page=100&page=" + page)).json();
			batch.forEach((asset) => assets.set(asset.name, asset.digest));
			if (batch.length < 100) {
				break;
			}
		}
		digests.set(tag, assets);
	}
	return digests.get(tag).get(name);
}

async function fetchRelease(tag, name) {
	const folder = join(work, "assets", name.replace(/\.tar\.bz2$/, ""));
	if (existsSync(join(folder, ".ok"))) {
		return join(folder, readdirSync(folder).find((entry) => entry !== ".ok"));
	}
	const expected = await digestOf(tag, name);
	if (!expected) {
		throw new Error("no published digest for " + name);
	}
	mkdirSync(folder, { recursive: true });
	const archive = join(work, "assets", name);
	log("downloading " + name);
	const response = await fetch("https://github.com/k2-fsa/sherpa-onnx/releases/download/" + tag + "/" + name);
	await pipeline(Readable.fromWeb(response.body), createWriteStream(archive));
	const actual = "sha256:" + createHash("sha256").update(readFileSync(archive)).digest("hex");
	if (actual !== expected) {
		rmSync(archive);
		throw new Error("digest mismatch for " + name);
	}
	const extracted = spawnSync("tar", ["-xjf", name, "-C", name.replace(/\.tar\.bz2$/, "")], { cwd: join(work, "assets"), windowsHide: true });
	if (extracted.status !== 0) {
		throw new Error("could not extract " + name);
	}
	rmSync(archive);
	writeFileSync(join(folder, ".ok"), expected);
	return join(folder, readdirSync(folder).find((entry) => entry !== ".ok"));
}

async function fetchHuggingFace(repository, files) {
	const folder = join(work, "assets", repository.replace("/", "--"));
	if (existsSync(join(folder, ".ok"))) {
		return folder;
	}
	mkdirSync(folder, { recursive: true });
	const tree = await (await fetch("https://huggingface.co/api/models/" + repository + "/tree/main")).json();
	for (const file of files) {
		const entry = tree.find((item) => item.path === file);
		if (!entry) {
			throw new Error("no published file " + file + " in " + repository);
		}
		const target = join(folder, file);
		log("downloading " + repository + "/" + file);
		const response = await fetch("https://huggingface.co/" + repository + "/resolve/main/" + file);
		await pipeline(Readable.fromWeb(response.body), createWriteStream(target));
		const content = readFileSync(target);
		const valid = entry.lfs ? createHash("sha256").update(content).digest("hex") === entry.lfs.oid : createHash("sha1").update(Buffer.concat([Buffer.from("blob " + content.length + "\0"), content])).digest("hex") === entry.oid;
		if (!valid) {
			rmSync(target);
			throw new Error("digest mismatch for " + file);
		}
	}
	writeFileSync(join(folder, ".ok"), repository);
	return folder;
}

function* tarEntries(buffer) {
	let offset = 0;
	while (offset + 512 <= buffer.length) {
		const name = buffer.toString("utf8", offset, offset + 100).replace(/\0.*$/s, "");
		if (!name) {
			return;
		}
		const size = parseInt(buffer.toString("utf8", offset + 124, offset + 136).replace(/\0.*$/s, "").trim() || "0", 8);
		const end = offset + 512 + size;
		if (end > buffer.length) {
			return;
		}
		yield { name, data: buffer.subarray(offset + 512, end), next: end + ((512 - (size % 512)) % 512) };
		offset = end + ((512 - (size % 512)) % 512);
	}
}

async function fetchFleurs(lang, code) {
	const folder = join(work, "fleurs", code);
	const index = join(folder, "items.json");
	if (existsSync(index)) {
		return JSON.parse(readFileSync(index, "utf8"));
	}
	mkdirSync(folder, { recursive: true });
	log("downloading FLEURS " + code + " (first " + fleursCount + " test utterances)");
	const base = "https://huggingface.co/datasets/google/fleurs/resolve/main/data/" + code;
	const transcripts = new Map();
	for (const line of (await (await fetch(base + "/test.tsv")).text()).split("\n")) {
		const columns = line.split("\t");
		if (columns.length > 3) {
			transcripts.set(columns[1], columns[2]);
		}
	}
	const response = await fetch(base + "/audio/test.tar.gz");
	const source = Readable.fromWeb(response.body);
	const gunzip = source.pipe(createGunzip());
	source.on("error", () => {});
	gunzip.on("error", () => {});
	let pending = Buffer.alloc(0);
	const items = [];
	for await (const chunk of gunzip) {
		pending = Buffer.concat([pending, chunk]);
		let consumed = 0;
		for (const entry of tarEntries(pending)) {
			consumed = entry.next;
			const file = entry.name.split("/").pop();
			if (file.endsWith(".wav") && transcripts.has(file) && items.length < fleursCount) {
				writeFileSync(join(folder, file), entry.data);
				items.push({ set: "fleurs-" + lang, lang, voice: "fleurs", wav: join(folder, file), reference: transcripts.get(file) });
			}
		}
		pending = pending.subarray(consumed);
		if (items.length >= fleursCount) {
			break;
		}
	}
	source.destroy();
	gunzip.destroy();
	writeFileSync(index, JSON.stringify(items));
	return items;
}

function synthesize(bin, voiceFolder, voice, text, target) {
	const model = readdirSync(voiceFolder).find((entry) => entry.endsWith(".onnx"));
	const result = spawnSync(join(bin, "sherpa-onnx-offline-tts" + exe), ["--vits-model=" + join(voiceFolder, model), "--vits-tokens=" + join(voiceFolder, "tokens.txt"), "--vits-data-dir=" + join(voiceFolder, "espeak-ng-data"), "--sid=" + (voice.sid || 0), "--output-filename=" + target, text], { encoding: "utf8", windowsHide: true });
	if (result.status !== 0 || !existsSync(target)) {
		throw new Error("speech synthesis failed for " + voice.name);
	}
}

async function devItems() {
	const bin = join(await fetchRelease(SPEECH.tag, SPEECH.name), "bin");
	const phrases = JSON.parse(readFileSync(join(here, "dev.json"), "utf8"));
	const items = [];
	for (const voice of VOICES) {
		const folder = await fetchRelease("tts-models", voice.name);
		const sets = voice.lang === "fr" ? ["fr", "mixed", "code"] : ["en"];
		const output = join(work, "dev", voice.name.replace(/\.tar\.bz2$/, ""));
		mkdirSync(output, { recursive: true });
		for (const set of sets) {
			phrases[set].forEach((text, position) => {
				const wav = join(output, set + "-" + position + ".wav");
				if (!existsSync(wav)) {
					synthesize(bin, folder, voice, text, wav);
				}
				items.push({ set: "dev-" + set, lang: voice.lang, voice: voiceLabel(voice), wav, reference: text });
			});
		}
	}
	return items;
}

function engineArguments(engine, folder) {
	const file = (pattern) => join(folder, readdirSync(folder).find((entry) => pattern.test(entry)));
	if (engine === "parakeet") {
		return ["--encoder=" + file(/^encoder.*\.onnx$/), "--decoder=" + file(/^decoder.*\.onnx$/), "--joiner=" + file(/^joiner.*\.onnx$/), "--tokens=" + file(/tokens\.txt$/), "--model-type=nemo_transducer"];
	}
	return ["--whisper-encoder=" + file(/encoder\.int8\.onnx$/), "--whisper-decoder=" + file(/decoder\.int8\.onnx$/), "--tokens=" + file(/tokens\.txt$/), "--whisper-task=transcribe"];
}

function wavSeconds(path) {
	const header = readFileSync(path).subarray(0, 44);
	return (statSync(path).size - 44) / header.readUInt32LE(28);
}

function transcribe(bin, engine, folder, items, threadCount) {
	const texts = [];
	let compute = 0;
	for (let start = 0; start < items.length; start += 40) {
		const batch = items.slice(start, start + 40);
		const result = spawnSync(join(bin, "sherpa-onnx-offline" + exe), [...engineArguments(engine, folder), "--num-threads=" + threadCount, ...batch.map((item) => item.wav)], { encoding: "utf8", windowsHide: true, maxBuffer: 1 << 28 });
		const output = (result.stdout || "") + (result.stderr || "");
		const lines = output.split("\n").filter((line) => line.startsWith("{"));
		if (lines.length !== batch.length) {
			throw new Error(engine + " returned " + lines.length + " results for " + batch.length + " files");
		}
		texts.push(...lines.map((line) => JSON.parse(line).text.trim()));
		const elapsed = /Elapsed seconds: ([\d.]+)/.exec(output);
		compute += elapsed ? Number(elapsed[1]) : 0;
	}
	const audio = items.reduce((total, item) => total + wavSeconds(item.wav), 0);
	return { texts, rtf: compute / audio };
}

function correction(texts) {
	const corrected = [];
	for (let start = 0; start < texts.length; start += 25) {
		const batch = texts.slice(start, start + 25);
		const prompt = "These are speech-to-text transcriptions of short messages dictated to a coding assistant, in French, English or a mix of both. Fix only recognition errors: misheard technical terms, commands, file names, casing and punctuation. Do not rephrase, translate or add anything. Answer with a JSON array of strings, same order, nothing else.\n\n" + JSON.stringify(batch);
		const environment = Object.fromEntries(Object.entries(process.env).filter(([key]) => !key.startsWith("CLAUDE") && !key.startsWith("ANTHROPIC")));
		const result = spawnSync("claude", ["-p", "--model", "haiku", "--effort", "low", "--tools", "", "--output-format", "json"], { input: prompt, encoding: "utf8", env: environment, windowsHide: true, maxBuffer: 1 << 26 });
		if (result.status !== 0) {
			throw new Error("claude failed: " + (result.stderr || result.error || "").toString().slice(0, 300));
		}
		const answer = JSON.parse(result.stdout || "{}").result || "";
		const parsed = JSON.parse(answer.slice(answer.indexOf("["), answer.lastIndexOf("]") + 1));
		if (!Array.isArray(parsed) || parsed.length !== batch.length) {
			throw new Error("the correction did not return one line per transcription");
		}
		corrected.push(...parsed.map(String));
	}
	return corrected;
}

function words(text) {
	return text.normalize("NFC").toLowerCase().replace(/[’`]/g, "'").replace(/[.,!?;:"«»()[\]{}¿¡…]/g, " ").replace(/(\s|^)-+|-+(\s|$)/g, " ").replace(/-/g, " ").split(/\s+/).filter(Boolean);
}

function errors(reference, hypothesis) {
	const left = words(reference);
	const right = words(hypothesis);
	let previous = Array.from({ length: right.length + 1 }, (_, index) => index);
	for (let row = 1; row <= left.length; row++) {
		const current = [row];
		for (let column = 1; column <= right.length; column++) {
			current[column] = Math.min(previous[column] + 1, current[column - 1] + 1, previous[column - 1] + (left[row - 1] === right[column - 1] ? 0 : 1));
		}
		previous = current;
	}
	return { errors: previous[right.length], words: left.length };
}

function wer(items, texts) {
	const totals = items.reduce((sum, item, index) => {
		const result = errors(item.reference, texts[index]);
		return { errors: sum.errors + result.errors, words: sum.words + result.words };
	}, { errors: 0, words: 0 });
	return totals.words ? totals.errors / totals.words : 0;
}

function percent(value) {
	return (value * 100).toFixed(1) + " %";
}

mkdirSync(work, { recursive: true });
const bin = join(await fetchRelease(SHERPA.tag, SHERPA.name), "bin");
const items = [...(await Promise.all(FLEURS.map(([lang, code]) => fetchFleurs(lang, code)))).flat(), ...(await devItems())];
const sets = [...new Set(items.map((item) => item.set))];
const results = {};
for (const [engine, asset] of Object.entries(ENGINES)) {
	const folder = asset.huggingFace ? await fetchHuggingFace(asset.huggingFace, asset.files) : await fetchRelease(asset.tag, asset.name);
	const cache = join(work, "run-" + engine + "-" + items.length + ".json");
	results[engine] = existsSync(cache) ? JSON.parse(readFileSync(cache, "utf8")) : { rtf: {} };
	for (const count of threads.filter((count) => !(count in results[engine].rtf))) {
		log("transcribing " + items.length + " utterances with " + engine + " on " + count + " threads");
		const run = transcribe(bin, engine, folder, items, count);
		results[engine].rtf[count] = run.rtf;
		results[engine].texts = run.texts;
		writeFileSync(cache, JSON.stringify(results[engine]));
	}
	if (correct && !results[engine].corrected) {
		log("correcting " + engine + " transcriptions with Claude Code (haiku)");
		results[engine].corrected = correction(results[engine].texts);
		writeFileSync(cache, JSON.stringify(results[engine]));
	}
}

const engines = Object.keys(results);
let markdown = "# Voice benchmark\n\nGenerated by `node bench/voice/run.mjs` on " + new Date().toISOString().slice(0, 10) + ", " + cpus()[0].model.trim() + ", CPU only. Word error rate (WER, lower is better), before and after the correction by Claude Code (Haiku, low effort, no tools, no vocabulary).\n\n";
markdown += "| Set | Language | Utterances | " + engines.flatMap((engine) => correct ? [engine, engine + " + correction"] : [engine]).join(" | ") + " |\n|---|---|---|" + engines.flatMap(() => correct ? ["---", "---"] : ["---"]).join("|") + "|\n";
for (const set of sets) {
	const indices = items.map((item, index) => [item, index]).filter(([item]) => item.set === set).map(([, index]) => index);
	const subset = indices.map((index) => items[index]);
	const cells = engines.flatMap((engine) => {
		const raw = percent(wer(subset, indices.map((index) => results[engine].texts[index])));
		return correct ? [raw, percent(wer(subset, indices.map((index) => results[engine].corrected[index])))] : [raw];
	});
	markdown += "| " + set + " | " + subset[0].lang + " | " + subset.length + " | " + cells.join(" | ") + " |\n";
}
markdown += "\n## Speed\n\nReal-time factor (decoding time / audio length, lower is faster, model loading excluded), on " + threads.join(" and ") + " threads to stand for an ordinary laptop.\n\n| Engine | " + threads.map((count) => count + " threads").join(" | ") + " |\n|---|" + threads.map(() => "---").join("|") + "|\n";
for (const engine of engines) {
	markdown += "| " + engine + " | " + threads.map((count) => results[engine].rtf[count].toFixed(3)).join(" | ") + " |\n";
}
markdown += "\n## Data\n\n- `fleurs-fr`, `fleurs-en`: the first " + fleursCount + " utterances of the [FLEURS](https://huggingface.co/datasets/google/fleurs) test split (CC BY 4.0), many speakers.\n- `dev-*`: the phrases of `bench/voice/dev.json` (plain French, French mixed with English technical terms, code and tool names, English), read by " + VOICES.length + " Piper voices through sherpa-onnx " + SPEECH.tag + ", the last release with a built-in phonemizer (" + VOICES.map(voiceLabel).join(", ") + ").\n- Common Voice is not included: its downloads require an account and accepting its terms, which a reproducible script cannot do. No openly licensed French-English code-switching speech set was found; the mixed dev set stands in for it, with synthetic voices only.\n\n## Engines\n\n- `parakeet`: " + ENGINES.parakeet.name + "\n- `whisper`: Whisper large-v3 turbo, int8, sherpa-onnx export from " + ENGINES.whisper.huggingFace + ", language detected automatically\n\nAll downloads come from the official sherpa-onnx releases and their Hugging Face exports, and are checked against the published digests (GitHub release SHA-256, Hugging Face LFS SHA-256 or git blob SHA-1). The correction runs through the `claude` command of the machine, with its own settings.\n";
mkdirSync(dirname(report), { recursive: true });
writeFileSync(report, markdown);
writeFileSync(join(work, "results.json"), JSON.stringify({ items: items.map((item, index) => Object.assign({}, item, Object.fromEntries(engines.flatMap((engine) => [[engine, results[engine].texts[index]], [engine + "Corrected", results[engine].corrected ? results[engine].corrected[index] : null]])))), rtf: Object.fromEntries(engines.map((engine) => [engine, results[engine].rtf])) }, null, "\t"));
log("report written to " + report);