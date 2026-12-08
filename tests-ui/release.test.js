const test = require("node:test");
const assert = require("node:assert");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { pathToFileURL } = require("node:url");

const ROOT = path.join(__dirname, "..");
const load = () => import(pathToFileURL(path.join(ROOT, "tools", "release.mjs")).href);

function release(tag, extra) {
	const version = tag.replace(/^v/, "");
	const base = "https://github.com/Zeldown/claude-halo/releases/download/" + tag + "/";
	return Object.assign({
		tag_name: tag,
		draft: false,
		prerelease: version.includes("-"),
		published_at: "2026-12-08T10:00:00Z",
		html_url: "https://github.com/Zeldown/claude-halo/releases/tag/" + tag,
		body: "### Added\n\n- Answer from the island.\n\n> Not signed.\n\n<details>\n<summary>Français</summary>\n\n- Répondre depuis l'island.\n\n</details>\n",
		assets: [
			{ name: "Claude.Halo_" + version + "_x64-setup.exe", size: 3040870, browser_download_url: base + "Claude.Halo_" + version + "_x64-setup.exe" },
			{ name: "Claude.Halo_" + version + "_x64-setup.exe.sig", size: 420, browser_download_url: base + "Claude.Halo_" + version + "_x64-setup.exe.sig" },
			{ name: "Claude.Halo_" + version + "_x64_en-US.msi", size: 4100000, browser_download_url: base + "Claude.Halo_" + version + "_x64_en-US.msi" },
			{ name: "Claude.Halo_" + version + "_universal.dmg", size: 9437184, browser_download_url: base + "Claude.Halo_" + version + "_universal.dmg" },
			{ name: "Claude.Halo_" + version + "_universal.app.tar.gz", size: 8800000, browser_download_url: base + "Claude.Halo_" + version + "_universal.app.tar.gz" },
			{ name: "Claude.Halo_" + version + "_universal.app.tar.gz.sig", size: 420, browser_download_url: base + "Claude.Halo_" + version + "_universal.app.tar.gz.sig" },
			{ name: "Claude.Halo_" + version + "_amd64.AppImage", size: 92274688, browser_download_url: base + "Claude.Halo_" + version + "_amd64.AppImage" },
			{ name: "Claude.Halo_" + version + "_amd64.AppImage.sig", size: 420, browser_download_url: base + "Claude.Halo_" + version + "_amd64.AppImage.sig" },
			{ name: "Claude.Halo_" + version + "_amd64.deb", size: 4500000, browser_download_url: base + "Claude.Halo_" + version + "_amd64.deb" },
			{ name: "Claude.Halo_" + version + "_amd64.deb.sig", size: 420, browser_download_url: base + "Claude.Halo_" + version + "_amd64.deb.sig" },
			{ name: "Claude.Halo-" + version + "-1.x86_64.rpm", size: 4600000, browser_download_url: base + "Claude.Halo-" + version + "-1.x86_64.rpm" },
			{ name: "Claude.Halo-" + version + "-1.x86_64.rpm.sig", size: 420, browser_download_url: base + "Claude.Halo-" + version + "-1.x86_64.rpm.sig" }
		]
	}, extra || {});
}

test("versions bump like semver, betas included", async () => {
	const { nextVersion, compareVersions } = await load();
	assert.strictEqual(nextVersion("0.1.0", "patch"), "0.1.1");
	assert.strictEqual(nextVersion("0.1.3", "minor"), "0.2.0");
	assert.strictEqual(nextVersion("0.4.2", "major"), "1.0.0");
	assert.strictEqual(nextVersion("0.1.0", "beta"), "0.2.0-beta.1");
	assert.strictEqual(nextVersion("0.2.0-beta.1", "beta"), "0.2.0-beta.2");
	assert.strictEqual(nextVersion("0.2.0-beta.2", "minor"), "0.2.0");
	assert.strictEqual(nextVersion("0.2.0-beta.2", "patch"), "0.2.0");
	assert.strictEqual(nextVersion("0.2.0-beta.2", "major"), "1.0.0");
	assert.strictEqual(nextVersion("0.1.0", "0.1.0"), "0.1.0");
	assert.throws(() => nextVersion("0.1.0", "huge"));
	assert.ok(compareVersions("1.0.0-beta.10", "1.0.0-beta.9") > 0);
	assert.ok(compareVersions("1.0.0", "1.0.0-beta.9") > 0);
});

test("the draft groups user-facing commits and skips the rest", async () => {
	const { draft } = await load();
	const subjects = ["feat: island answers (✨)", "fix: lost focus in games (🐛)", "update: version 0.1.0 (🔖)", "refacto: split engine (♻️)", "perf: lighter at rest (⚡️)", "feat: island answers (✨)", "Merge branch main"];
	assert.strictEqual(draft(subjects, "en"), "### Added\n\n- Island answers.\n\n### Improved\n\n- Lighter at rest.\n\n### Fixed\n\n- Lost focus in games.");
	assert.ok(draft(subjects, "fr").startsWith("### Nouveautés"));
	assert.strictEqual(draft(["test: more (✅)"], "en"), "");
});

test("a version section is inserted on top, replaced in place and read back", async () => {
	const { insertSection, section, plainItems } = await load();
	const intro = "# Changelog\n\nIntro.\n";
	const first = insertSection(intro, "0.1.0", "2026-12-08", "### Added\n\n- One.");
	const second = insertSection(first, "0.2.0", "2026-12-20", "### Fixed\n\n- Two.");
	assert.ok(second.indexOf("## 0.2.0") < second.indexOf("## 0.1.0"));
	const replaced = insertSection(second, "0.2.0", "2026-12-20", "### Fixed\n\n- Two, **better** with `code` and [a link](https://example.com).");
	assert.strictEqual(replaced.match(/## 0\.2\.0/g).length, 1);
	assert.strictEqual(section(replaced, "0.1.0"), "### Added\n\n- One.");
	assert.deepStrictEqual(plainItems(section(replaced, "0.2.0")), ["Two, better with code and a link."]);
	assert.strictEqual(section(replaced, "0.2"), null);
});

test("release notes carry both languages and the unsigned warning", async () => {
	const { releaseNotes, PAGES } = await load();
	const notes = releaseNotes("# Changelog\n\n## 0.2.0-beta.1 - 2026-12-08\n\n- New.\n", "# Journal\n\n## 0.2.0-beta.1 - 2026-12-08\n\n- Nouveau.\n", "0.2.0-beta.1");
	assert.ok(notes.startsWith("> Beta"));
	assert.ok(notes.includes("- New."));
	assert.ok(notes.includes("<summary>Français</summary>\n\n- Nouveau."));
	assert.ok(notes.includes("SmartScreen"));
	assert.ok(notes.includes(PAGES + "mac/)") && notes.includes(PAGES + "fr/mac/)"));
});

test("Claude's rewrite is accepted only with both languages", async () => {
	const { parseRewrite } = await load();
	assert.deepStrictEqual(parseRewrite("Here:\n{\"en\": \"### Added\\n\\n- A\", \"fr\": \"### Nouveautés\\n\\n- A\"}\n"), { en: "### Added\n\n- A", fr: "### Nouveautés\n\n- A" });
	assert.throws(() => parseRewrite("{\"en\": \"- A\"}"));
	assert.throws(() => parseRewrite("no json"));
});

test("each channel feed points to its newest published release", async () => {
	const { latest, site } = await load();
	const releases = [release("v0.1.0"), release("v0.2.0-beta.1"), release("v0.1.1"), release("v0.3.0", { draft: true })];
	assert.strictEqual(latest(releases, "stable").tag_name, "v0.1.1");
	assert.strictEqual(latest(releases, "beta").tag_name, "v0.2.0-beta.1");
	const output = fs.mkdtempSync(path.join(os.tmpdir(), "halo-site-"));
	try {
		const result = await site(ROOT, releases, output, async (url) => "sig-of " + url.split("/").pop() + "\n");
		assert.deepStrictEqual(result, { stable: "v0.1.1", beta: "v0.2.0-beta.1" });
		const stable = JSON.parse(fs.readFileSync(path.join(output, "updates", "stable.json"), "utf8"));
		assert.strictEqual(stable.version, "0.1.1");
		assert.strictEqual(stable.notes, "Answer from the island.");
		assert.strictEqual(stable.platforms["windows-x86_64"].signature, "sig-of Claude.Halo_0.1.1_x64-setup.exe.sig");
		assert.ok(stable.platforms["windows-x86_64-nsis"].url.endsWith("/v0.1.1/Claude.Halo_0.1.1_x64-setup.exe"));
		for (const platform of ["darwin-aarch64", "darwin-x86_64"]) {
			assert.strictEqual(stable.platforms[platform].signature, "sig-of Claude.Halo_0.1.1_universal.app.tar.gz.sig");
			assert.ok(stable.platforms[platform].url.endsWith("/v0.1.1/Claude.Halo_0.1.1_universal.app.tar.gz"));
		}
		for (const platform of ["linux-x86_64", "linux-x86_64-appimage"]) {
			assert.strictEqual(stable.platforms[platform].signature, "sig-of Claude.Halo_0.1.1_amd64.AppImage.sig");
		}
		assert.ok(stable.platforms["linux-x86_64-deb"].url.endsWith("/v0.1.1/Claude.Halo_0.1.1_amd64.deb"));
		assert.ok(stable.platforms["linux-x86_64-rpm"].url.endsWith("/v0.1.1/Claude.Halo-0.1.1-1.x86_64.rpm"));
		assert.strictEqual(JSON.parse(fs.readFileSync(path.join(output, "updates", "beta.json"), "utf8")).version, "0.2.0-beta.1");
		const english = fs.readFileSync(path.join(output, "index.html"), "utf8");
		const french = fs.readFileSync(path.join(output, "fr", "index.html"), "utf8");
		assert.ok(!/\{[a-zA-Z]+\}/.test(english) && !/\{[a-zA-Z]+\}/.test(french));
		assert.ok(english.includes("Claude.Halo_0.1.1_x64-setup.exe\"") && english.includes("Beta 0.2.0-beta.1"));
		assert.ok(french.includes("lang=\"fr\"") && french.includes("Télécharger pour Windows") && french.includes("Télécharger pour macOS"));
		assert.ok(english.includes("Claude.Halo_0.1.1_universal.dmg\"") && english.includes("href=\"mac/\""));
		for (const help of [path.join(output, "mac", "index.html"), path.join(output, "fr", "mac", "index.html")]) {
			const text = fs.readFileSync(help, "utf8");
			assert.ok(!/\{[a-zA-Z]+\}/.test(text) && text.includes("com.apple.quarantine"));
		}
		assert.ok(english.includes("Claude.Halo_0.1.1_amd64.AppImage\"") && english.includes("Claude.Halo_0.1.1_amd64.deb\"") && english.includes("Claude.Halo-0.1.1-1.x86_64.rpm\"") && english.includes("href=\"linux/\""));
		assert.ok(french.includes("Télécharger pour Linux"));
		for (const help of [path.join(output, "linux", "index.html"), path.join(output, "fr", "linux", "index.html")]) {
			const text = fs.readFileSync(help, "utf8");
			assert.ok(!/\{[a-zA-Z]+\}/.test(text) && text.includes("claude-halo bar") && text.includes("chmod +x"));
		}
		assert.ok(fs.readFileSync(path.join(output, "fr", "mac", "index.html"), "utf8").includes("Ouvrir quand même"));
		assert.ok(fs.readFileSync(path.join(output, "fr", "linux", "index.html"), "utf8").includes("Raccourcis personnalisés"));
		assert.ok(!fs.existsSync(path.join(output, "assets", "mac.html")) && !fs.existsSync(path.join(output, "assets", "linux.html")));
		assert.ok(fs.existsSync(path.join(output, "assets", "site.css")) && fs.existsSync(path.join(output, "assets", "InterVariable.ttf")));
		assert.ok(english.includes("<title>Claude Halo · Dynamic Island &amp; launcher for Claude Code</title>") && english.includes("og:image\" content=\"https://zeldown.github.io/claude-halo/assets/social.png\""));
		const data = JSON.parse(/<script type="application\/ld\+json">(.*?)<\/script>/.exec(french)[1]);
		assert.strictEqual(data.softwareVersion, "0.1.1");
		assert.strictEqual(data.url, "https://zeldown.github.io/claude-halo/fr/");
		for (const name of ["social.png", "en/hero.webp", "fr/hero.webp", "en/sessions.png", "fr/plugins.png"]) {
			assert.ok(fs.existsSync(path.join(output, "assets", name)), name);
		}
		assert.ok(english.includes("src=\"assets/en/sessions.png\"") && french.includes("src=\"../assets/fr/sessions.png\""));
		assert.ok(fs.readFileSync(path.join(output, "robots.txt"), "utf8").includes("Sitemap: https://zeldown.github.io/claude-halo/sitemap.xml"));
		const sitemap = fs.readFileSync(path.join(output, "sitemap.xml"), "utf8");
		assert.ok(sitemap.includes("<loc>https://zeldown.github.io/claude-halo/fr/linux/</loc>") && sitemap.includes("hreflang=\"fr\" href=\"https://zeldown.github.io/claude-halo/fr/mac/\""));
	} finally {
		fs.rmSync(output, { recursive: true, force: true });
	}
});

test("without any release the page still builds and no feed is written", async () => {
	const { site } = await load();
	const output = fs.mkdtempSync(path.join(os.tmpdir(), "halo-site-"));
	try {
		await site(ROOT, [], output, async () => "");
		assert.ok(!fs.existsSync(path.join(output, "updates", "stable.json")));
		assert.ok(fs.readFileSync(path.join(output, "index.html"), "utf8").includes("No release yet."));
	} finally {
		fs.rmSync(output, { recursive: true, force: true });
	}
});

test("winget manifests describe the per-user NSIS installer", async () => {
	const { winget } = await load();
	const files = winget(release("v0.1.1"), "ab".repeat(32));
	const installer = files["Zeldown.ClaudeHalo.installer.yaml"];
	assert.ok(installer.includes("InstallerType: nullsoft\nScope: user"));
	assert.ok(installer.includes("InstallerSha256: " + "AB".repeat(32)));
	assert.ok(files["Zeldown.ClaudeHalo.locale.fr-FR.yaml"].includes("PackageLocale: fr-FR"));
	assert.strictEqual(Object.keys(files).length, 4);
});

test("a release with only its Windows build feeds Windows only", async () => {
	const { feed } = await load();
	const windowsOnly = release("v0.1.1");
	windowsOnly.assets = windowsOnly.assets.filter((asset) => asset.name.includes("_x64"));
	const entry = await feed(windowsOnly, async (url) => "sig-of " + url.split("/").pop());
	assert.deepStrictEqual(Object.keys(entry.platforms), ["windows-x86_64", "windows-x86_64-nsis"]);
});

test("the version moves in the workspace manifest and in the lock file", async () => {
	const { readVersion, writeVersion } = await load();
	const root = fs.mkdtempSync(path.join(os.tmpdir(), "halo-version-"));
	try {
		fs.mkdirSync(path.join(root, "app"));
		fs.mkdirSync(path.join(root, "plugin"));
		fs.writeFileSync(path.join(root, "Cargo.toml"), "[workspace]\nmembers = [\"app\", \"plugin\"]\n\n[workspace.package]\nversion = \"0.1.0\"\nedition = \"2021\"\n");
		fs.writeFileSync(path.join(root, "app", "Cargo.toml"), "[package]\nname = \"claude-halo\"\nversion.workspace = true\n");
		fs.writeFileSync(path.join(root, "plugin", "Cargo.toml"), "[package]\nname = \"hello-plugin\"\nversion = \"0.1.0\"\n");
		fs.writeFileSync(path.join(root, "Cargo.lock"), "[[package]]\r\nname = \"claude-halo\"\r\nversion = \"0.1.0\"\r\n\r\n[[package]]\r\nname = \"hello-plugin\"\r\nversion = \"0.1.0\"\r\n");
		writeVersion(root, "0.2.0-beta.1");
		assert.strictEqual(readVersion(root), "0.2.0-beta.1");
		assert.strictEqual(fs.readFileSync(path.join(root, "Cargo.lock"), "utf8"), "[[package]]\r\nname = \"claude-halo\"\r\nversion = \"0.2.0-beta.1\"\r\n\r\n[[package]]\r\nname = \"hello-plugin\"\r\nversion = \"0.1.0\"\r\n");
	} finally {
		fs.rmSync(root, { recursive: true, force: true });
	}
});