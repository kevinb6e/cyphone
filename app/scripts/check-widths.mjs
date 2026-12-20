// Width harness: "no horizontal scrolling from 960 to 1920 px" (ui-shell spec).
//
// The window is a desktop window now, so the range is 960–1920 rather than the
// 320–1440 a 340px phone column needed.
//
// Drives headless Chrome over the DevTools protocol so it needs no dependency —
// Node 24 ships fetch and WebSocket, which is all CDP needs. Reads the real app
// from APP_URL (a vite dev server), so it measures the shell as shipped.
//
//   APP_URL=http://localhost:5199/ node scripts/check-widths.mjs
//
// Exits non-zero if any width scrolls sideways, if the sidebar is pushed out of
// reach, or if the shell does not start at the top of the window.
//
// The last one is not hypothetical: a `<defs>` sprite sitting in the body's
// flow — because the global `svg` sizing rule beat its width/height attributes
// — pushed the whole shell down 23px, so `height: 100vh` overran the bottom
// and the pinned sidebar entry hung outside the window.

import { spawn } from "node:child_process";
import { existsSync } from "node:fs";

const APP_URL = process.env.APP_URL ?? "http://localhost:5199/";
const SIZES = [
  [960, 620], // the configured minimum
  [1000, 700],
  [1099, 700],
  [1100, 700],
  [1180, 760], // the configured default
  [1440, 900],
  [1920, 1080],
];
const PORT = 9333;

const CANDIDATES = [
  process.env.CHROME,
  `${process.env.HOME}/.cache/ms-playwright/chromium-1243/chrome-linux64/chrome`,
  "/usr/bin/chromium",
  "/usr/bin/google-chrome",
].filter(Boolean);

const chromePath = CANDIDATES.find((p) => existsSync(p));
if (!chromePath) {
  console.error("no chromium found; set CHROME=/path/to/chrome");
  process.exit(2);
}

const chrome = spawn(
  chromePath,
  [
    "--headless=new",
    "--disable-gpu",
    "--no-first-run",
    "--no-default-browser-check",
    `--remote-debugging-port=${PORT}`,
    "--user-data-dir=/tmp/softphone-widths-profile",
    "about:blank",
  ],
  { stdio: "ignore" },
);

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/// The debugger takes a moment to bind; poll rather than guess a sleep.
async function debuggerUrl() {
  for (let i = 0; i < 60; i++) {
    try {
      const r = await fetch(`http://127.0.0.1:${PORT}/json/version`);
      if (r.ok) return (await r.json()).webSocketDebuggerUrl;
    } catch {
      /* not up yet */
    }
    await sleep(100);
  }
  throw new Error("chrome debugger never came up");
}

function connect(url) {
  const ws = new WebSocket(url);
  const pending = new Map();
  let next = 1;
  ws.addEventListener("message", (e) => {
    const msg = JSON.parse(e.data);
    const p = pending.get(msg.id);
    if (!p) return;
    pending.delete(msg.id);
    msg.error ? p.reject(new Error(msg.error.message)) : p.resolve(msg.result);
  });
  const ready = new Promise((res, rej) => {
    ws.addEventListener("open", res);
    ws.addEventListener("error", rej);
  });
  const send = (method, params = {}, sessionId) =>
    new Promise((resolve, reject) => {
      const id = next++;
      pending.set(id, { resolve, reject });
      ws.send(JSON.stringify({ id, method, params, sessionId }));
    });
  return { ws, ready, send };
}

/// Measurements run in the page. Everything the task asks about is here:
/// sideways scroll on the document, and whether the tab bar is still reachable.
const PROBE = `(() => {
  const de = document.documentElement;
  const bar = document.getElementById("sidebar");
  const r = bar ? bar.getBoundingClientRect() : null;
  const app = document.getElementById("app");
  const pin = document.querySelector("#side-pin .side-item:last-of-type");
  // The compact rail reveals a section's label outside the sidebar on hover
  // and on focus. Reach it the way a keyboard user does, then see whether the
  // sidebar clips it — a clipped label is what made the pinned entry look
  // like it sat outside the window.
  if (pin) pin.focus();
  const pinLabel = pin ? pin.querySelector(".side-label") : null;
  const sbcs = bar ? getComputedStyle(bar) : null;
  return JSON.stringify({
    scrollWidth: de.scrollWidth,
    clientWidth: de.clientWidth,
    bodyScrollWidth: document.body.scrollWidth,
    appTop: app ? Math.round(app.getBoundingClientRect().top) : null,
    appBottom: app ? Math.round(app.getBoundingClientRect().bottom) : null,
    pinBottom: pin ? Math.round(pin.getBoundingClientRect().bottom) : null,
    pinLabelRight: pinLabel ? Math.round(pinLabel.getBoundingClientRect().right) : null,
    pinLabelVisible: pinLabel ? getComputedStyle(pinLabel).opacity !== "0" : null,
    // Whether the label can actually paint: a sidebar with any non-visible
    // overflow clips whatever a section reveals outside it.
    sidebarOverflowX: sbcs ? sbcs.overflowX : null,
    navRight: r ? Math.round(r.right) : null,
    navVisible: r ? r.width > 0 && r.left >= 0 : false,
    innerHeight: window.innerHeight,
  });
})()`;

const verdict = (r) => {
  if (r.ok) return "ok";
  if (r.overflows) return "SIDEWAYS SCROLL";
  if (r.shifted) return `SHELL STARTS AT ${r.appTop}`;
  if (r.belowFold) return "PINNED ENTRY BELOW FOLD";
  if (r.labelClipped) return "SECTION LABEL CLIPPED";
  if (!r.navVisible) return "SIDEBAR UNREACHABLE";
  return "SIDEBAR CLIPPED";
};

/// Measures the sidebar's state and every section label, each revealed the way
/// a keyboard user reaches it. A collapsed rail must leave no section
/// unreachable and no label outside the window (ui-shell spec).
const TOGGLE_PROBE = `(() => {
  const de = document.documentElement;
  const app = document.getElementById("app");
  const bar = document.getElementById("sidebar");
  const btn = document.getElementById("btn-sidebar-toggle");
  const items = [...document.querySelectorAll(".side-item")];
  let worstLabelRight = 0;
  let labelsHidden = 0;
  let labelsOutside = 0;
  for (const it of items) {
    it.focus();
    const label = it.querySelector(".side-label");
    if (!label) continue;
    if (getComputedStyle(label).opacity === "0") labelsHidden++;
    const right = label.getBoundingClientRect().right;
    worstLabelRight = Math.max(worstLabelRight, right);
    if (right > window.innerWidth + 0.5) labelsOutside++;
  }
  return JSON.stringify({
    collapsed: app.classList.contains("collapsed"),
    scrollWidth: de.scrollWidth,
    clientWidth: de.clientWidth,
    sidebarWidth: bar ? Math.round(bar.getBoundingClientRect().width) : null,
    items: items.length,
    labelsHidden,
    labelsOutside,
    worstLabelRight: Math.round(worstLabelRight),
    ariaExpanded: btn ? btn.getAttribute("aria-expanded") : null,
  });
})()`;

/// Each case ends with the sidebar in a known state, reached by the control
/// rather than by the width -- which is the point: the toggle has to be the
/// thing that decides, in both directions.
const TOGGLE_CASES = [
  { width: 1440, height: 900, reload: true, click: true, expect: true, what: "collapse when wide" },
  { width: 960, height: 620, reload: true, click: true, expect: false, what: "expand when narrow" },
  { width: 1440, height: 900, reload: true, click: true, expect: true, what: "collapse again" },
  // No reload and no click: the window resize alone must not reverse the
  // user's explicit choice.
  { width: 960, height: 620, reload: false, click: false, expect: true, what: "choice survives resize" },
];

const main = async () => {
  const { ready, send } = connect(await debuggerUrl());
  await ready;

  const { targetId } = await send("Target.createTarget", { url: APP_URL });
  const { sessionId } = await send("Target.attachToTarget", {
    targetId,
    flatten: true,
  });
  await send("Page.enable", {}, sessionId);
  await send("Runtime.enable", {}, sessionId);
  await sleep(1200); // let the module graph load and first render settle

  let bad = 0;
  const rows = [];
  for (const [width, height] of SIZES) {
    await send(
      "Emulation.setDeviceMetricsOverride",
      { width, height, deviceScaleFactor: 1, mobile: false },
      sessionId,
    );
    await sleep(120);
    const { result } = await send(
      "Runtime.evaluate",
      { expression: PROBE, returnByValue: true },
      sessionId,
    );
    const m = JSON.parse(result.value);
    const overflows = m.scrollWidth > m.clientWidth;
    const clipped = m.navRight !== null && m.navRight > width + 0.5;
    // The shell has to start at the top of the window and the pinned sidebar
    // entry has to sit inside it, or the bottom of the window is unusable.
    const shifted = m.appTop !== null && m.appTop !== 0;
    const belowFold = m.pinBottom !== null && m.pinBottom > height + 0.5;
    // The label is meant to sit outside the compact rail. It is clipped when
    // it does and the rail cannot paint it — which any non-visible overflow on
    // the sidebar forces, because `overflow-y: auto` computes `overflow-x` to
    // `auto` as well.
    const labelClipped =
      m.pinLabelVisible === true &&
      m.pinLabelRight !== null &&
      m.navRight !== null &&
      m.pinLabelRight > m.navRight &&
      m.sidebarOverflowX !== "visible";
    const ok =
      !overflows && !clipped && m.navVisible && !shifted && !belowFold && !labelClipped;
    if (!ok) bad++;
    rows.push({ width, height, ...m, overflows, clipped, shifted, belowFold, labelClipped, ok });
  }

  console.log(`app: ${APP_URL}`);
  console.log("width  scrollW  clientW  navRight  appTop  pinBot  labelR  verdict");
  for (const r of rows) {
    console.log(
      `${String(r.width).padEnd(6)} ${String(r.scrollWidth).padEnd(8)} ${String(
        r.clientWidth,
      ).padEnd(8)} ${String(r.navRight).padEnd(9)} ${String(r.appTop).padEnd(7)} ${String(
        r.pinBottom,
      ).padEnd(7)} ${String(r.pinLabelRight).padEnd(7)} ${verdict(r)}`,
    );
  }
  console.log(bad === 0 ? `\nall ${SIZES.length} sizes pass` : `\n${bad} size(s) fail`);

  // --- the collapse control -------------------------------------------------
  //
  // The size loop above leaves the control untouched, so it exercises the
  // default (follow the window). These cases exercise the toggle itself, and
  // clear storage first so each one starts from a known state.
  console.log("\ncollapse control");
  console.log("width  case                    sidebar  labels  worstR  verdict");
  let toggleBad = 0;
  for (const c of TOGGLE_CASES) {
    await send(
      "Emulation.setDeviceMetricsOverride",
      { width: c.width, height: c.height, deviceScaleFactor: 1, mobile: false },
      sessionId,
    );
    if (c.reload) {
      await send(
        "Runtime.evaluate",
        { expression: "localStorage.clear()", returnByValue: true },
        sessionId,
      );
      await send("Page.reload", {}, sessionId);
      await sleep(900);
    } else {
      await sleep(250); // let the resize listener run
    }
    if (c.click) {
      await send(
        "Runtime.evaluate",
        { expression: 'document.getElementById("btn-sidebar-toggle").click()', returnByValue: true },
        sessionId,
      );
      await sleep(150);
    }
    const { result } = await send(
      "Runtime.evaluate",
      { expression: TOGGLE_PROBE, returnByValue: true },
      sessionId,
    );
    const m = JSON.parse(result.value);
    const overflows = m.scrollWidth > m.clientWidth;
    const wrongState = m.collapsed !== c.expect;
    const labelsLost = m.labelsHidden > 0 || m.labelsOutside > 0 || m.items === 0;
    const ariaWrong = m.ariaExpanded !== String(!c.expect);
    const ok = !overflows && !wrongState && !labelsLost && !ariaWrong;
    if (!ok) toggleBad++;
    const verdict = ok
      ? "ok"
      : overflows
        ? "SIDEWAYS SCROLL"
        : wrongState
          ? `EXPECTED ${c.expect ? "collapsed" : "expanded"}`
          : ariaWrong
            ? `ARIA SAYS ${m.ariaExpanded}`
            : "SECTION UNREACHABLE";
    console.log(
      `${String(c.width).padEnd(6)} ${c.what.padEnd(23)} ${String(m.sidebarWidth).padEnd(
        8,
      )} ${String(m.labelsHidden).padEnd(7)} ${String(m.worstLabelRight).padEnd(7)} ${verdict}`,
    );
  }
  console.log(toggleBad === 0 ? `all ${TOGGLE_CASES.length} toggle cases pass` : `${toggleBad} toggle case(s) fail`);

  const failed = bad + toggleBad;
  chrome.kill();
  process.exit(failed === 0 ? 0 : 1);
};

main().catch((e) => {
  console.error(e.message);
  chrome.kill();
  process.exit(2);
});
