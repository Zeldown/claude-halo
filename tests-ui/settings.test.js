const test = require("node:test");
const assert = require("node:assert");
const fs = require("node:fs");
const path = require("node:path");

const ROOT = path.join(__dirname, "..");
const schema = JSON.parse(fs.readFileSync(path.join(ROOT, "docs", "settings.schema.json"), "utf8"));
require(path.join(ROOT, "ui", "settings-demo.js"));
const demo = globalThis.HaloSettingsDemo;
const page = fs.readFileSync(path.join(ROOT, "ui", "settings.js"), "utf8");
const settings = Object.entries(schema.properties).filter(([, property]) => property["x-section"]);

test("the settings window demo follows the published schema", () => {
	assert.deepStrictEqual(demo.SCHEMA.specs.map((spec) => spec.key), settings.map(([key]) => key));
	for (const [key, property] of settings) {
		const spec = demo.SCHEMA.specs.find((entry) => entry.key === key);
		assert.strictEqual(spec.section, property["x-section"], key);
		assert.deepStrictEqual(spec.default, property.default, key);
		if (property.enum) {
			assert.deepStrictEqual(spec.kind.options, property.enum, key);
		}
	}
});

test("every setting has its texts in the settings window", () => {
	for (const [key] of settings) {
		assert.match(page, new RegExp("\n\t\t" + key + ": \{ label: "), key);
	}
});

test("every section has a name, a lead and an icon", () => {
	for (const section of demo.SCHEMA.sections) {
		assert.match(page, new RegExp("\n\t\t" + section + ": \{ label: \"prefs\.section\." + section + "\", lead: \"prefs\.lead\." + section + "\", icon: "), section);
	}
});