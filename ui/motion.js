(function (root) {
	const MOTION = {
		quick: 120,
		base: 180,
		slow: 240,
		ease: "cubic-bezier(0.2, 0.8, 0.2, 1)",
		exit: "cubic-bezier(0.4, 0, 1, 1)",
		spring: "cubic-bezier(0.34, 1.36, 0.64, 1)",
		stagger: 14
	};

	let sounds = false;
	let audio = null;

	function setSounds(enabled) {
		sounds = Boolean(enabled);
	}

	function sound(kind) {
		if (!sounds || typeof root.AudioContext !== "function") {
			return;
		}
		try {
			audio = audio || new root.AudioContext();
			const notes = kind === "error" ? [[196, 0], [147, 0.07]] : [[660, 0], [880, 0.06]];
			for (const [frequency, at] of notes) {
				const oscillator = audio.createOscillator();
				const gain = audio.createGain();
				const start = audio.currentTime + at;
				oscillator.type = "sine";
				oscillator.frequency.value = frequency;
				gain.gain.setValueAtTime(0, start);
				gain.gain.linearRampToValueAtTime(0.05, start + 0.01);
				gain.gain.exponentialRampToValueAtTime(0.0001, start + 0.14);
				oscillator.connect(gain).connect(audio.destination);
				oscillator.start(start);
				oscillator.stop(start + 0.16);
			}
		} catch {
			audio = null;
		}
	}

	function still() {
		return Boolean(root.matchMedia && root.matchMedia("(prefers-reduced-motion: reduce)").matches);
	}

	function play(element, frames, duration, easing, delay) {
		if (!element || typeof element.animate !== "function") {
			return null;
		}
		if (still()) {
			const fade = frames.filter((frame) => "opacity" in frame).map((frame) => ({ opacity: frame.opacity }));
			return fade.length > 1 ? element.animate(fade, { duration: MOTION.quick, easing: "linear", delay: delay || 0, fill: "backwards" }) : null;
		}
		return element.animate(frames, { duration, easing: easing || MOTION.ease, delay: delay || 0, fill: "backwards" });
	}

	function appear(element) {
		return play(element, [{ opacity: 0, transform: "translateY(-4px) scale(0.98)" }, { opacity: 1, transform: "none" }], MOTION.base);
	}

	function shake(element) {
		sound("error");
		if (element) {
			element.classList.add("motion-shaking");
			setTimeout(() => element.classList.remove("motion-shaking"), 360);
		}
		if (still()) {
			return play(element, [{ opacity: 0.6 }, { opacity: 1 }], MOTION.quick);
		}
		return play(element, [{ transform: "translateX(0)" }, { transform: "translateX(-6px)" }, { transform: "translateX(5px)" }, { transform: "translateX(-3px)" }, { transform: "translateX(2px)" }, { transform: "translateX(0)" }], 320, "ease-out");
	}

	function stagger(elements) {
		elements.forEach((element, index) => play(element, [{ opacity: 0, transform: "translateY(3px)" }, { opacity: 1, transform: "none" }], MOTION.base, MOTION.ease, Math.min(index, 10) * MOTION.stagger));
	}

	function check() {
		return "<svg class=\"icon motion-check\" viewBox=\"0 0 16 16\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.8\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\"><path d=\"M3.25 8.4 L6.5 11.5 L12.75 4.75\" pathLength=\"1\" stroke-dasharray=\"1\" stroke-dashoffset=\"0\"/></svg>";
	}

	function confirm(chosen, others) {
		return new Promise((done) => {
			if (!chosen) {
				done();
				return;
			}
			sound("confirm");
			chosen.classList.add("motion-chosen");
			const mark = document.createElement("span");
			mark.className = "motion-mark";
			mark.innerHTML = check();
			chosen.appendChild(mark);
			const path = mark.querySelector("path");
			if (path && !still()) {
				path.animate([{ strokeDashoffset: 1 }, { strokeDashoffset: 0 }], { duration: MOTION.base, easing: MOTION.ease, fill: "backwards" });
			}
			play(chosen, [{ transform: "scale(1)" }, { transform: "scale(0.97)" }, { transform: "scale(1)" }], MOTION.slow, MOTION.spring);
			(others || []).forEach((element, index) => play(element, [{ opacity: 1 }, { opacity: 0.35 }], MOTION.base, MOTION.exit, index * MOTION.stagger));
			(others || []).forEach((element) => {
				element.style.opacity = "0.35";
			});
			setTimeout(done, still() ? MOTION.quick : MOTION.slow + 40);
		});
	}

	function glide(container, selected, previousTop) {
		if (!container || !selected) {
			return null;
		}
		let marker = container.querySelector(":scope > .motion-glide");
		if (!marker) {
			marker = document.createElement("div");
			marker.className = "motion-glide";
			container.prepend(marker);
		}
		const top = selected.offsetTop;
		marker.style.transform = "translateY(" + top + "px)";
		marker.style.height = selected.offsetHeight + "px";
		if (previousTop !== null && previousTop !== undefined && previousTop !== top) {
			play(marker, [{ transform: "translateY(" + previousTop + "px)" }, { transform: "translateY(" + top + "px)" }], MOTION.quick);
		}
		return top;
	}

	function roll(element, from, to, format) {
		if (!element || from === to || still()) {
			if (element) {
				element.textContent = format(to);
			}
			return;
		}
		const started = performance.now();
		const step = (now) => {
			const progress = Math.min(1, (now - started) / MOTION.slow);
			const eased = 1 - Math.pow(1 - progress, 3);
			element.textContent = format(from + (to - from) * eased);
			if (progress < 1) {
				requestAnimationFrame(step);
			}
		};
		requestAnimationFrame(step);
	}

	const NAVIGATION = ["Tab", "ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "Home", "End", "PageUp", "PageDown"];

	if (root.document) {
		root.addEventListener("keydown", (event) => {
			if (NAVIGATION.includes(event.key)) {
				root.document.documentElement.classList.add("keys");
			}
		}, true);
		root.addEventListener("pointerdown", () => root.document.documentElement.classList.remove("keys"), true);
	}

	root.HaloMotion = { MOTION, still, play, appear, shake, stagger, confirm, glide, roll, check, setSounds, sound };
})(typeof globalThis !== "undefined" ? globalThis : this);