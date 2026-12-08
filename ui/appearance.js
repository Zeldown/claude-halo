(function (root) {
	function light(theme) {
		if (theme === "light" || theme === "dark") {
			return theme === "light";
		}
		return Boolean(root.matchMedia && root.matchMedia("(prefers-color-scheme: light)").matches);
	}

	function apply(values, options) {
		const settings = options || {};
		const target = settings.target || document.documentElement;
		if (!values) {
			return;
		}
		const themed = settings.themed !== false;
		const isLight = themed && light(values.theme);
		if (themed && settings.target === undefined) {
			if (values.theme === "light" || values.theme === "dark") {
				target.dataset.theme = values.theme;
			} else {
				delete target.dataset.theme;
			}
		}
		if (values.accent) {
			target.style.setProperty("--accent", isLight ? values.accentLight || values.accent : values.accent);
		}
		target.classList.toggle("translucent", values.barBackground === "translucent");
	}

	root.HaloAppearance = { apply, light };
})(typeof globalThis !== "undefined" ? globalThis : this);