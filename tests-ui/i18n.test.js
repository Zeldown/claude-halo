const test = require("node:test");
const assert = require("node:assert");
const fs = require("node:fs");
const path = require("node:path");
const { Translator, flatten, isPlural, parameters, resolveLanguage } = require("../ui/i18n.js");

const ROOT = path.join(__dirname, "..");
const LOCALES = path.join(ROOT, "ui", "locales");
const SOURCES = [
	...["island.js", "demo.js", "mode.js", "i18n.js", "launcher.js", "launcher-demo.js", "onboarding.js", "onboarding-demo.js", "settings.js", "settings-demo.js", "appearance.js"].map((name) => path.join(ROOT, "ui", name)),
	...fs.readdirSync(path.join(ROOT, "app", "src")).map((name) => path.join(ROOT, "app", "src", name)),
	...fs.readdirSync(path.join(ROOT, "crates", "halo-core", "src")).map((name) => path.join(ROOT, "crates", "halo-core", "src", name))
];

function catalogs() {
	const result = {};
	for (const file of fs.readdirSync(LOCALES).filter((name) => name.endsWith(".json"))) {
		result[path.basename(file, ".json")] = JSON.parse(fs.readFileSync(path.join(LOCALES, file), "utf8"));
	}
	return result;
}

const all = catalogs();
const reference = flatten(all.en, "", {});
const code = SOURCES.map((file) => fs.readFileSync(file, "utf8")).join("\n");
const namespaces = new Set(Object.keys(reference).map((key) => key.split(".")[0]));

test("english and french are shipped", () => {
	assert.ok(all.en);
	assert.ok(all.fr);
});

test("every language has exactly the keys of english", () => {
	for (const [language, messages] of Object.entries(all)) {
		const keys = Object.keys(flatten(messages, "", {}));
		const missing = Object.keys(reference).filter((key) => !keys.includes(key));
		const extra = keys.filter((key) => !(key in reference));
		assert.deepStrictEqual({ language, missing, extra }, { language, missing: [], extra: [] });
	}
});

test("every translation uses the same parameters as english", () => {
	for (const [language, messages] of Object.entries(all)) {
		const flat = flatten(messages, "", {});
		for (const [key, value] of Object.entries(reference)) {
			assert.deepStrictEqual(parameters(flat[key]), parameters(value), language + ": " + key);
			assert.strictEqual(isPlural(flat[key]), isPlural(value), language + ": " + key + " plural shape");
		}
	}
});

test("every key is used somewhere in the code", () => {
	const unused = Object.keys(reference).filter((key) => !code.includes("\"" + key.replace(/@\w+$/, "") + "\""));
	assert.deepStrictEqual(unused, []);
});

test("every key written in the code exists", () => {
	const literals = [...code.matchAll(/"([a-z][A-Za-z]*(?:\.[a-z][A-Za-z]*)+)"/g)].map((match) => match[1]);
	const unknown = [...new Set(literals.filter((literal) => namespaces.has(literal.split(".")[0]) && !(literal in reference)))];
	assert.deepStrictEqual(unknown, []);
});

const island = fs.readFileSync(path.join(ROOT, "ui", "island.js"), "utf8");
const islandLiterals = [...island.matchAll(/"((?:[^"\\]|\\.)*)"/g)].map((match) => match[1].replace(/\\"/g, "\""));
const cssClasses = new Set([...fs.readFileSync(path.join(ROOT, "ui", "style.css"), "utf8").matchAll(/\.([a-z][a-z0-9-]*)/g)].map((match) => match[1]));

function markupHits(literals) {
	return literals.filter((literal) => {
		if (!literal.includes("<") && !literal.includes(">")) {
			return false;
		}
		const text = literal.replace(/<[^>]*>/g, " ").replace(/<[^>]*$/, " ").replace(/^[^<]*>/, " ").replace(/&[a-z]+;/g, " ");
		return /[A-Za-zÀ-ÿ]{2,}/.test(text);
	});
}

function wordHits(literals) {
	return literals.filter((text) => !text.includes("<") && !text.includes("=") && /[A-Za-zÀ-ÿ]{2,}\s+[A-Za-zÀ-ÿ]{2,}/.test(text) && !text.split(/\s+/).every((token) => cssClasses.has(token)));
}

test("the hardcoded text detectors catch real cases", () => {
	assert.strictEqual(markupHits(["<span class=\"meta\">Terminé</span>", "</span>Attend ta réponse"]).length, 2);
	assert.strictEqual(wordHits(["Réponds dans le terminal", "meta dim keep", "\" data-row data-session=\""]).length, 1);
});

test("no hardcoded text inside the island markup", () => {
	assert.deepStrictEqual(markupHits(islandLiterals), []);
});

test("no hardcoded words in the island strings", () => {
	assert.deepStrictEqual(wordHits(islandLiterals), []);
});

test("no hardcoded text in the command line output", () => {
	const hits = [];
	for (const file of SOURCES.filter((name) => name.endsWith(".rs"))) {
		const source = fs.readFileSync(file, "utf8");
		for (const match of source.matchAll(/(?:println|eprintln|print)!\("((?:[^"\\]|\\.)*)"/g)) {
			const text = match[1].replace(/\{[^}]*\}/g, "").replace("[Claude Halo]", "");
			if (/[A-Za-zÀ-ÿ]{2,}/.test(text)) {
				hits.push(path.basename(file) + ": " + match[1]);
			}
		}
	}
	assert.deepStrictEqual(hits, []);
});

test("plurals, interpolation, fallback and namespaces", () => {
	const french = new Translator("fr-FR", all);
	assert.strictEqual(french.t("island.sessions", { count: 1 }), "1 session");
	assert.strictEqual(french.t("island.sessions", { count: 0 }), "0 session");
	assert.strictEqual(french.t("island.sessions", { count: 3 }), "3 sessions");
	assert.strictEqual(new Translator("en", all).t("island.sessions", { count: 0 }), "0 sessions");
	assert.strictEqual(french.t("permission.tool", { tool: "Figma" }), "Claude veut utiliser Figma.");
	assert.strictEqual(french.t("unknown.key"), "unknown.key");
	french.register("dev.example", { en: { greeting: "Hello {name}" }, fr: { greeting: "Bonjour {name}" } });
	assert.strictEqual(french.t("dev.example:greeting", { name: "Ada" }), "Bonjour Ada");
	const german = new Translator("de", all).register("dev.example", { en: { greeting: "Hello {name}" } });
	assert.strictEqual(german.t("dev.example:greeting", { name: "Ada" }), "Hello Ada");
	assert.strictEqual(german.t("button.allow"), "Allow");
	assert.strictEqual(new Translator("fr", all, "macos").t("keys.alt"), "⌥");
	assert.strictEqual(new Translator("fr", all, "windows").t("keys.alt"), "Alt");
	assert.strictEqual(new Translator("fr", all, "macos").t("keys.escape"), "Échap");
});

test("dates and durations follow the language", () => {
	const english = new Translator("en", all);
	const french = new Translator("fr", all);
	assert.match(french.ago(8000), /il y a 8/);
	assert.match(english.ago(8000), /8 sec/);
	assert.match(french.elapsed(120000), /^2\smin/);
	assert.strictEqual(resolveLanguage(["fr-CA"], ["en", "fr"]), "fr");
	assert.strictEqual(resolveLanguage(["xx"], ["en", "fr"]), "en");
});

test("remaining time is compact and changes unit at the thresholds", () => {
	const french = new Translator("fr", all);
	const english = new Translator("en", all);
	const clean = (text) => text.replace(/\s/g, " ");
	assert.strictEqual(clean(french.remaining(30000)), "< 1 min");
	assert.strictEqual(clean(french.remaining(60000)), "1 min");
	assert.strictEqual(clean(french.remaining(72 * 60000)), "1 h 12 min");
	assert.strictEqual(clean(french.remaining(3600000)), "1 h");
	assert.strictEqual(clean(french.remaining(24 * 3600000 - 1)), "23 h 59 min");
	assert.strictEqual(clean(french.remaining(52 * 3600000 + 59 * 60000)), "2 j 4 h");
	assert.match(clean(english.remaining(72 * 60000)), /^1 hr 12 min$/);
	assert.match(clean(english.remaining(52 * 3600000)), /^2 days 4 hr$/);
});