(function (root) {
	const FALLBACK = "en";
	const CATEGORIES = ["zero", "one", "two", "few", "many", "other"];

	function isPlural(value) {
		return value !== null && typeof value === "object" && "other" in value && Object.keys(value).every((key) => CATEGORIES.includes(key));
	}

	function flatten(messages, prefix, target) {
		for (const [key, value] of Object.entries(messages || {})) {
			const path = prefix ? prefix + "." + key : key;
			if (value !== null && typeof value === "object" && !isPlural(value)) {
				flatten(value, path, target);
			} else {
				target[path] = value;
			}
		}
		return target;
	}

	function parameters(value) {
		const texts = isPlural(value) ? Object.values(value) : [value];
		const names = new Set();
		for (const text of texts) {
			for (const match of String(text).matchAll(/\{(\w+)\}/g)) {
				names.add(match[1]);
			}
		}
		return [...names].sort();
	}

	function resolveLanguage(requested, available) {
		const candidates = [];
		for (const value of [].concat(requested || [])) {
			if (value) {
				candidates.push(value.toLowerCase(), value.toLowerCase().split(/[-_]/)[0]);
			}
		}
		return candidates.find((candidate) => available.includes(candidate)) || FALLBACK;
	}

	function detectPlatform() {
		const agent = typeof navigator !== "undefined" ? navigator.userAgent || "" : "";
		if (/Macintosh|Mac OS X/.test(agent)) {
			return "macos";
		}
		return /Linux|X11/.test(agent) && !/Android/.test(agent) ? "linux" : "windows";
	}

	class Translator {
		constructor(language, catalogs, platform) {
			this.language = language;
			this.platform = platform || detectPlatform();
			this.namespaces = new Map();
			this.register("", catalogs);
		}

		register(namespace, catalogs) {
			const flat = {};
			for (const [language, messages] of Object.entries(catalogs || {})) {
				flat[language] = flatten(messages, "", {});
			}
			this.namespaces.set(namespace, flat);
			return this;
		}

		lookup(key) {
			const separator = key.indexOf(":");
			const namespace = separator > 0 ? key.slice(0, separator) : "";
			const path = separator > 0 ? key.slice(separator + 1) : key;
			const catalogs = this.namespaces.get(namespace) || {};
			for (const language of [this.language, this.language.split("-")[0], FALLBACK]) {
				const messages = catalogs[language];
				const value = messages && (messages[path + "@" + this.platform] !== undefined ? messages[path + "@" + this.platform] : messages[path]);
				if (value !== undefined) {
					return { value, language };
				}
			}
			return null;
		}

		has(key) {
			return this.lookup(key) !== null;
		}

		t(key, params) {
			const found = this.lookup(key);
			if (!found) {
				return key;
			}
			const values = params || {};
			let text = found.value;
			if (isPlural(text)) {
				const count = Number(values.count || 0);
				const category = new Intl.PluralRules(found.language).select(count);
				text = text[category] !== undefined ? text[category] : text.other;
			}
			return String(text).replace(/\{(\w+)\}/g, (match, name) => {
				if (!(name in values)) {
					return match;
				}
				const value = values[name];
				return typeof value === "number" ? this.number(value) : String(value);
			});
		}

		number(value, options) {
			return new Intl.NumberFormat(this.language, options).format(value);
		}

		unit(value, unit) {
			return new Intl.NumberFormat(this.language, { style: "unit", unit, unitDisplay: "short", maximumFractionDigits: 0 }).format(value);
		}

		ago(milliseconds) {
			const seconds = Math.max(0, Math.floor(milliseconds / 1000));
			const format = new Intl.RelativeTimeFormat(this.language, { numeric: "always", style: "short" });
			if (seconds < 60) {
				return format.format(-seconds, "second");
			}
			if (seconds < 3600) {
				return format.format(-Math.floor(seconds / 60), "minute");
			}
			if (seconds < 86400) {
				return format.format(-Math.floor(seconds / 3600), "hour");
			}
			return format.format(-Math.floor(seconds / 86400), "day");
		}

		elapsed(milliseconds) {
			const seconds = Math.max(0, Math.floor(milliseconds / 1000));
			if (seconds < 60) {
				return this.unit(seconds, "second");
			}
			if (seconds < 3600) {
				return this.unit(Math.floor(seconds / 60), "minute");
			}
			if (seconds < 86400) {
				return this.unit(Math.floor(seconds / 3600), "hour");
			}
			return this.unit(Math.floor(seconds / 86400), "day");
		}

		time(timestamp) {
			return new Intl.DateTimeFormat(this.language, { hour: "2-digit", minute: "2-digit" }).format(new Date(timestamp));
		}

		remaining(milliseconds) {
			const minutes = Math.floor(milliseconds / 60000);
			if (minutes < 1) {
				return this.t("time.underMinute", { value: this.unit(1, "minute") });
			}
			const days = Math.floor(minutes / 1440);
			const hours = Math.floor((minutes % 1440) / 60);
			const rest = minutes % 60;
			const parts = days > 0 ? [[days, "day"], [hours, "hour"]] : hours > 0 ? [[hours, "hour"], [rest, "minute"]] : [[rest, "minute"]];
			return parts.filter(([value], index) => index === 0 || value > 0).map(([value, unit]) => this.unit(value, unit)).join(" ");
		}

		moment(timestamp, now) {
			if (Math.abs(timestamp - now) < 20 * 3600000) {
				return this.time(timestamp);
			}
			return new Intl.DateTimeFormat(this.language, { weekday: "short", day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" }).format(new Date(timestamp));
		}
	}

	function loadJson(path) {
		return new Promise((resolve) => {
			const request = new XMLHttpRequest();
			request.open("GET", path);
			request.onload = () => {
				try {
					resolve(JSON.parse(request.responseText));
				} catch {
					resolve(null);
				}
			};
			request.onerror = () => resolve(null);
			request.send();
		});
	}

	async function loadTranslator(requested) {
		const catalogs = { en: await loadJson("locales/en.json") };
		let language = "en";
		for (const candidate of [].concat(requested).filter(Boolean).flatMap((value) => [value.toLowerCase(), value.toLowerCase().split(/[-_]/)[0]])) {
			if (catalogs[candidate]) {
				language = candidate;
				break;
			}
			const messages = await loadJson("locales/" + candidate + ".json");
			if (messages) {
				catalogs[candidate] = messages;
				language = candidate;
				break;
			}
		}
		return new Translator(language, catalogs);
	}

	const api = { Translator, flatten, isPlural, parameters, resolveLanguage, loadTranslator, FALLBACK };
	if (typeof module !== "undefined" && module.exports) {
		module.exports = api;
	} else {
		root.HaloI18n = api;
	}
})(typeof globalThis !== "undefined" ? globalThis : this);