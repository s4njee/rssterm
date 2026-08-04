#!/usr/bin/env node
/**
 * Regenerates the README screenshots from the browser demo.
 *
 *   npm run dev            # in one terminal
 *   node scripts/screenshots.mjs
 *
 * Shoots the real UI running against the in-memory demo backend
 * (`src/lib/demo.ts`), so the images cannot drift from the interface the way
 * hand-captured ones do. Each shot is a `?scene=` the demo module knows how to
 * set up.
 *
 * Drives headless Chrome over the DevTools protocol rather than its
 * `--screenshot` flag. That flag derives the viewport from `--window-size` and
 * `--force-device-scale-factor` together, and gets it wrong: the narrow shots
 * came out laid out for one width and painted at another, clipping text and
 * dropping the reader's action row. `Emulation.setDeviceMetricsOverride` states
 * the viewport outright, and the script then asserts the page agrees.
 */
import { spawn } from "node:child_process";
import { mkdir, rm, writeFile } from "node:fs/promises";

const CHROME =
  process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const BASE = process.env.BASE_URL ?? "http://localhost:1430";
const OUT = "docs/screenshots";
const PORT = 9222;

/** Retina, so the type stays crisp when GitHub scales the image down. */
const SCALE = 2;

const SHOTS = [
  { name: "reader", scene: "reader", width: 1420, height: 900 },
  { name: "hn", scene: "hn", width: 1420, height: 900 },
  { name: "search", scene: "search", width: 1420, height: 900 },
  { name: "help", scene: "help", width: 1420, height: 900 },
  { name: "settings", scene: "settings", width: 1420, height: 900 },
  { name: "narrow-list", scene: "", width: 420, height: 860 },
  { name: "narrow-reader", scene: "reader", width: 420, height: 860 },
];

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** Minimal CDP client: one socket, sequential requests, no dependencies. */
function connect(url) {
  const socket = new WebSocket(url);
  const pending = new Map();
  let nextId = 1;

  const ready = new Promise((resolve, reject) => {
    socket.addEventListener("open", resolve, { once: true });
    socket.addEventListener("error", reject, { once: true });
  });

  socket.addEventListener("message", (event) => {
    const message = JSON.parse(event.data);
    const waiter = pending.get(message.id);
    if (!waiter) return;
    pending.delete(message.id);
    message.error ? waiter.reject(new Error(message.error.message)) : waiter.resolve(message.result);
  });

  return {
    ready,
    send(method, params = {}) {
      const id = nextId++;
      socket.send(JSON.stringify({ id, method, params }));
      return new Promise((resolve, reject) => pending.set(id, { resolve, reject }));
    },
    close: () => socket.close(),
  };
}

async function main() {
  const reachable = await fetch(BASE).then(
    (r) => r.ok,
    () => false,
  );
  if (!reachable) {
    console.error(`No dev server at ${BASE} — start one with \`npm run dev\`.`);
    process.exit(1);
  }

  await rm(OUT, { recursive: true, force: true });
  await mkdir(OUT, { recursive: true });

  const chrome = spawn(CHROME, [
    "--headless=new",
    `--remote-debugging-port=${PORT}`,
    "--disable-gpu",
    "--hide-scrollbars",
    "--no-first-run",
    "--user-data-dir=/tmp/rssterm-shots",
    "about:blank",
  ]);
  chrome.on("error", (error) => {
    console.error(`Could not start Chrome: ${error.message}`);
    process.exit(1);
  });

  // Wait for the debugging endpoint rather than guessing at a delay.
  let target;
  for (let attempt = 0; attempt < 50 && !target; attempt++) {
    await sleep(100);
    target = await fetch(`http://127.0.0.1:${PORT}/json/list`)
      .then((r) => r.json())
      .then((targets) => targets.find((t) => t.type === "page"))
      .catch(() => undefined);
  }
  if (!target) throw new Error("Chrome never exposed a page target");

  const cdp = connect(target.webSocketDebuggerUrl);
  await cdp.ready;
  await cdp.send("Page.enable");
  await cdp.send("Runtime.enable");

  console.log(`Shooting ${SHOTS.length} screenshots from ${BASE}`);
  for (const { name, scene, width, height } of SHOTS) {
    await cdp.send("Emulation.setDeviceMetricsOverride", {
      width,
      height,
      deviceScaleFactor: SCALE,
      mobile: false,
    });

    const url = scene ? `${BASE}/?scene=${scene}` : BASE;
    await cdp.send("Page.navigate", { url });
    // Mount, first data load, then the scene's own delay and its follow-up.
    await sleep(1600);

    // The whole point of using CDP: confirm the page really is the size we
    // asked for, so a silently wrong viewport cannot reach the README again.
    const { result } = await cdp.send("Runtime.evaluate", {
      expression: "JSON.stringify([innerWidth, innerHeight])",
      returnByValue: true,
    });
    const [actualWidth, actualHeight] = JSON.parse(result.value);
    if (actualWidth !== width || actualHeight !== height) {
      throw new Error(
        `${name}: asked for ${width}x${height} but the page reports ${actualWidth}x${actualHeight}`,
      );
    }

    const { data } = await cdp.send("Page.captureScreenshot", { format: "png" });
    await writeFile(`${OUT}/${name}.png`, Buffer.from(data, "base64"));
    console.log(`  ${name}.png  ${width}x${height} @${SCALE}x`);
  }

  cdp.close();
  chrome.kill();
  console.log(`Done — ${OUT}/`);
}

await main();
