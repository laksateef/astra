// Runs a build command with a ring that fills up in the notification area and a
// notification at the end.
//
//   node scripts/compile.mjs
//
// The ring needs Linux and a panel with StatusNotifierItem support, such as
// KDE's. Without it the build runs the same, with its output in the terminal.

import { execFile, spawn } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import { BuildProgress, parseCargoProgress, timedFraction } from "./build-progress.mjs";
import { openTrayIcon } from "./tray-icon.mjs";

// ---- To adapt to each project -------------------------------------------
/** Name shown on the icon and in the notification. */
const APP_NAME = "Astra light";
/** The build command, then its arguments. */
const COMMAND = ["cargo", "build", "--release", "--manifest-path", "rust/Cargo.toml", "-p", "astra-native"];
/** true when the command runs cargo (Rust, Tauri): the ring then follows the
 *  crate count. false otherwise: it follows the duration of the last build. */
const USES_CARGO = true;
// -------------------------------------------------------------------------

const run = promisify(execFile);
const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const timesFile = join(root, "node_modules", ".cache", "build-times.json");

/** The ring in the notification area. Null when it can't be shown. */
async function openIcon() {
  if (process.platform !== "linux") return null;
  try {
    return await openTrayIcon(`Compilation d'${APP_NAME}`);
  } catch (error) {
    console.error(`Pas d'icône de progression : ${error.message}`);
    return null;
  }
}

async function notify(title, body, urgency = "normal") {
  try {
    await run("notify-send", ["-a", APP_NAME, "-u", urgency, title, body], { timeout: 5_000 });
  } catch {
    // No notification service: the terminal already has the result.
  }
}

function readTimes() {
  try {
    const saved = JSON.parse(readFileSync(timesFile, "utf8"));
    return Object.fromEntries(
      Object.entries(saved).filter(([, value]) => Number.isFinite(value) && value > 0),
    );
  } catch {
    return {};
  }
}

const env = { ...process.env };
if (USES_CARGO) {
  env.CARGO_TERM_PROGRESS_WHEN = "always";
  env.CARGO_TERM_PROGRESS_WIDTH = "100";
}

const started = Date.now();
const seconds = () => (Date.now() - started) / 1000;
const times = readTimes();
const progress = new BuildProgress(times);
const icon = await openIcon();

const child = spawn(COMMAND[0], COMMAND.slice(1), {
  cwd: root,
  env,
  stdio: ["ignore", "pipe", "pipe"],
});

for (const [stream, out] of [
  [child.stdout, process.stdout],
  [child.stderr, process.stderr],
]) {
  let rest = "";
  stream.setEncoding("utf8");
  stream.on("data", (chunk) => {
    const pieces = (rest + chunk).split(/(?<=[\r\n])/);
    rest = /[\r\n]$/.test(pieces.at(-1)) ? "" : pieces.pop();
    for (const piece of pieces) {
      const count = USES_CARGO ? parseCargoProgress(piece) : null;
      if (count) progress.cargo(count, seconds());
      // Redrawn progress lines only make sense in a terminal, not in a log.
      if (!count || out.isTTY) out.write(piece);
    }
  });
  stream.on("end", () => out.write(rest));
}

const timer = setInterval(() => {
  if (USES_CARGO) icon?.update(progress.percent(seconds()), progress.label());
  else
    icon?.update(
      Math.floor(99 * timedFraction(seconds(), times.total ?? 60)),
      "Compilation en cours",
    );
}, 500);

for (const signal of ["SIGINT", "SIGTERM"]) process.on(signal, () => child.kill(signal));

const code = await new Promise((resolve) => {
  child.on("error", (error) => {
    console.error(error.message);
    resolve(1);
  });
  child.on("close", (status) => resolve(status ?? 1));
});

clearInterval(timer);
icon?.close();

const total = Math.round(seconds());
const duration = total < 60 ? `${total} s` : `${Math.floor(total / 60)} min ${total % 60} s`;
if (code === 0) {
  try {
    mkdirSync(dirname(timesFile), { recursive: true });
    const measured = USES_CARGO ? progress.measured(seconds()) : { total: seconds() };
    writeFileSync(timesFile, JSON.stringify(measured));
  } catch {
    // Only makes the next estimate less accurate.
  }
  console.log(`${APP_NAME} compilé en ${duration}.`);
  await notify(`${APP_NAME} est compilé`, `Terminé en ${duration}.`);
} else {
  console.error(`La compilation a échoué après ${duration}.`);
  await notify(`La compilation d'${APP_NAME} a échoué`, `Arrêt après ${duration}.`, "critical");
}
process.exitCode = code;
