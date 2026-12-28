// How far along a build is, from what cargo prints and how long the previous
// builds took. No I/O here, so it can be tested without building anything.

/** Seconds, used until a first build has been measured on this machine. */
export const DEFAULT_TIMES = { front: 8, perCrate: 0.4, final: 105 };

/** The workspace counts as two crates for cargo: the core library, then the
 *  program. */
const OWN_CRATES = 2;

/** Ready-made crates are counted almost at once: wait this long to skip them. */
const SETTLE_SECONDS = 1.5;

/** Reads "Building [===>   ] 123/514: serde, syn" as { done: 123, total: 514 }. */
export function parseCargoProgress(line) {
  const plain = line.replace(/\x1b\[[0-9;?]*[A-Za-z]/g, "");
  const match = plain.match(/Building \[[=> ]*\] (\d+)\/(\d+)/);
  return match ? { done: Number(match[1]), total: Number(match[2]) } : null;
}

/** Fraction of a phase after `elapsed` seconds: linear, then slows down
 *  without ever reaching 1 when the phase takes longer than expected. */
export function timedFraction(elapsed, expected) {
  if (expected <= 0) return 1;
  const x = Math.max(0, elapsed) / expected;
  return x < 0.8 ? x : 1 - 0.2 * Math.exp(-(x - 0.8) / 0.2);
}

/** Follows one build. Every time is in seconds since the build started. */
export class BuildProgress {
  constructor(times = {}) {
    this.expected = { ...DEFAULT_TIMES, ...times };
    this.cargoAt = null;
    this.finalAt = null;
    this.start = 0;
    this.done = 0;
    this.total = 0;
    this.shown = 0;
  }

  cargo({ done, total }, now) {
    if (this.cargoAt === null) this.cargoAt = now;
    if (now - this.cargoAt < SETTLE_SECONDS) this.start = done;
    this.done = done;
    this.total = total;
    // Only the project itself is left: long, and cargo's count stands still.
    if (total - done > OWN_CRATES) this.finalAt = null;
    else if (this.finalAt === null) this.finalAt = now;
  }

  get phase() {
    if (this.cargoAt === null) return "front";
    return this.finalAt === null ? "crates" : "final";
  }

  percent(now) {
    const { front, perCrate, final } = this.expected;
    const toBuild = Math.max(0, this.total - OWN_CRATES - this.start);
    const crates = toBuild * perCrate;
    let spent;
    if (this.phase === "front") spent = front * timedFraction(now, front);
    else if (this.phase === "crates")
      spent = front + (crates * (this.done - this.start)) / Math.max(1, toBuild);
    else spent = front + crates + final * timedFraction(now - this.finalAt, final);

    const percent = Math.floor((100 * spent) / (front + crates + final));
    this.shown = Math.max(this.shown, Math.min(99, percent));
    return this.shown;
  }

  label() {
    if (this.phase === "front") return "Préparation";
    if (this.phase === "crates")
      return `Compilation des paquets : ${this.done} sur ${this.total}`;
    return "Compilation du programme (la partie la plus longue)";
  }

  /** What to remember for next time, once the build has succeeded. A phase
   *  that didn't really run keeps its previous value. */
  measured(now) {
    const times = { ...this.expected };
    if (this.cargoAt === null) return times;
    times.front = this.cargoAt;
    if (this.finalAt === null) return times;
    const built = this.total - OWN_CRATES - this.start;
    if (built >= 20) times.perCrate = (this.finalAt - this.cargoAt) / built;
    if (now - this.finalAt >= 5) times.final = now - this.finalAt;
    return times;
  }
}
