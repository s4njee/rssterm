import { mount } from "svelte";
import "./app.css";
import App from "./App.svelte";

/**
 * Boots the app, standing in a fake backend first when there is no Tauri.
 *
 * Outside Tauri nothing is behind `invoke`, so the app would come up empty.
 * The in-memory backend lets the UI run in a plain browser for screenshots and
 * for styling work without a Rust rebuild in the loop.
 *
 * Imported dynamically so it is a separate chunk the packaged app never loads,
 * and wrapped in a function rather than using top-level await, which the build
 * target does not allow.
 */
async function start() {
  if (!("__TAURI_INTERNALS__" in window)) {
    const { installDemoBackend } = await import("./lib/demo");
    installDemoBackend();
  }

  return mount(App, { target: document.getElementById("app")! });
}

export default start();
