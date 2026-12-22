#!/usr/bin/env node
// Plays a meeting's recording on the real page, in a real browser.
//
//   node tests/page/audio.mjs [path to zone]     (default: target/debug/zone)
//
// Starts a `zone serve` of its own in a temporary folder, sends it the tone meeting in this
// folder with the fake phone, opens the page in headless Chrome and clicks each turn's time.
// For every turn it checks where playback starts, that the turn's own tone is then heard at
// the turn's time, and that the turn is marked. It needs Node 22 and Chrome (or CHROME=path).
// Nothing here is anybody's words: the recording is tones made by the phone's own encoder
// from ZoneCore's MeetingAudioFixture.

import { spawn, execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, existsSync, rmSync, mkdirSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const zone = resolve(process.argv[2] || join(here, "..", "..", "target", "debug", process.platform === "win32" ? "zone.exe" : "zone"));
const TIMED = "FA4E0000-0000-4000-8000-0000000A0D10";
const PLAIN = "FA4E0000-0000-4000-8000-0000000A0D11";
// Each turn's start in seconds and the pitch of the tone it opens with (MeetingAudioFixture).
const TURNS = [[0.5, 440], [2.75, 587], [5.1, 698], [7.45, 880], [9.9, 1047], [12.0, 1319]];
const LEAD_IN = 0.25;

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
const failures = [];
const check = (ok, what) => { console.log((ok ? "ok    " : "FAIL  ") + what); if (!ok) failures.push(what); };
async function until(what, probe, ms = 15000) {
  const end = Date.now() + ms;
  for (;;) {
    const value = await probe();
    if (value) return value;
    if (Date.now() > end) throw new Error("timed out waiting for " + what);
    await sleep(50);
  }
}

function chromePath() {
  const candidates = [process.env.CHROME, "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome", "/Applications/Chromium.app/Contents/MacOS/Chromium",
    "/usr/bin/google-chrome", "/usr/bin/chromium", "/usr/bin/chromium-browser", "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe"];
  const found = candidates.find((path) => path && existsSync(path));
  if (!found) throw new Error("no Chrome found: set CHROME to its path");
  return found;
}

const root = mkdtempSync(join(tmpdir(), "zone-page-"));
const home = join(root, "home"), zoneHome = join(root, "zone-home");
mkdirSync(home);
const env = { ...process.env, ZONE_HOME: zoneHome, HOME: home, USERPROFILE: home, APPDATA: join(home, "AppData", "Roaming"), LOCALAPPDATA: join(home, "AppData", "Local"),
  XDG_CONFIG_HOME: join(home, ".config"), XDG_DATA_HOME: join(home, ".local", "share"), ZONE_NAME: "Test Computer", ZONE_NO_UPDATE_CHECK: "1" };
delete env.ZONE_PORT;
const run = (...args) => execFileSync(zone, args, { env, encoding: "utf8" });
const children = [];
let failed = null;

try {
  // A daemon of its own, on a port of its own.
  children.push(spawn(zone, ["serve", "--port", "0", "--quiet"], { env, stdio: "ignore" }));
  const info = await until("zone serve", () => { try { return JSON.parse(readFileSync(join(zoneHome, "daemon.json"), "utf8")); } catch (_) { return null; } }, 30000);
  const port = info.http_port;
  const link = info.bound_sockets.find((s) => s.startsWith("0.0.0.0:") || s.startsWith("127.0.0.1:")).split(":").pop();

  // The phone: the two meetings' words first, then the recording of each.
  const pair = JSON.parse(run("pair", "--json")).url;
  const recording = join(here, "two-part-meeting.m4a");
  const sent = JSON.parse(run("dev", "fake-phone", "--url", pair, "--identity", join(home, "phone.json"), "--addr", "127.0.0.1:" + link,
    "--file", join(here, "two-part-meeting.jsonl"), "--audio", TIMED + "=" + recording, "--audio", PLAIN + "=" + recording));
  check(sent.audio.files.length === 2 && sent.audio.files.every((file) => file.done), "the fake phone sent both recordings whole");
  if (failures.length) console.log(JSON.stringify(sent, null, 1));

  // The browser.
  const profile = join(root, "chrome");
  children.push(spawn(chromePath(), ["--headless=new", "--remote-debugging-port=0", "--user-data-dir=" + profile, "--no-first-run", "--no-default-browser-check",
    "--disable-extensions", "--window-size=1100,900", "about:blank"], { stdio: "ignore" }));
  const active = await until("Chrome", () => { try { return readFileSync(join(profile, "DevToolsActivePort"), "utf8").trim().split("\n"); } catch (_) { return null; } }, 30000);
  const socket = new WebSocket("ws://127.0.0.1:" + active[0] + active[1]);
  await new Promise((open, bad) => { socket.onopen = open; socket.onerror = () => bad(new Error("cannot reach Chrome")); });
  let next = 0;
  const waiting = new Map(), responses = [];
  socket.onmessage = (event) => {
    const message = JSON.parse(event.data);
    if (message.id && waiting.has(message.id)) {
      const [done, bad] = waiting.get(message.id); waiting.delete(message.id);
      message.error ? bad(new Error(message.error.message)) : done(message.result);
    } else if (message.method === "Network.responseReceived" && message.params.response.url.includes("/api/audio")) {
      responses.push(message.params.response);
    }
  };
  const send = (method, params = {}, sessionId) => new Promise((done, bad) => { const id = ++next; waiting.set(id, [done, bad]); socket.send(JSON.stringify({ id, method, params, sessionId })); });
  const { targetId } = await send("Target.createTarget", { url: "about:blank" });
  const { sessionId } = await send("Target.attachToTarget", { targetId, flatten: true });
  const cdp = (method, params) => send(method, params, sessionId);
  await cdp("Page.enable"); await cdp("Runtime.enable"); await cdp("Network.enable");
  const js = async (expression) => {
    const out = await cdp("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true });
    if (out.exceptionDetails) throw new Error("page script failed: " + (out.exceptionDetails.exception?.description || out.exceptionDetails.text));
    return out.result.value;
  };
  // A click as a person makes one: the mouse, on the middle of the element.
  const click = async (selector, index = 0) => {
    const box = await js(`(() => { const e = document.querySelectorAll(${JSON.stringify(selector)})[${index}]; e.scrollIntoView({ block: "center" }); const r = e.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`);
    for (const type of ["mousePressed", "mouseReleased"]) await cdp("Input.dispatchMouseEvent", { type, x: box.x, y: box.y, button: "left", clickCount: 1 });
  };

  // `zone open` unlocks the page. Then the meeting with times.
  await cdp("Page.navigate", { url: run("open", "--print").trim() });
  await until("the page", () => js(`document.readyState === "complete" && !!document.querySelector("#view, main, article, nav")`));
  await js(`location.hash = "#/meeting/${TIMED}"`);
  await until("the meeting's turns", () => js(`document.querySelectorAll(".turn .sp button.at").length === ${TURNS.length} && !!document.querySelector("#playerSlot audio")`));
  check(true, "the meeting shows a player and a play button on each of its " + TURNS.length + " turns");
  check(await js(`document.querySelectorAll(".turn.now").length`) === 0, "no turn is marked before anything is played");

  // What the browser's decoder makes of the file: each turn's tone starts at the turn's time.
  // The tone is loud (0.6 of full scale) after a quiet lead, so its first loud sample is its start.
  const decoded = await js(`(async () => {
    const bytes = await (await fetch("/api/audio?id=${TIMED}")).arrayBuffer();
    const sound = await new OfflineAudioContext(1, 1, 16000).decodeAudioData(bytes), x = sound.getChannelData(0);
    const onsets = ${JSON.stringify(TURNS.map(([start]) => start))}.map((start) => { let i = Math.round((start - 0.3) * 16000); while (i < x.length && Math.abs(x[i]) < 0.25) i++; return i / 16000; });
    return { seconds: sound.duration, onsets };
  })()`);
  for (const [index, [start]] of TURNS.entries()) {
    check(Math.abs(decoded.onsets[index] - start) < 0.02, "turn " + (index + 1) + ": the browser decodes its tone at " + decoded.onsets[index].toFixed(3) + " s, and the transcript says " + start.toFixed(2) + " s");
  }
  check(Math.abs(decoded.seconds - 13.24) < 0.2, "the browser reads the recording as " + decoded.seconds.toFixed(2) + " s long (the meeting is 13.24 s)");

  // Listen to what the player plays: the loudest pitch, with the player's own clock beside it.
  await cdp("Runtime.evaluate", { userGesture: true, expression: `(() => {
    const audio = document.querySelector("#playerSlot audio"); audio.zoneTest = "the one player";
    const context = new AudioContext(), analyser = context.createAnalyser();
    analyser.fftSize = 2048; analyser.smoothingTimeConstant = 0;
    context.createMediaElementSource(audio).connect(analyser); analyser.connect(context.destination);
    const bins = new Float32Array(analyser.frequencyBinCount);
    window.zoneHeard = []; window.zoneSeeked = [];
    audio.addEventListener("seeked", () => window.zoneSeeked.push(audio.currentTime));
    setInterval(() => {
      if (audio.paused) return;
      analyser.getFloatFrequencyData(bins);
      let best = 0; for (let i = 1; i < bins.length; i++) if (bins[i] > bins[best]) best = i;
      window.zoneHeard.push([audio.currentTime, best * context.sampleRate / analyser.fftSize, bins[best]]);
    }, 10);
    return context.resume();
  })()`, awaitPromise: true });

  for (const [index, [start, pitch]] of TURNS.entries()) {
    await js(`window.zoneHeard.length = 0; window.zoneSeeked.length = 0`);
    await click(".turn .sp button.at", index);
    await until("turn " + (index + 1) + " to play", () => js(`(() => { const a = document.querySelector("#playerSlot audio"); return !a.paused && a.currentTime > ${start + 0.3}; })()`));
    const seeked = await js(`window.zoneSeeked[0]`), heard = await js(`window.zoneHeard`);
    const name = "turn " + (index + 1) + " (" + start.toFixed(2) + " s)";
    check(Math.abs(seeked - Math.max(0, start - LEAD_IN)) < 0.03, name + ": playback starts at " + seeked.toFixed(3) + " s, a quarter second before its first word");
    check(seeked <= start && start - seeked <= 0.5, name + ": that is within half a second of its first word, and not after it");
    // The turn's own tone: loud, and within 4% of its pitch (the analyser's bins are 23 Hz wide).
    const tone = heard.filter(([, hz, level]) => level > -45 && Math.abs(hz - pitch) / pitch < 0.04 + 24 / pitch);
    const first = tone.length ? tone[0][0] : NaN;
    // This path hears late: the analyser gets the sound about 0.15 s after the player's
    // clock says it played. The exact time is the decoder check above. This one shows that a
    // click really leads into the turn's own tone, straight after the lead-in.
    check(tone.length > 0 && first > start - 0.06 && first < start + 0.3, name + ": its " + pitch + " Hz tone is first heard at " + first.toFixed(3) + " s of the recording");
    const early = heard.filter(([at, hz, level]) => at < start - 0.06 && level > -45 && Math.abs(hz - pitch) / pitch < 0.04 + 24 / pitch);
    check(early.length === 0, name + ": the tone is not heard before the turn's time");
    const marked = await js(`(() => { const rows = [...document.querySelectorAll(".turn")]; const now = rows.filter((row) => row.classList.contains("now")); return now.length === 1 && now[0].getAttribute("aria-current") === "true" ? rows.indexOf(now[0]) : -1; })()`);
    check(marked === index, name + ": it is the one turn marked as being heard");
  }

  // The page redraws the open meeting when the library changes. The recording plays on.
  await click(".turn .sp button.at", 0);
  await until("playback", () => js(`!document.querySelector("#playerSlot audio").paused`));
  const before = await js(`document.querySelector("#playerSlot audio").currentTime`);
  await js(`document.querySelector("article").zoneOld = true; window.dispatchEvent(new HashChangeEvent("hashchange"))`);
  await until("the redraw", () => js(`!!document.querySelector("article") && !document.querySelector("article").zoneOld && !!document.querySelector("#playerSlot audio")`));
  await sleep(600);
  const after = await js(`(() => { const a = document.querySelector("#playerSlot audio"); return { same: a.zoneTest === "the one player", paused: a.paused, at: a.currentTime, marked: document.querySelectorAll(".turn.now").length }; })()`);
  check(after.same && !after.paused && after.at > before + 0.3, "a redraw of the meeting keeps the same player playing (" + before.toFixed(2) + " s to " + after.at.toFixed(2) + " s)");
  check(after.marked === 1, "the new rows mark the turn being heard");

  // The recording came in ranges, from this page's own address, and is not kept by the browser.
  const partial = responses.filter((response) => response.status === 206);
  const header = (response, name) => Object.entries(response.headers).find(([key]) => key.toLowerCase() === name)?.[1] || "";
  check(responses.length > 0 && responses.every((response) => response.status === 200 || response.status === 206), "every request for the recording was answered (" + responses.map((r) => r.status).join(", ") + ")");
  check(partial.length > 0 && /^bytes \d+-\d+\/\d+$/.test(header(partial[0], "content-range")), "the browser asked for ranges and got them (" + header(partial[0] || { headers: {} }, "content-range") + ")");
  check(responses.every((response) => header(response, "cache-control").includes("no-store") && header(response, "content-type") === "audio/mp4"), "each answer is audio/mp4 and is not stored");

  // Leaving the meeting stops the recording.
  await js(`location.hash = "#/meetings"`);
  await until("the list", () => js(`!document.querySelector("#playerSlot")`));
  check(await js(`document.querySelectorAll("audio").length === 0`), "leaving the meeting stops and removes the player");

  // A meeting that came without the time of each turn: the recording plays, with no jumps, and the page says why.
  await js(`location.hash = "#/meeting/${PLAIN}"`);
  await until("the meeting without times", () => js(`!!document.querySelector("#playerSlot audio") && document.querySelectorAll(".turn").length === ${TURNS.length}`));
  const plain = await js(`({ buttons: document.querySelectorAll(".turn .sp button.at").length, note: (document.querySelector(".audionote") || {}).textContent || "" })`);
  check(plain.buttons === 0 && /without the time of each turn/.test(plain.note), "a meeting without times plays with no jump buttons and says why");
  await js(`document.querySelector("#playerSlot audio").zoneEnded = false`);
  await cdp("Runtime.evaluate", { userGesture: true, expression: `document.querySelector("#playerSlot audio").play()`, awaitPromise: true });
  await until("it to play", () => js(`(() => { const a = document.querySelector("#playerSlot audio"); return !a.paused && a.currentTime > 0.3; })()`));
  check(true, "its recording plays");
  socket.close();
} catch (error) {
  failed = error;
} finally {
  for (const child of children) child.kill();
  await sleep(300);
  try { rmSync(root, { recursive: true, force: true }); } catch (_) { /* the daemon may still be letting go of a file */ }
}

if (failed) { console.error("\nstopped: " + failed.message); process.exit(2); }
console.log(failures.length ? "\n" + failures.length + " failed" : "\nall passed");
process.exit(failures.length ? 1 : 0);
