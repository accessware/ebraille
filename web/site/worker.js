// Checks one book, away from the page so that the page doesn't freeze. The page starts a new worker for each book.

import init, { check } from "./pkg/ebraille_web.js";

const FIELDS = ["error", "path", "line", "message", "count", "rule", "section", "url", "text"];

self.addEventListener("message", async ({ data: file }) => {
	try {
		await init();
		const bytes = new Uint8Array(await file.arrayBuffer());
		let problems;
		try {
			problems = check(file.name, bytes);
		} catch (error) {
			// The library gives a string for a file it can't read. Anything else is a fault in the checker.
			if (typeof error !== "string") throw error;
			self.postMessage({ unreadable: error });
			return;
		}
		// These are objects of the library, which can't be sent as they are.
		self.postMessage({ problems: problems.map((problem) => Object.fromEntries(FIELDS.map((field) => [field, problem[field]]))) });
	} catch (error) {
		console.error(error);
		self.postMessage({ failed: String(error) });
	}
});
