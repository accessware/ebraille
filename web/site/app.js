// The page. The checking is done in worker.js.

const $ = (id) => document.getElementById(id);

let worker;
/** The report as text, for copying and saving. */
let report = "";
let bookName = "";

const counted = (count, noun) => `${count} ${noun}${count === 1 ? "" : "s"}`;

function say(message) {
	$("status").textContent = message;
}

function element(name, text) {
	const made = document.createElement(name);
	made.textContent = text;
	return made;
}

function item({ error, line, message, count, section, url }) {
	const made = document.createElement("li");
	const where = line === undefined ? "" : `, line ${line}`;
	const times = count > 1 ? `, ${count} times` : "";
	const link = element("a", `Section ${section}`);
	link.href = url;
	made.append(element("strong", `${error ? "Error" : "Warning"}${where}:`), ` ${message}${times}. `, link);
	return made;
}

function showProblems(name, problems) {
	const errors = problems.filter(({ error }) => error).length;
	const totals = `${counted(errors, "error")}, ${counted(problems.length - errors, "warning")}`;
	const summary = problems.length === 0 ? "No eBraille problems found" : totals;
	report = [name, ...problems.map(({ text }) => text), totals, ""].join("\n");
	bookName = name;

	const files = new Map();
	for (const problem of problems) {
		if (!files.has(problem.path)) files.set(problem.path, []);
		files.get(problem.path).push(problem);
	}
	const sections = [...files].flatMap(([path, found]) => {
		const list = document.createElement("ul");
		// Errors first. The order is otherwise the library's.
		list.append(...found.toSorted((a, b) => b.error - a.error).map(item));
		return [element("h3", path), list];
	});
	$("summary").textContent = `${name}: ${summary}.`;
	$("problems").replaceChildren(...sections);
	$("results").hidden = false;
	say(`${name}: ${summary}.`);
}

function start(file) {
	worker?.terminate();
	$("results").hidden = true;
	say(`Checking ${file.name}…`);
	const current = new Worker("worker.js", { type: "module" });
	worker = current;
	const finish = (show) => {
		current.terminate();
		if (worker !== current) return;
		worker = undefined;
		show();
	};
	const failed = () => say(`The checker stopped because of a fault in it, so ${file.name} wasn't checked. Please report the problem on GitHub.`);
	current.addEventListener("message", ({ data }) => {
		finish(() => {
			if (data.problems) showProblems(file.name, data.problems);
			else if (data.unreadable) say(`${file.name} can't be read: ${data.unreadable}.`);
			else failed();
		});
	});
	current.addEventListener("error", (event) => {
		console.error(event);
		finish(failed);
	});
	current.postMessage(file);
}

$("file").addEventListener("change", ({ target }) => {
	const [file] = target.files;
	if (file) start(file);
	// So that choosing the same file again, after fixing it, checks it again.
	target.value = "";
});

document.addEventListener("dragover", (event) => event.preventDefault());
document.addEventListener("drop", (event) => {
	event.preventDefault();
	const [file] = event.dataTransfer.files;
	if (file) start(file);
});

$("copy").addEventListener("click", async () => {
	try {
		await navigator.clipboard.writeText(report);
		say("Report copied.");
	} catch {
		say("The browser didn't allow copying. Save the report instead.");
	}
});

$("save").addEventListener("click", () => {
	const link = document.createElement("a");
	link.href = URL.createObjectURL(new Blob([report], { type: "text/plain" }));
	link.download = `${bookName}-report.txt`;
	link.click();
	setTimeout(() => URL.revokeObjectURL(link.href), 60_000);
});

$("file").disabled = false;
